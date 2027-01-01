//! One generation of the read-only ONE dashboard. The underlying command
//! queues and project folders still own all edits.
use crate::log::bd_log;
use crate::{
    agent_stats::AgentStats,
    agent_view::AgentView,
    app::AppView,
    engine::SupplySource,
    needs_you::{FlockStatus, NeedsItem},
    pc_status::PcRow,
    uptime::EngineStatus,
};
use serde_json::{Value, json};
use std::{fs, io::Write, path::Path};

#[derive(Default)]
pub(crate) struct Snapshot {
    pub at: i64,
    pub agents: AgentView,
    pub stats: AgentStats,
    pub history: Option<crate::finish::history::History>,
    pub pcs: Vec<PcRow>,
    pub workers: crate::workers::WorkersSnapshot,
    pub freebuff: crate::freebuff_queue::FreebuffQueueData,
    pub freecode: crate::freecode_queue::FreecodeQueueData,
    pub statuses: Vec<EngineStatus>,
    pub pool: Vec<SupplySource>,
    pub quotas: Vec<Quota>,
    pub channel: Option<String>,
    pub decisions: Vec<NeedsItem>,
    pub status: FlockStatus,
    pub read_at: i64,
    pub publish_error: bool,
}

#[derive(Clone, Debug, Default, serde::Serialize, PartialEq, Eq)]
pub(crate) struct Quota {
    pub name: String,
    pub pc: Option<String>,
    pub remaining_pct: Option<u8>,
    pub reset: Option<String>,
    pub retry: Option<String>,
    pub exhausted: bool,
    pub hours_left: Option<String>,
    pub source: &'static str,
}

fn known(value: &str) -> Option<String> {
    let t = value.trim();
    (!matches!(
        t.to_ascii_lowercase().as_str(),
        "" | "-" | "unknown" | "missing" | "n/a" | "none"
    ))
    .then(|| t.chars().take(80).collect())
}

impl Quota {
    fn shared(line: &str) -> Option<Self> {
        let mut fields = line.split('|').map(str::trim);
        let head = fields.next()?;
        if head.starts_with('#') {
            return None;
        }
        let (name, state) = head.split_once(" - ").or_else(|| head.split_once(" – "))?;
        let mut q = Self {
            name: known(name)?,
            source: "shared",
            ..Default::default()
        };
        fn pct(v: &str) -> Option<u8> {
            v.trim()
                .trim_end_matches(" left")
                .trim_end_matches('%')
                .parse::<u8>()
                .ok()
                .filter(|n| *n <= 100)
        }
        if state.contains('%') {
            q.remaining_pct = pct(state);
        }
        for field in fields {
            let Some((key, value)) = field.split_once(':') else {
                continue;
            };
            match key.trim().to_ascii_lowercase().as_str() {
                "pc" => q.pc = known(value).map(|v| crate::pc_status::canonical_pc(&v)),
                "reset" | "resets at" | "reset at" => q.reset = known(value),
                "next try" => q.retry = known(value),
                "hours left" => q.hours_left = known(value),
                "remaining" | "percent left" | "pct left" => q.remaining_pct = pct(value),
                _ => {}
            }
        }
        q.exhausted = matches!(
            state.trim().to_ascii_lowercase().as_str(),
            "out" | "limit" | "out of usage" | "exhausted"
        ) || q.remaining_pct == Some(0);
        if q.exhausted && q.remaining_pct != Some(0) {
            q.remaining_pct = None;
        }
        Some(q)
    }

    pub fn amount(&self) -> String {
        if self.exhausted {
            "Out of usage".into()
        } else if let Some(n) = self.remaining_pct {
            format!("{n}% left")
        } else if let Some(h) = &self.hours_left {
            format!("{h} hours left")
        } else {
            "Unknown".into()
        }
    }
    pub fn timing(&self) -> String {
        match (&self.reset, &self.retry) {
            (Some(t), Some(r)) => format!("Reset · {t}   /   Retry · {r}"),
            (Some(t), None) => format!("Reset · {t}"),
            (None, Some(r)) => format!("Retry · {r}"),
            _ => "Reset unknown".into(),
        }
    }
}

fn quotas(app: &AppView, now: i64) -> Vec<Quota> {
    let mut out = Vec::new();
    for st in &app.wb_ui.up_statuses {
        let mut q = Quota {
            name: st.label.into(),
            source: "local",
            exhausted: st.state == crate::uptime::EngineState::Limit,
            ..Default::default()
        };
        if st.id == "freecode"
            && let Some(usage) = &app.wb_ui.fc_usage
        {
            q.remaining_pct = usage.window_pct_left.filter(|v| *v <= 100);
            q.exhausted |= q.remaining_pct == Some(0);
            // Some caches put the window label in resets_in when the reset is absent.
            if !usage.raw.ends_with(&format!(" · {}", usage.resets_in)) {
                q.reset = known(&usage.resets_in);
            }
        }
        if st.id == "freebuff-cli" {
            q.retry = app
                .control
                .quota_retry_at(0, now)
                .map(crate::util::fmt_clock);
        }
        out.push(q);
    }
    for slot in app.settings.provider_slots.iter().filter(|s| s.enabled) {
        if !out.iter().any(|q| q.name.eq_ignore_ascii_case(&slot.label)) {
            out.push(Quota {
                name: slot.label.clone(),
                source: "local",
                ..Default::default()
            });
        }
    }
    let path = crate::workers::flock_dir().join("home/status/usage.md");
    if let Ok(text) = fs::read_to_string(path) {
        out.extend(text.lines().filter_map(Quota::shared));
    }
    out.sort_by_key(|q| (!q.exhausted, q.remaining_pct.is_none(), q.remaining_pct));
    out
}

