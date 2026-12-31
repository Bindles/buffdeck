//! BuffDeck's direct, signed fleet exchange. No model, shell or UI automation.
pub(crate) mod commands;
mod journal;
#[cfg(test)]
mod live_test;
mod runtime;
pub(crate) mod talk;
#[cfg(test)]
mod tests;

use crate::needs_you::{NeedKind, NeedSource, NeedsItem, local_stamp};
use journal::{Job, Result};
pub(crate) use runtime::{receive, tick};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::{LazyLock, Mutex},
};
const STALE: i64 = 16_000;
fn key(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}
fn home() -> PathBuf {
    crate::config::buffdeck_home()
}
fn database() -> Result<rusqlite::Connection> {
    let path = home().join("fleet.sqlite3");
    let db = journal::open(&path)?;
    crate::platform::set_private(&path);
    Ok(db)
}

#[derive(Default, Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
struct Policy {
    peers: BTreeSet<String>,
    projects: BTreeMap<String, Project>,
    wake: BTreeMap<String, Wake>,
    work_until_ms: Option<i64>,
}
#[derive(Default, Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
struct Project {
    owner: String,
    tools: Vec<String>,
    // Explicit evidence from the file synchronizer. No blind copy or scan.
    copies: BTreeMap<String, CopyProof>,
    bytes: Option<u64>,
}
#[derive(Deserialize, Clone)]
struct CopyProof {
    bytes_per_second: u64,
    verified_until_ms: i64,
}
#[derive(Deserialize, Clone)]
struct Wake {
    mac: String,
    work_until_ms: i64,
}

#[derive(Default, Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Profile {
    #[serde(default)]
    paused: bool,
    desktop: Option<bool>,
    tools: BTreeSet<String>,
    work_until_ms: Option<i64>,
}
#[derive(Default, Clone)]
struct Node {
    seen: i64,
    profile: Profile,
    ack: i64,
}
impl Node {
    fn alive(&self, now: i64) -> bool {
        self.seen > 0 && (0..STALE).contains(&(now - self.seen))
    }
}
#[derive(Default, Clone)]
struct View {
    local: String,
    nodes: BTreeMap<String, Node>,
    jobs: Vec<Job>,
    policy: Policy,
    error: Option<String>,
}
static VIEW: LazyLock<Mutex<View>> = LazyLock::new(Default::default);
fn view() -> std::sync::MutexGuard<'static, View> {
    VIEW.lock().unwrap_or_else(|e| e.into_inner())
}

