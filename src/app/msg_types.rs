use super::*;

/// One target the INSPECT agent message box can send to.
#[derive(Clone, Debug)]
pub struct MsgTarget {
    /// Target string for the router: "a2" or "PC-B/a2".
    pub target: String,
    /// Chip label: "a2 Beta" or "PC-B/a2 Beta".
    pub label: String,
    pub slot: usize,
    pub remote: bool,
    pub live: bool,
    pub working: bool,
}

/// Result of one background a2a CLI action. Inputs named in `clear` are
/// cleared only after the action succeeds, so a failed send keeps the draft.
#[derive(Clone, Debug)]
pub struct A2aDone {
    pub result: Result<String, String>,
    pub clear: Vec<&'static str>,
}

/// An `ask` sent from the INSPECT agent message box while it waits for a reply.
#[derive(Clone, Debug)]
pub struct MsgWait {
    pub label: String,
    pub preview: String,
    pub started_ms: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgOutcome {
    Reply,
    NoReplyYet,
    Error,
}

/// The last result of the INSPECT agent message box.
#[derive(Clone, Debug)]
pub struct MsgReply {
    pub outcome: MsgOutcome,
    pub target_label: String,
    pub text: String,
    pub from: String,
    pub auto: bool,
}

#[derive(Clone, Default)]
pub struct ScreenMeta {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub chat_title: Option<String>,
    pub context_tokens: Option<u64>,
    pub context_percent: Option<f32>,
    pub login_screen: bool,
}

/// Turn the router's `/ctl/send` JSON into the result shown in the message box.
pub(super) fn msg_reply_from_response(resp: &serde_json::Value, label: &str) -> MsgReply {
    let ok = resp.get("ok").and_then(|v| v.as_bool()) == Some(true);
    if ok {
        if let Some(text) = resp.get("reply").and_then(|v| v.as_str()) {
            return MsgReply {
                outcome: MsgOutcome::Reply,
                target_label: label.to_string(),
                text: text.to_string(),
                from: resp
                    .get("from")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                auto: resp.get("auto").and_then(|v| v.as_bool()).unwrap_or(false),
            };
        }
        if resp.get("pending").and_then(|v| v.as_bool()) == Some(true) {
            return MsgReply {
                outcome: MsgOutcome::NoReplyYet,
                target_label: label.to_string(),
                text: "No reply arrived. The message is still pending. See FLEET → AGENT MESSAGES for its state.".into(),
                from: String::new(),
                auto: false,
            };
        }
    }
    MsgReply {
        outcome: MsgOutcome::Error,
        target_label: label.to_string(),
        text: resp
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("The message could not be sent.")
            .to_string(),
        from: String::new(),
        auto: false,
    }
}

/// True when the pairing form can be sent: the other PC name is not empty and
/// the code is exactly 6 digits.
pub fn pair_code_valid(pc: &str, code: &str) -> bool {
    !pc.trim().is_empty()
        && code.trim().len() == 6
        && code.trim().chars().all(|c| c.is_ascii_digit())
}

/// Pick the message box target: the chosen one if still offered, else a live local
/// account other than the inspected tab, then any other local account, then any live
/// target, then the first target.
pub fn pick_message_target<'a>(
    targets: &'a [MsgTarget],
    chosen: Option<&str>,
    active: Option<usize>,
) -> Option<&'a MsgTarget> {
    if let Some(t) = chosen
        && let Some(hit) = targets.iter().find(|x| x.target == t)
    {
        return Some(hit);
    }
    targets
        .iter()
        .find(|t| !t.remote && Some(t.slot) != active && t.live)
        .or_else(|| targets.iter().find(|t| !t.remote && Some(t.slot) != active))
        .or_else(|| targets.iter().find(|t| t.live))
        .or_else(|| targets.first())
}

/// Targets the message box offers, from the same deduped routes the router resolves.
/// Peers whose name cannot be addressed as `<pc>/aN` (a slash, a name that resolves to
/// this PC, or a name shared by two online peers) are skipped, so a chip never sends
/// to the wrong account.
pub fn message_targets_from_routes(routes: &Routes) -> Vec<MsgTarget> {
    let mut out: Vec<MsgTarget> = Vec::new();
    for a in &routes.accounts {
        if !a.logged_in || a.slot >= MAX_PROFILES {
            continue;
        }
        out.push(MsgTarget {
            target: format!("a{}", a.slot + 1),
            label: format!("a{} {}", a.slot + 1, one_line(&a.name, 12)),
            slot: a.slot,
            remote: false,
            live: a.live,
            working: a.live && a.working,
        });
    }
    let local_names: Vec<String> = [
        routes.pc_name.clone(),
        routes.hostname.clone(),
        routes.local_ip.clone(),
        "local".into(),
        "this".into(),
        "here".into(),
        "me".into(),
    ]
    .into_iter()
    .filter(|s| !s.trim().is_empty())
    .map(|s| s.to_ascii_lowercase())
    .collect();
    for p in &routes.peers {
        if !p.ok {
            continue;
        }
        let name = p.name.trim();
        if name.is_empty()
            || name.contains('/')
            || local_names.iter().any(|n| n == &name.to_ascii_lowercase())
        {
            continue;
        }
        let same_name = routes
            .peers
            .iter()
            .filter(|q| q.ok && q.name.trim().eq_ignore_ascii_case(name))
            .count();
        if same_name != 1 {
            continue;
        }
        for a in &p.accounts {
            if !a.logged_in || a.slot >= MAX_PROFILES {
                continue;
            }
            out.push(MsgTarget {
                target: format!("{}/a{}", name, a.slot + 1),
                label: format!(
                    "{}/a{} {}",
                    one_line(name, 14),
                    a.slot + 1,
                    one_line(&a.name, 10)
                ),
                slot: a.slot,
                remote: true,
                live: a.live,
                working: a.live && a.working,
            });
        }
    }
    out
}
