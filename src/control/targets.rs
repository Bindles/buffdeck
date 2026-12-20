use super::*;
use crate::config::MAX_PROFILES;
use std::path::Path;

/// Short sender label without the PC name: "Name/aN" or "shell".
pub(crate) fn local_short_label(r: &Routes, slot: Option<usize>) -> String {
    match slot {
        Some(s) => {
            let name = r
                .accounts
                .iter()
                .find(|a| a.slot == s)
                .map(|a| a.name.clone())
                .unwrap_or_else(|| format!("Account {}", s + 1));
            format!("{}/a{}", name, s + 1)
        }
        None => "shell".into(),
    }
}

/// Label of a local sender/replier: "PC/Name/aN" or "PC/shell".
pub(crate) fn local_label(r: &Routes, slot: Option<usize>) -> String {
    let pc = if r.pc_name.trim().is_empty() {
        "this-pc"
    } else {
        r.pc_name.trim()
    };
    format!("{}/{}", pc, local_short_label(r, slot))
}

pub(crate) fn incoming_prompt(id: &str, from: &str, text: &str) -> String {
    format!(
        "[BuffDeck msg #{} from {} — reply: buffdeck-msg reply {} \"answer\", or just finish your turn to send your last message back] {}",
        id, from, id, text
    )
}

pub(crate) fn reply_prompt(id: &str, from: &str, text: &str) -> String {
    format!("[BuffDeck reply #{} from {}] {}", id, from, text)
}

// ------------------------------------------------------------------ routing

pub(crate) fn slot_ref(s: &str) -> Option<usize> {
    let lower = s.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    let rest = lower
        .strip_prefix("account")
        .map(|r| r.trim())
        .unwrap_or(lower.as_str());
    let rest = rest.strip_prefix('a').unwrap_or(rest).trim();
    let n: usize = rest.parse().ok()?;
    if (1..=MAX_PROFILES).contains(&n) {
        Some(n - 1)
    } else {
        None
    }
}

pub(crate) fn account_matches(a: &RouteAccount, q: &str) -> bool {
    let q = q.trim().to_ascii_lowercase();
    if q.is_empty() {
        return false;
    }
    let name = a.name.to_ascii_lowercase();
    name == q
        || format!("account {}", a.slot + 1) == q
        || format!("a{}", a.slot + 1) == q
        || format!("{}/a{}", name, a.slot + 1) == q
}

