use super::cli::{receipt, reply};
use super::hub::{effective_agent, resolve_hub};
use super::load::load;
use super::parse::preview;
use super::types::Snapshot;

/// Turn one open a2a ask/task addressed to this agent into a linked build.
pub fn create_build_from_message(
    msg_id: &str,
    folder: &str,
    verify: &str,
    rounds: u32,
    review: bool,
    at: i64,
) -> Result<(crate::build::Build, crate::autopilot::Task), String> {
    let snap = load();
    if !snap.installed {
        return Err("no a2a mailbox found (install a2a or set A2A_HUB)".into());
    }
    let msg_id = msg_id.trim();
    if msg_id.is_empty() {
        return Err("missing a2a message id".into());
    }
    let Some(m) = snap.message(msg_id) else {
        return Err("a2a message not found".into());
    };
    if m.from.eq_ignore_ascii_case(&snap.agent) || !m.to.eq_ignore_ascii_case(&snap.agent) {
        return Err("message is not addressed to this agent".into());
    }
    if !matches!(m.kind.as_str(), "ask" | "task") {
        return Err("only open asks or tasks can become builds".into());
    }
    if !snap.is_open(&m.id) {
        return Err("a2a message is not open".into());
    }
    let subject = m.subject.trim();
    let title = if !subject.is_empty() {
        subject.to_string()
    } else {
        let p = preview(&m.body, 60);
        if p.trim().is_empty() {
            format!("A2A build from {}", m.from)
        } else {
            p
        }
    };
    let goal = if m.body.trim().is_empty() {
        title.clone()
    } else {
        m.body.clone()
    };
    let from = format!("a2a:{}", m.from);
    let source = format!("a2a:{}", m.id);
    if let Some(prev) = crate::build::find_by_source(&source)
        && matches!(prev.status.as_str(), "active" | "paused")
    {
        return Err(format!(
            "an active build already exists for this source: {}",
            prev.id
        ));
    }
    // One work item per message: a fresh pending imported task is upgraded to
    // the linked build by removing it; any task already in progress or done
    // blocks the build.
    if let Some(task) = crate::autopilot::find_by_source(&source) {
        if task.status == "pending" && task.tries == 0 {
            crate::autopilot::remove(&task.id)?;
        } else {
            return Err(format!("a2a message already has task {}", task.id));
        }
    }
    crate::build::create_with_source(
        &title, &goal, folder, "a2a", verify, rounds, review, &from, &source, at,
    )
}

/// Publish a finished build summary to its linked a2a thread. Returns
/// `Ok(None)` when the build has no a2a source or is not finished.
pub fn publish_build_result(
    build: &crate::build::Build,
    tasks: &[crate::autopilot::Task],
) -> Result<Option<String>, String> {
    let Some(msg_id) = build.source.strip_prefix("a2a:") else {
        return Ok(None);
    };
    if msg_id.trim().is_empty() || !matches!(build.status.as_str(), "done" | "failed" | "cancelled")
    {
        return Ok(None);
    }
    let hub = resolve_hub()
        .ok_or_else(|| "no a2a mailbox found (install a2a or set A2A_HUB)".to_string())?;
    let agent = effective_agent(&hub, None);
    let done_n = tasks
        .iter()
        .filter(|t| t.build_id == build.id && t.status == "done")
        .count();
    let failed_n = tasks
        .iter()
        .filter(|t| t.build_id == build.id && t.status == "failed")
        .count();
    let tail = if build.result.trim().is_empty() {
        "no result"
    } else {
        build.result.trim()
    };
    let raw = format!(
        "Build {} {}: {} — {}. Tasks: {} done, {} failed.",
        build.id, build.status, build.title, tail, done_n, failed_n
    );
    let text = preview(&crate::control::redact_secrets(&raw), 600);
    reply(&hub, &agent, msg_id, "normal", &text)?;
    if build.status == "done" {
        receipt(&hub, &agent, msg_id, true, "build done")?;
        Ok(Some("Build reply and done receipt sent.".into()))
    } else if build.status == "failed" {
        Ok(Some("Build failure reply sent (thread stays open).".into()))
    } else {
        Ok(Some(
            "Build cancelled reply sent (thread stays open).".into(),
        ))
    }
}

/// Run [`publish_build_result`] on a background thread and log the outcome.
pub fn publish_build_result_async(build: crate::build::Build, tasks: Vec<crate::autopilot::Task>) {
    if !build.source.starts_with("a2a:")
        || !matches!(build.status.as_str(), "done" | "failed" | "cancelled")
    {
        return;
    }
    let id = build.id.clone();
    let _ = std::thread::Builder::new()
        .name("a2a-build-publish".into())
        .spawn(move || match publish_build_result(&build, &tasks) {
            Ok(Some(msg)) => crate::log::bd_log!(info, "a2a", "build {} published: {}", id, msg),
            Ok(None) => {}
            Err(e) => crate::log::bd_log!(error, "a2a", "build {} publish failed: {}", id, e),
        });
}

/// Build linked to a thread, if any. Matches the selected message, the thread
/// root, or any message in the thread by `source = a2a:<id>`.
pub fn build_for_thread(snapshot: &Snapshot, selected: &str) -> Option<crate::build::Build> {
    let root = snapshot.root_of(selected);
    let mut ids = vec![selected.to_string(), root.clone()];
    for m in snapshot.thread_messages(&root) {
        ids.push(m.id.clone());
    }
    ids.sort();
    ids.dedup();
    let sources: Vec<String> = ids.iter().map(|id| format!("a2a:{}", id)).collect();
    crate::build::list(None)
        .into_iter()
        .find(|b| sources.iter().any(|s| s == &b.source))
}
