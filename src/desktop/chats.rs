use super::types::DesktopData;
use crate::config::{DESKTOP_SLOT, Profile};
use crate::fleet::DesktopSnapshot;
use crate::history::{self, ChatSummary};
use crate::util::{day_key, local_today_key};

/// Desktop threads in the same shape as CLI chats, on the pseudo desktop slot.
pub fn threads_as_chats(data: &DesktopData) -> Vec<ChatSummary> {
    data.threads
        .iter()
        .map(|t| ChatSummary {
            slot: DESKTOP_SLOT,
            project: t.project.clone(),
            project_root: String::new(),
            chat_id: t.thread_id.clone(),
            title: t.display_title(),
            created_at: if t.created_at > 0 {
                t.created_at
            } else {
                t.updated_at
            },
            updated_at: t.updated_at.max(t.created_at),
            desktop: Some(t.clone()),
            ..Default::default()
        })
        .collect()
}

/// Combine scanned CLI chats with desktop threads, newest first.
pub fn merge_chats(mut cli: Vec<ChatSummary>, desktop: &DesktopData) -> Vec<ChatSummary> {
    cli.extend(threads_as_chats(desktop));
    cli.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then(b.created_at.cmp(&a.created_at))
    });
    cli
}

/// CLI chats plus Freebuff desktop threads, newest first.
pub fn merged_chats(profiles: &[Profile], desktop: &DesktopData) -> Vec<ChatSummary> {
    merge_chats(history::scan_history(profiles), desktop)
}

/// Desktop threads created or updated today (local day).
pub fn today_threads(data: &DesktopData) -> u32 {
    let today = local_today_key();
    data.threads
        .iter()
        .filter(|t| {
            let ts = if t.updated_at > 0 {
                t.updated_at
            } else {
                t.created_at
            };
            day_key(ts) == today
        })
        .count() as u32
}

/// Compact live status of the desktop app for the fleet snapshot.
pub fn fleet_snapshot(data: &DesktopData) -> Option<DesktopSnapshot> {
    if !data.found {
        return None;
    }
    let today_count = today_threads(data);
    let working = data.threads.iter().filter(|t| t.working()).count() as u32;
    let active = data
        .threads
        .iter()
        .filter(|t| t.working())
        .max_by_key(|t| t.updated_at)
        .or_else(|| {
            data.threads
                .iter()
                .filter(|t| !t.archived)
                .max_by_key(|t| t.updated_at)
        });
    let mut snap = DesktopSnapshot {
        email: data.email.clone(),
        projects: data.projects.len() as u32,
        threads: data.threads.len() as u32,
        today_threads: today_count,
        working: working > 0,
        status: "idle".into(),
        ..Default::default()
    };
    if let Some(a) = active {
        snap.status = a.status().to_string();
        snap.active_title = a.display_title();
        snap.active_project = a.project.clone();
        snap.active_model = a.model.clone();
        snap.active_effort = a.effort.clone();
        snap.updated_at = a.updated_at.max(a.created_at);
    }
    Some(snap)
}