impl View {
    fn leader(&self, now: i64) -> Option<&String> {
        self.nodes
            .iter()
            .find(|(_, n)| n.alive(now))
            .map(|(pc, _)| pc)
    }
    fn ready(&self, pc: &str, tools: &[String], now: i64) -> bool {
        self.nodes.get(pc).is_some_and(|n| {
            n.alive(now)
                && !n.profile.paused
                && n.profile.desktop == Some(true)
                && n.profile.work_until_ms.is_none_or(|end| end > now)
                && tools.iter().all(|t| n.profile.tools.contains(t))
        })
    }
    fn route(&self, project: &str, owner: &str, now: i64) -> Result<String> {
        let rule = self
            .policy
            .projects
            .get(&key(project))
            .cloned()
            .unwrap_or_default();
        let owner = if rule.owner.is_empty() {
            key(owner)
        } else {
            key(&rule.owner)
        };
        if owner.is_empty() {
            return Err("Project owner unknown. Choose its PC on BOARD.".into());
        }
        if self.ready(&owner, &rule.tools, now) {
            return Ok(owner);
        }
        for (pc, proof) in &rule.copies {
            if proof.verified_until_ms > now
                && proof.bytes_per_second > 0
                && rule
                    .bytes
                    .is_some_and(|b| b <= proof.bytes_per_second.saturating_mul(5))
                && self.ready(pc, &rule.tools, now)
            {
                return Ok(pc.clone());
            }
        }
        Ok(owner)
    }
    fn status(&self, j: &Job, now: i64) -> &'static str {
        if j.answer.is_some() {
            return "Answered";
        }
        let pc = &j.request.target;
        let Some(node) = self.nodes.get(pc) else {
            return "Paused · PC unknown";
        };
        if !node.alive(now) {
            return "Paused · PC unreachable";
        }
        if talk::parse(&j.request).is_some() {
            return "Waiting for reply";
        }
        if j.request.text.starts_with("control ") {
            return "Waiting for confirmation";
        }
        if node.profile.paused {
            return "Paused by request";
        }
        if j.request.text.starts_with("job ") {
            return if j.request.origin == self.local
                && pc != &self.local
                && node.ack < j.request.seq
            {
                "Sending"
            } else {
                "Needs you"
            };
        }
        if node.profile.desktop == Some(false) {
            return "Paused · Freebuff closed";
        }
        if node.profile.desktop.is_none() {
            return "Paused · Freebuff unknown";
        }
        if node.profile.work_until_ms.is_some_and(|t| t <= now) {
            return "Paused · out of hours";
        }
        if let Some(project) = project_name(&j.request.text)
            && let Some(rule) = self.policy.projects.get(&key(project))
            && !self.ready(pc, &rule.tools, now)
        {
            return "Paused · missing tools";
        }
        if j.request.origin == self.local && pc != &self.local && node.ack < j.request.seq {
            return "Sending";
        }
        "Needs you"
    }
}
pub(crate) fn enabled() -> bool {
    !view().local.is_empty()
}
fn project_name(text: &str) -> Option<&str> {
    ["work on ", "create "]
        .iter()
        .find_map(|prefix| {
            text.get(..prefix.len())
                .filter(|s| s.eq_ignore_ascii_case(prefix))
                .map(|_| text[prefix.len()..].trim())
        })
        .filter(|s| !s.is_empty())
}
pub(crate) fn command(
    text: &str,
    owner: impl FnOnce(&str) -> String,
) -> Option<std::result::Result<String, String>> {
    let now = crate::util::now_ms();
    if let Some(rest) = text.strip_prefix("answer ") {
        let (id, reply) = rest.split_once(' ').unwrap_or_default();
        return Some(answer(id, reply));
    }
    if let Some(rest) = text.strip_prefix("pc ") {
        return Some(
            commands::queue(rest)
                .map(|id| format!("Saved {}. Follow it on BOARD.", &id[..8]))
                .map_err(|e| e.to_string()),
        );
    }
    let project = project_name(text)?;
    let fallback = owner(project);
    let submit = || -> Result<String> {
        let (local, target) = {
            let v = view();
            if v.local.is_empty() {
                return Err("Fleet is starting".into());
            }

            (v.local.clone(), v.route(project, &fallback, now)?)
        };
        let id = journal::submit(&mut database()?, &local, &target, text, now)?;
        Ok(format!(
            "Saved {} for {target}. Follow it on BOARD.",
            &id[..8]
        ))
    };
    Some(submit().map_err(|e| e.to_string()))
}
pub(crate) fn answer(id: &str, text: &str) -> std::result::Result<String, String> {
    let local = view().local.clone();
    database()
        .and_then(|mut db| journal::answer(&mut db, &local, id, text, crate::util::now_ms()))
        .map_err(|e| e.to_string())?;
    Ok("Answer saved".into())
}
pub(crate) fn needs(now: i64) -> Vec<NeedsItem> {
    let v = view();
    v.jobs
        .iter()
        .filter(|j| j.request.target == v.local && v.status(j, now) == "Needs you")
        .map(|j| {
            let e = &j.request;
            NeedsItem {
                id: format!("fleet-{}", e.id),
                kind: NeedKind::Fleet,
                source: NeedSource {
                    project: format!("Job {}", &e.id[..8]),
                    chat: if e.origin == e.target {
                        String::new()
                    } else {
                        format!("from {}", e.origin)
                    },
                    pc: e.target.clone(),
                    sender: if e.origin.trim().is_empty() {
                        "unknown".to_string()
                    } else {
                        e.origin.clone()
                    },
                },
                question: e.text.strip_prefix("job ").unwrap_or(&e.text).to_owned(),
                options: vec!["Done".into(), "Decline".into()],
                free_text: false,
                arrived_ms: e.at,
                time: local_stamp(e.at),
                decision: Default::default(),
                flock_thread: None,
            }
        })
        .collect()
}
pub(crate) fn summaries(board: bool, now: i64) -> Vec<(String, String, bool)> {
    let v = view();
    let mut rows = Vec::new();
    if let Some(err) = &v.error {
        rows.push(("Fleet".into(), err.clone(), true))
    }
    if board {
        for j in &v.jobs {
            let e = &j.request;
            let status = v.status(j, now);
            rows.push((
                format!("{} · {}", &e.id[..8], e.target),
                format!(
                    "{}   ·   {}",
                    talk::parse(e)
                        .map(|q| format!(
                            "{}{} to {} · {}",
                            if q.project.is_empty() {
                                String::new()
                            } else {
                                format!("{} · ", q.project)
                            },
                            q.from,
                            q.to,
                            q.question
                        ))
                        .as_deref()
                        .unwrap_or(&e.text),
                    j.answer.as_deref().unwrap_or(status)
                ),
                status.starts_with("Paused"),
            ))
        }
    } else {
        let leader = v.leader(now);
        for (pc, n) in &v.nodes {
            let live = n.alive(now);
            let state = match (live, n.profile.desktop) {
                (false, _) if n.seen == 0 => "Last seen unknown",
                (false, _) => "PC unreachable",
                (true, _) if n.profile.paused => "Queue paused",
                (true, Some(true)) => "Freebuff open · Buffy unknown",
                (true, Some(false)) => "Freebuff closed",
                _ => "Freebuff unknown",
            };
            let time = if n.seen == 0 {
                String::new()
            } else {
                format!(
                    "   ·   {}   ·   {}s ago",
                    crate::util::fmt_clock(n.seen),
                    (now - n.seen).max(0) / 1000
                )
            };
            rows.push((
                format!("{pc}{}", if leader == Some(pc) { " · lead" } else { "" }),
                format!("{state}{time}"),
                !live || n.profile.desktop != Some(true),
            ))
        }
    }
    rows
}
