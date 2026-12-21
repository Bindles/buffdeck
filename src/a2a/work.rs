use super::cli::{receipt, reply, short_id};
use super::hub::{effective_agent, resolve_hub};
use super::load::{load, load_hub};
use super::parse::preview;
use super::types::{Message, Snapshot};

/// Import open asks/tasks from `snapshot` into autopilot tasks. Deduped by
/// `source = a2a:<message id>`; returns the new tasks only.
pub fn import_open_work_from(
    snapshot: &Snapshot,
    at: i64,
) -> Result<Vec<crate::autopilot::Task>, String> {
    if !snapshot.installed {
        return Ok(Vec::new());
    }
    let mut messages = open_direct_messages(snapshot);
    messages
        .sort_by(|a, b| (a.date.as_str(), a.id.as_str()).cmp(&(b.date.as_str(), b.id.as_str())));
    let mut created = Vec::new();
    for m in messages {
        let source = format!("a2a:{}", m.id);
        if crate::autopilot::find_by_source(&source).is_some()
            || crate::build::find_by_source(&source).is_some()
        {
            continue;
        }
        let subject = if m.subject.trim().is_empty() {
            preview(&m.body, 60)
        } else {
            preview(&m.subject, 90)
        };
        let title = format!("A2A {} from {}: {}", m.kind, m.from, subject);
        let detail = format!(
            "{} (from a2a message {})",
            preview(&m.body, 1500),
            short_id(&m.id)
        );
        let priority = match m.priority.trim().to_ascii_lowercase().as_str() {
            "urgent" | "high" => "high",
            "low" => "low",
            _ => "normal",
        };
        let task = crate::autopilot::add_full(
            &crate::autopilot::NewTask {
                title,
                detail,
                project: "a2a".into(),
                from: format!("a2a:{}", m.from),
                priority: priority.into(),
                source,
                ..crate::autopilot::NewTask::default()
            },
            at,
        )?;
        created.push(task);
    }
    Ok(created)
}

/// Load the current mailbox snapshot and import its open work.
pub fn import_open_work(at: i64) -> Result<Vec<crate::autopilot::Task>, String> {
    let snap = load();
    if !snap.installed {
        let why = if snap.error.trim().is_empty() {
            "no a2a mailbox found (install a2a or set A2A_HUB)".to_string()
        } else {
            snap.error.clone()
        };
        return Err(why);
    }
    import_open_work_from(&snap, at)
}

/// Publish a finished task back to its a2a thread. Returns `Ok(None)` when the
/// task did not come from a2a or is not finished.
pub fn publish_task_result(task: &crate::autopilot::Task) -> Result<Option<String>, String> {
    let Some(msg_id) = task.source.strip_prefix("a2a:") else {
        return Ok(None);
    };
    if msg_id.trim().is_empty() || !matches!(task.status.as_str(), "done" | "failed") {
        return Ok(None);
    }
    let hub = resolve_hub()
        .ok_or_else(|| "no a2a mailbox found (install a2a or set A2A_HUB)".to_string())?;
    let agent = effective_agent(&hub, None);
    let status = if task.status == "done" {
        "done"
    } else {
        "failed"
    };
    let tail = if !task.result.trim().is_empty() {
        task.result.clone()
    } else if !task.check.trim().is_empty() {
        task.check.clone()
    } else {
        "no result text".to_string()
    };
    let raw = format!("Task {} {}: {}", task.id, status, tail);
    let text = preview(&crate::control::redact_secrets(&raw), 500);
    reply(&hub, &agent, msg_id, "normal", &text)?;
    if task.status == "done" {
        receipt(&hub, &agent, msg_id, true, "task done")?;
        Ok(Some("Reply and done receipt sent.".into()))
    } else {
        Ok(Some("Failure reply sent (thread stays open).".into()))
    }
}

/// Run [`publish_task_result`] on a background thread and log the outcome.
pub fn publish_task_result_async(task: crate::autopilot::Task) {
    if !task.source.starts_with("a2a:") || !matches!(task.status.as_str(), "done" | "failed") {
        return;
    }
    let id = task.id.clone();
    let _ = std::thread::Builder::new()
        .name("a2a-publish".into())
        .spawn(move || match publish_task_result(&task) {
            Ok(Some(msg)) => crate::log::bd_log!(info, "a2a", "task {} published: {}", id, msg),
            Ok(None) => {}
            Err(e) => crate::log::bd_log!(error, "a2a", "task {} publish failed: {}", id, e),
        });
}

/// Open `ask` or `task` messages addressed directly to this agent.
pub fn open_direct_messages(snapshot: &Snapshot) -> Vec<&Message> {
    snapshot
        .messages
        .iter()
        .filter(|m| {
            snapshot.is_open(&m.id)
                && !m.from.eq_ignore_ascii_case(&snapshot.agent)
                && m.to.eq_ignore_ascii_case(&snapshot.agent)
                && matches!(m.kind.as_str(), "ask" | "task")
        })
        .collect()
}

/// True when a message already has an autopilot task or a linked build, so
/// import, auto-import, and the build hint skip it (one a2a message, one work
/// item).
pub fn message_handled(message_id: &str) -> bool {
    let source = format!("a2a:{}", message_id.trim());
    crate::autopilot::find_by_source(&source).is_some()
        || crate::build::find_by_source(&source).is_some()
}

/// Open direct asks/tasks that are not yet handled by a task or build.
pub fn open_direct_count(snapshot: &Snapshot) -> usize {
    open_direct_messages(snapshot)
        .into_iter()
        .filter(|m| !message_handled(&m.id))
        .count()
}

/// Throttled `open_direct_count` for status ticks. The mailbox scan runs at
/// most once per 5 s per hub instead of on every 250 ms UI tick.
pub fn open_direct_count_cached(now: i64) -> usize {
    use std::path::PathBuf;
    use std::sync::Mutex;
    static CACHE: Mutex<Option<(i64, PathBuf, usize)>> = Mutex::new(None);
    let Some(hub) = resolve_hub() else {
        return 0;
    };
    if let Ok(cache) = CACHE.lock()
        && let Some((at, cached_hub, count)) = cache.as_ref()
        && *cached_hub == hub
        && now >= *at
        && now.saturating_sub(*at) < 5000
    {
        return *count;
    }
    let snap = load_hub(&hub, None, now);
    let count = if snap.installed {
        open_direct_count(&snap)
    } else {
        0
    };
    if let Ok(mut cache) = CACHE.lock() {
        *cache = Some((now, hub, count));
    }
    count
}