pub(crate) fn workload(row: &PcRow) -> Option<f32> {
    if !row.is_live() {
        return None;
    }
    row.cpu_trusted
        .as_deref()?
        .trim_end_matches('%')
        .parse::<f32>()
        .ok()
        .filter(|n| (0.0..=100.).contains(n))
}

pub(crate) fn history_known(view: &AgentView) -> bool {
    counts(view)[3].is_some() && (view.chart.iter().any(|v| *v > 0) || view.counts.done_today == 0)
}

/// Under partial coverage, positive observations remain useful. No observation
/// cannot establish a zero until all relevant sources have reported.
pub(crate) fn counts(view: &AgentView) -> [Option<u32>; 4] {
    let c = &view.counts;
    let complete = view.unknown_sources.is_empty()
        && !view.agents.is_empty()
        && view.agents.iter().all(|r| r.state != "unknown");
    [c.working, c.waiting, c.blocked, c.done_today].map(|n| (complete || n > 0).then_some(n))
}

impl Snapshot {
    pub fn caption(&self) -> String {
        if self.at == 0 {
            return "Reading activity…".into();
        }
        if self.publish_error {
            return "Live here · shared snapshot unavailable".into();
        }
        let age = crate::util::now_ms().saturating_sub(self.at);
        if age > 15000 {
            return format!("Last update · {} s ago", age / 1000);
        }
        let live = self.pcs.iter().filter(|row| row.is_live()).count();
        let coverage = match live {
            0 => "Waiting for PC reports".into(),
            1 => "1 PC reporting".into(),
            n => format!("{n} PCs reporting"),
        };
        format!("Updated {}  ·  {coverage}", crate::util::fmt_clock(self.at))
    }
    pub fn value(&self) -> Value {
        let mut agents = self.agents.to_json();
        let [working, waiting, blocked, done] = counts(&self.agents);
        agents["counts"] =
            json!({"working":working,"waiting":waiting,"blocked":blocked,"done_today":done});
        if !history_known(&self.agents) {
            agents["chart"] = Value::Null;
        }
        let pcs=self.pcs.iter().map(|r|json!({"pc":r.label,"live":r.is_live(),"leader":r.leader,
          "age_ms":r.age_ms,"workload_pct":workload(r),"running":(r.is_live() && (r.running_jobs>0||r.beat.as_ref().is_some_and(|b|b.jobs_running.is_some()))).then_some(r.running_jobs)})).collect::<Vec<_>>();
        let workers=self.workers.slots.iter().map(|s|json!({"id":s.id,"name":s.name,"pc":s.pc,"kind":s.kind_tag(),"state":s.state.pill(),"age_ms":s.age_ms,"job":s.title})).collect::<Vec<_>>();
        let providers = self
            .statuses
            .iter()
            .map(|s| json!({"id":s.id,"name":s.label,"state":s.state.label()}))
            .collect::<Vec<_>>();
        json!({"schema":1,"captured_ms":self.at,"decisions_read_ms":self.read_at,"talking":self.channel,
            "agents":agents,"activity":self.stats.to_json(self.at),"computers":pcs,"workers":workers,
            "supply":self.pool.iter().map(|s|json!({"name":s.name,"state":s.state.label(),"reset_ms":s.reset_at})).collect::<Vec<_>>(),
            "providers":providers,"quotas":self.quotas,"decisions":self.decisions.iter().map(NeedsItem::to_json).collect::<Vec<_>>(),
            "status":{"power":known(&self.status.power),"agents":known(&self.status.agents),"connections":known(&self.status.reach),"notices":known(&self.status.notices)},
            "queues":{"freebuff":(self.freebuff.desktop_found||self.freebuff.cli_found).then_some(self.freebuff.chats.len()),
            "freecode":self.freecode.found.then_some(self.freecode.workers.len())}})
    }
    fn publish(&mut self, dir: &Path) {
        if self.at == 0 {
            return;
        }
        let tmp = dir.join(format!(".dashboard-{}.tmp", std::process::id()));
        let result = (|| -> std::io::Result<()> {
            fs::create_dir_all(dir)?;
            let mut f = crate::platform::create_private(&tmp)?;
            serde_json::to_writer(&mut f, &self.value())?;
            f.flush()?;
            drop(f);
            fs::rename(&tmp, dir.join("dashboard.json"))
        })();
        self.publish_error = result.is_err();
        if let Err(e) = result {
            let _ = fs::remove_file(tmp);
            bd_log!(info, "dashboard", "snapshot unavailable: {}", e);
        }
    }
}