pub(crate) fn pick_slot(
    accounts: &[RouteAccount],
    q: Option<&str>,
    pc: &str,
) -> Result<usize, String> {
    if let Some(q) = q {
        let q = q.trim();
        if q.is_empty() {
            return pick_slot(accounts, None, pc);
        }
        if let Some(n) = slot_ref(q) {
            if accounts.iter().any(|a| a.slot == n) {
                return Ok(n);
            }
            return Err(format!("{} has no account a{}", pc, n + 1));
        }
        let matches: Vec<&RouteAccount> =
            accounts.iter().filter(|a| account_matches(a, q)).collect();
        if matches.len() == 1 {
            return Ok(matches[0].slot);
        }
        if matches.len() > 1 {
            return Err(format!(
                "several accounts on {} match '{}': {}",
                pc,
                q,
                matches
                    .iter()
                    .map(|a| format!("{}/a{}", pc, a.slot + 1))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        return Err(format!(
            "unknown account '{}' on {}. Run: buffdeck-msg list",
            q, pc
        ));
    }
    let live: Vec<&RouteAccount> = accounts.iter().filter(|a| a.live).collect();
    if live.len() == 1 {
        return Ok(live[0].slot);
    }
    if live.is_empty() {
        return Err(format!(
            "no live session on {}. Target an account as {}/aN or start a tab there. Run: buffdeck-msg list",
            pc, pc
        ));
    }
    Err(format!(
        "several live sessions on {}: {}. Target one as {}/aN.",
        pc,
        live.iter()
            .map(|a| format!("{}/a{}", pc, a.slot + 1))
            .collect::<Vec<_>>()
            .join(", "),
        pc
    ))
}

pub(crate) fn offline_err(p: &RoutePeer) -> String {
    format!(
        "{} ({}) is offline. Turn on SHARE ON LAN on that PC and check the peer list.",
        p.name, p.addr
    )
}

pub(crate) fn find_peer<'a>(r: &'a Routes, name: &str) -> Result<&'a RoutePeer, String> {
    let q = name.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Err("unknown PC ''".into());
    }
    let exact: Vec<&RoutePeer> = r
        .peers
        .iter()
        .filter(|p| {
            p.name.to_ascii_lowercase() == q
                || p.hostname.to_ascii_lowercase() == q
                || p.addr.to_ascii_lowercase() == q
                || p.addr.split(':').next().map(|ip| ip == q).unwrap_or(false)
        })
        .collect();
    if exact.len() == 1 {
        return Ok(exact[0]);
    }
    if exact.len() > 1 {
        return Err(format!(
            "several PCs match '{}': {}",
            name,
            exact
                .iter()
                .map(|p| format!("{} ({})", p.name, p.addr))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let partial: Vec<&RoutePeer> = r
        .peers
        .iter()
        .filter(|p| {
            p.name.to_ascii_lowercase().starts_with(&q)
                || p.hostname.to_ascii_lowercase().starts_with(&q)
        })
        .collect();
    if partial.len() == 1 {
        return Ok(partial[0]);
    }
    if partial.len() > 1 {
        return Err(format!(
            "several PCs match '{}': {}",
            name,
            partial
                .iter()
                .map(|p| format!("{} ({})", p.name, p.addr))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let known: Vec<String> = r.peers.iter().map(|p| p.name.clone()).collect();
    Err(format!(
        "unknown PC '{}'. Known PCs: {}",
        name,
        if known.is_empty() {
            "none yet (add a peer or turn on SHARE ON LAN)".to_string()
        } else {
            known.join(", ")
        }
    ))
}

pub(crate) fn cwd_matches(cwd: &str, q: &str) -> bool {
    if cwd.trim().is_empty() || q.trim().is_empty() {
        return false;
    }
    let cwd_l = cwd.to_ascii_lowercase();
    let q_l = q.trim().trim_end_matches('/').to_ascii_lowercase();
    let base = Path::new(cwd)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    base == q_l || cwd_l == q_l || cwd_l.ends_with(&format!("/{}", q_l))
}

pub(super) fn resolve_target(r: &Routes, to: &str) -> Result<Target, String> {
    let to = to.trim();
    let q = to.to_ascii_lowercase();
    let local_names: Vec<String> = [
        r.pc_name.clone(),
        r.hostname.clone(),
        r.local_ip.clone(),
        "local".into(),
        "this".into(),
        "here".into(),
        "me".into(),
    ]
    .into_iter()
    .filter(|s| !s.trim().is_empty())
    .map(|s| s.to_ascii_lowercase())
    .collect();
    let is_local_pc = |name: &str| local_names.iter().any(|n| n == name);

    // "<pc>/<slot>" or "<pc>"
    if let Some((pc_part, slot_part)) = to.split_once('/') {
        let pc_part = pc_part.trim();
        if is_local_pc(&pc_part.to_ascii_lowercase()) {
            let slot = pick_slot(&r.accounts, Some(slot_part), &r.pc_name)?;
            return Ok(Target::Local { slot });
        }
        let p = find_peer(r, pc_part)?;
        // An explicit `<pc>/aN` may target a known peer that is offline for now:
        // the outgoing queue keeps the message until the peer is back or the hold
        // time runs out.
        let slot = match pick_slot(&p.accounts, Some(slot_part), &p.name) {
            Ok(slot) => slot,
            Err(e) => {
                if !p.ok {
                    return Err(format!(
                        "{} ({}) is offline and its accounts are not known yet. Wait until it has been online once; the message will then be queued.",
                        p.name, p.addr
                    ));
                }
                return Err(e);
            }
        };
        return Ok(Target::Remote {
            addr: p.addr.clone(),
            slot,
            pc: p.name.clone(),
        });
    }

    // Local slot ref: a1..a4, 1..4, "account 2", or account label.
    if let Some(n) = slot_ref(to)
        && r.accounts.iter().any(|a| a.slot == n)
    {
        return Ok(Target::Local { slot: n });
    }
    let local_hits: Vec<&RouteAccount> = r
        .accounts
        .iter()
        .filter(|a| account_matches(a, to))
        .collect();
    if local_hits.len() == 1 {
        return Ok(Target::Local {
            slot: local_hits[0].slot,
        });
    }
    if local_hits.len() > 1 {
        return Err(format!(
            "'{}' matches several local accounts: {}",
            to,
            local_hits
                .iter()
                .map(|a| format!("a{}", a.slot + 1))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }

    // This PC or a peer PC by name (picks its only live session).
    if is_local_pc(&q) {
        let slot = pick_slot(&r.accounts, None, &r.pc_name)?;
        return Ok(Target::Local { slot });
    }
    match find_peer(r, to) {
        Ok(p) => {
            if !p.ok {
                return Err(offline_err(p));
            }
            let slot = pick_slot(&p.accounts, None, &p.name)?;
            return Ok(Target::Remote {
                addr: p.addr.clone(),
                slot,
                pc: p.name.clone(),
            });
        }
        // Several PCs share the name: tell the caller instead of "unknown target".
        Err(e) if !e.starts_with("unknown PC") => return Err(e),
        Err(_) => {}
    }

    // Project folder name or path among live sessions on this PC and online peers.
    let mut hits: Vec<(String, Target)> = Vec::new();
    for a in &r.accounts {
        if a.live && cwd_matches(&a.cwd, to) {
            hits.push((
                format!(
                    "{}/a{} ({})",
                    r.pc_name,
                    a.slot + 1,
                    crate::stats::shorten_path(&a.cwd)
                ),
                Target::Local { slot: a.slot },
            ));
        }
    }
    for p in &r.peers {
        if !p.ok {
            continue;
        }
        for a in &p.accounts {
            if a.live && cwd_matches(&a.cwd, to) {
                hits.push((
                    format!(
                        "{}/a{} ({})",
                        p.name,
                        a.slot + 1,
                        crate::stats::shorten_path(&a.cwd)
                    ),
                    Target::Remote {
                        addr: p.addr.clone(),
                        slot: a.slot,
                        pc: p.name.clone(),
                    },
                ));
            }
        }
    }
    if hits.len() == 1 {
        return Ok(hits.remove(0).1);
    }
    if hits.len() > 1 {
        return Err(format!(
            "'{}' matches several live sessions: {}. Use <pc>/aN or a project path that is unique.",
            to,
            hits.iter()
                .map(|h| h.0.clone())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    Err(format!("unknown target '{}'. Run: buffdeck-msg list", to))
}

pub(crate) fn targets_text(r: &Routes) -> String {
    let mut out = String::new();
    out.push_str("Targets for buffdeck-msg (ask|send <target[,target...]> \"text\" [--timeout N] [--hold N]; reply|retry|cancel|send-now <id>; help)\n");
    let share = if r.sharing {
        format!("sharing on, port {}", r.fleet_port)
    } else if !r.share_error.trim().is_empty() {
        format!("sharing failed: {}", r.share_error.trim())
    } else {
        "sharing off".into()
    };
    out.push_str(&format!(
        "This PC: {} ({}, {})\n",
        if r.pc_name.trim().is_empty() {
            "this-pc"
        } else {
            r.pc_name.trim()
        },
        if r.local_ip.trim().is_empty() {
            "no LAN address"
        } else {
            r.local_ip.trim()
        },
        share
    ));
    let pc = if r.pc_name.trim().is_empty() {
        "this-pc"
    } else {
        r.pc_name.trim()
    };
    for a in &r.accounts {
        out.push_str(&account_line(pc, a));
    }
    for p in &r.peers {
        if !p.ok {
            out.push_str(&format!("Peer: {} ({}) offline\n", p.name, p.addr));
            continue;
        }
        out.push_str(&format!("Peer: {} ({}) online\n", p.name, p.addr));
        for a in &p.accounts {
            if a.slot >= MAX_PROFILES {
                continue;
            }
            out.push_str(&account_line(&p.name, a));
        }
    }
    if !r.sharing {
        if !r.share_error.trim().is_empty() {
            out.push_str("Note: SHARE ON LAN could not start on this PC; pick another fleet port in CONFIG.\n");
        } else {
            out.push_str(
                "Note: SHARE ON LAN is off on this PC, so you can message local tabs only.\n",
            );
        }
    }
    out
}

/// One target line: `<pc>/aN  Name  [state]  cwd`.
pub(crate) fn account_line(prefix: &str, a: &RouteAccount) -> String {
    let state = if !a.logged_in {
        "not logged in".to_string()
    } else if a.live {
        if a.working {
            "working".to_string()
        } else {
            "idle".to_string()
        }
    } else {
        "no session".to_string()
    };
    let cwd = if a.live && !a.cwd.is_empty() {
        format!("  {}", crate::stats::shorten_path(&a.cwd))
    } else {
        String::new()
    };
    format!(
        "  {}/a{}  {}  [{}]{}\n",
        prefix,
        a.slot + 1,
        a.name,
        state,
        cwd
    )
}

pub(crate) fn fmt_row_age(ms: i64) -> String {
    let secs = (ms / 1000).max(0);
    if secs < 60 {
        format!("{}s", secs)
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else {
        format!("{}h", secs / 3600)
    }
}

pub(crate) fn row_line(r: &MsgRow) -> String {
    let thread = if r.thread_id.is_empty() {
        String::new()
    } else {
        format!("  · thread {}", r.thread_id)
    };
    let broadcast = if r.broadcast_id.is_empty() {
        String::new()
    } else {
        format!("  · broadcast {}", r.broadcast_id)
    };
    match r.state {
        MsgState::Waiting => format!(
            "  #{}  {} -> {}  waiting {} · {}  \"{}\"{}{}\n",
            r.id,
            r.from,
            r.target,
            fmt_row_age(r.age_ms),
            r.note,
            r.preview,
            thread,
            broadcast
        ),
        MsgState::Dropped => format!(
            "  #{}  {} -> {}  dropped {} ago · {}  \"{}\"{}{}\n",
            r.id,
            r.from,
            r.target,
            fmt_row_age(r.age_ms),
            r.note,
            r.preview,
            thread,
            broadcast
        ),
        MsgState::Answered => {
            format!(
                "  #{}  {} -> {}  answered {} ago  {}: \"{}\"  (was: \"{}\")\n",
                r.id,
                r.from,
                r.target,
                fmt_row_age(r.age_ms),
                if r.auto { "auto-reply" } else { "reply" },
                r.note,
                r.preview
            )
            .trim_end_matches('\n')
            .to_string()
                + &format!("{}{}\n", thread, broadcast)
        }
    }
}

/// Pending, dropped, and answered message sections for `buffdeck-msg list`.
pub(crate) fn messages_text(pending: &[MsgRow], dropped: &[MsgRow], answered: &[MsgRow]) -> String {
    let mut out = String::new();
    if pending.is_empty() {
        out.push_str("Pending messages: none\n");
    } else {
        out.push_str(&format!(
            "Pending messages ({}) - waiting for a reply:\n",
            pending.len()
        ));
        for r in pending {
            out.push_str(&row_line(r));
        }
    }
    if dropped.is_empty() {
        out.push_str("Dropped messages: none\n");
    } else {
        out.push_str(&format!(
            "Dropped messages ({}) - not delivered:\n",
            dropped.len()
        ));
        for r in dropped {
            out.push_str(&row_line(r));
        }
    }
    if answered.is_empty() {
        out.push_str("Recent replies: none\n");
    } else {
        out.push_str(&format!(
            "Recent replies ({}) - answered, newest first:\n",
            answered.len()
        ));
        for r in answered.iter().take(10) {
            out.push_str(&row_line(r));
        }
        if answered.len() > 10 {
            out.push_str(&format!(
                "  +{} more in the message log\n",
                answered.len() - 10
            ));
        }
    }
    out
}