impl AppView {
    pub(crate) fn sync_decisions(&mut self, now: i64) {
        self.dashboard.decisions.clone_from(&self.needs.items);
        self.dashboard.read_at = now;
        self.dashboard.publish(&crate::buffy_ctl::loop_dir());
    }

    pub(crate) fn refresh_dashboard(
        &mut self,
        now: i64,
        stats: AgentStats,
        agents: AgentView,
        dir: &Path,
    ) {
        let mut next = Snapshot {
            at: now,
            history: self
                .settings
                .review_history
                .then(|| crate::finish::history::refresh(now).ok())
                .flatten(),
            agents,
            stats,
            pcs: crate::pc_status::live_hub(now),
            workers: crate::workers::scan(now),
            freebuff: crate::freebuff_queue::scan(),
            freecode: crate::freecode_queue::scan(),
            statuses: self.wb_ui.up_statuses.clone(),
            pool: crate::engine::pool_from_statuses(&self.wb_ui.up_statuses, &self.settings)
                .into_iter()
                .map(|mut source| {
                    // A configured provider without a probe is not an availability report.
                    if matches!(source.engine, crate::engine::EngineId::Provider(_)) {
                        source.state = crate::engine::SupplyState::Unknown;
                    }
                    source
                })
                .collect(),
            quotas: quotas(self, now),
            channel: talking(dir),
            decisions: self.needs.items.clone(),
            status: self.dashboard.status.clone(),
            read_at: self.needs_last_scan_ms,
            publish_error: false,
        };
        next.publish(dir);
        self.dashboard = next;
    }
}

/// Only advertise live speech from a recent published voice snapshot.
fn talking(dir: &Path) -> Option<String> {
    let path = crate::buffy_agent::view_path(dir);
    if std::fs::metadata(&path)
        .ok()?
        .modified()
        .ok()?
        .elapsed()
        .ok()?
        .as_secs()
        > 15
    {
        return None;
    }
    let view: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let voice = &view["voice"];
    if voice["speaking"] != true || voice["mute"] == true {
        return None;
    }
    ["chat", "send_target", "mode"]
        .into_iter()
        .filter_map(|key| voice[key].as_str())
        .find(|s| !s.trim().is_empty())
        .map(|s| s.chars().take(22).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quota_keeps_reset_and_retry_separate() {
        let q = Quota::shared("Grok - out | pc: AW | next try: 18:05 | reset: 21:00").unwrap();
        assert!(q.exhausted);
        assert_eq!(q.remaining_pct, None);
        assert_eq!(q.pc.as_deref(), Some("aw"));
        assert_eq!(q.retry.as_deref(), Some("18:05"));
        assert_eq!(q.reset.as_deref(), Some("21:00"));
        for (reading, pct) in [
            ("0%", Some(0)),
            ("65%", Some(65)),
            ("110%", None),
            ("unknown", None),
        ] {
            let q = Quota::shared(&format!("Worker - ok | remaining: {reading} | next try: -"))
                .unwrap();
            assert_eq!(q.remaining_pct, pct);
            assert_eq!(q.exhausted, pct == Some(0));
            assert!(q.retry.is_none());
        }
    }

    #[test]
    fn missing_reports_are_null_in_snapshot() {
        let mut data = Snapshot::default();
        let v = data.value();
        assert!(v["agents"]["counts"]["working"].is_null());
        assert!(v["agents"]["chart"].is_null());
        assert!(!history_known(&data.agents));
        assert!(v["queues"]["freebuff"].is_null());
        data.agents.counts.working = 2;
        data.agents.unknown_sources.push("workers/".into());
        assert_eq!(counts(&data.agents), [Some(2), None, None, None]);
    }

    #[test]
    fn recommendation_requires_a_reply_path_and_one_matching_option() {
        use crate::needs_you::{Decision, Owner};
        let mut fields = std::collections::BTreeMap::from([
            ("owner".into(), "assisted".into()),
            ("recommendation".into(), "compact".into()),
        ]);
        let choices = ["Compact".into(), "Spacious".into()];
        let valid = Decision::from_ask(&fields, &choices, true);
        assert_eq!(valid.recommendation.as_deref(), Some("Compact"));
        assert_eq!(valid.suggested_by.as_deref(), Some("Sender"));
        assert_eq!(
            Decision::from_ask(&fields, &choices, false).owner,
            Owner::Sender
        );
        assert_eq!(
            Decision::from_ask(&fields, &["Compact".into(), "compact".into()], true).owner,
            Owner::Alex
        );
        fields.insert("owner".into(), "alex".into());
        assert_eq!(
            Decision::from_ask(&fields, &choices, true).recommendation,
            None
        );
    }
}
