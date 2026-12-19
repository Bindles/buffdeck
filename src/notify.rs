#![allow(dead_code)]
//! Desktop notifications and the in-app notification event list.
//!
//! Desktop notifications use one seam: when `BUFFDECK_NOTIFY_CMD` is set, that
//! command runs with the title and body as two arguments; otherwise `gdbus`
//! calls `org.freedesktop.Notifications.Notify`. `notify-send` is not used.
//! The bell list always collects events; desktop notifications obey the quiet
//! rule (`should_notify`: only when the window is not focused).

use serde::{Deserialize, Serialize};
use std::process::Command;

/// The bell list keeps the last 50 events.
pub const MAX_EVENTS: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EventKind {
    Reply,
    Dropped,
    TurnEnded,
    PeerOffline,
    Desktop,
    Rule,
    Budget,
    Autonomy,
    Info,
}

/// Where a click on a bell entry goes: a screen name and an optional chat id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventTarget {
    pub screen: String,
    #[serde(default)]
    pub chat_id: Option<String>,
}

impl EventTarget {
    fn screen(name: &str) -> Self {
        Self {
            screen: name.to_string(),
            chat_id: None,
        }
    }

    pub fn deck() -> Self {
        Self::screen("deck")
    }

    pub fn fleet() -> Self {
        Self::screen("fleet")
    }

    pub fn messages() -> Self {
        Self::screen("messages")
    }

    pub fn history(chat_id: &str) -> Self {
        Self {
            screen: "history".to_string(),
            chat_id: Some(chat_id.to_string()),
        }
    }

    pub fn stats() -> Self {
        Self::screen("stats")
    }

    pub fn settings() -> Self {
        Self::screen("settings")
    }

    pub fn visual() -> Self {
        Self::screen("visual")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotifyEvent {
    /// Time in milliseconds since the Unix epoch.
    pub at: i64,
    pub kind: EventKind,
    /// Account label or PC name.
    pub source: String,
    pub text: String,
    pub read: bool,
    pub target: EventTarget,
}

/// Per-kind switches from CONFIG. All kinds are on by default.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotifyPrefs {
    pub reply: bool,
    pub dropped: bool,
    pub turn_ended: bool,
    pub peer_offline: bool,
    pub desktop: bool,
    pub rule: bool,
    pub budget: bool,
    pub autonomy: bool,
}

impl Default for NotifyPrefs {
    fn default() -> Self {
        Self {
            reply: true,
            dropped: true,
            turn_ended: true,
            peer_offline: true,
            desktop: true,
            rule: true,
            budget: true,
            autonomy: true,
        }
    }
}

impl NotifyPrefs {
    pub fn allows(&self, kind: EventKind) -> bool {
        match kind {
            EventKind::Reply => self.reply,
            EventKind::Dropped => self.dropped,
            EventKind::TurnEnded => self.turn_ended,
            EventKind::PeerOffline => self.peer_offline,
            EventKind::Desktop => self.desktop,
            EventKind::Rule => self.rule,
            EventKind::Budget => self.budget,
            EventKind::Autonomy => self.autonomy,
            EventKind::Info => true,
        }
    }
}

/// The bell list: the last 50 events, newest first. It lives in memory and
/// keeps its entries across screen switches.
#[derive(Clone, Debug, Default)]
pub struct EventLog {
    entries: Vec<NotifyEvent>,
}

impl EventLog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one event. The newest event is at index 0; older events fall off
    /// after `MAX_EVENTS`.
    pub fn push(&mut self, event: NotifyEvent) {
        self.entries.insert(0, event);
        self.entries.truncate(MAX_EVENTS);
    }

    /// Collect an event for the bell and say whether its kind wants a desktop
    /// notification (`NotifyPrefs::allows`). The caller also checks
    /// `should_notify` for the quiet rule.
    pub fn push_event(
        &mut self,
        kind: EventKind,
        source: &str,
        text: &str,
        target: EventTarget,
        prefs: &NotifyPrefs,
    ) -> bool {
        self.push(NotifyEvent {
            at: now_ms(),
            kind,
            source: source.to_string(),
            text: text.to_string(),
            read: false,
            target,
        });
        prefs.allows(kind)
    }

    /// Newest first.
    pub fn entries(&self) -> &[NotifyEvent] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn unread(&self) -> usize {
        self.entries.iter().filter(|e| !e.read).count()
    }

    pub fn mark_all_read(&mut self) {
        for e in &mut self.entries {
            e.read = true;
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

/// Quiet rule: desktop notifications fire only when the window is not focused.
/// The bell list always collects events.
pub fn should_notify(window_focused: bool, enabled: bool) -> bool {
    enabled && !window_focused
}

/// Send one desktop notification. Never blocks the caller: the command is
/// spawned and not waited for. Failures are ignored.
pub fn notify(title: &str, body: &str) {
    if let Ok(cmd) = std::env::var("BUFFDECK_NOTIFY_CMD") {
        let cmd = cmd.trim();
        if !cmd.is_empty() {
            let _ = Command::new(cmd).arg(title).arg(body).spawn();
            return;
        }
    }
    let _ = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.Notifications",
            "--object-path",
            "/org/freedesktop/Notifications",
            "--method",
            "org.freedesktop.Notifications.Notify",
            "BuffDeck",
            "0",
            "",
            title,
            body,
            "[]",
            "{}",
            "5000",
        ])
        .spawn();
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::fs;
    use std::sync::Mutex;
    #[cfg(unix)]
    use std::time::{Duration, Instant};

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn event(at: i64, kind: EventKind) -> NotifyEvent {
        NotifyEvent {
            at,
            kind,
            source: "a1".into(),
            text: format!("event {}", at),
            read: false,
            target: EventTarget::deck(),
        }
    }

    #[test]
    fn event_log_caps_at_50_and_counts_unread() {
        let mut log = EventLog::new();
        for i in 0..55 {
            log.push(event(i, EventKind::Info));
        }
        assert_eq!(log.len(), MAX_EVENTS);
        assert_eq!(log.entries().len(), MAX_EVENTS);
        assert_eq!(log.entries()[0].at, 54, "newest event is first");
        assert_eq!(log.entries()[MAX_EVENTS - 1].at, 5, "oldest kept event");
        assert_eq!(log.unread(), MAX_EVENTS);
        log.mark_all_read();
        assert_eq!(log.unread(), 0);
        assert_eq!(log.len(), MAX_EVENTS, "entries stay after reading");
        log.clear();
        assert!(log.is_empty());
    }

    #[test]
    fn push_event_respects_prefs_and_always_collects() {
        let mut log = EventLog::new();
        let prefs = NotifyPrefs {
            reply: false,
            ..NotifyPrefs::default()
        };
        assert!(!log.push_event(
            EventKind::Reply,
            "a1",
            "answer",
            EventTarget::deck(),
            &prefs
        ));
        assert_eq!(log.len(), 1, "the bell collects disabled kinds too");
        assert!(log.push_event(
            EventKind::Dropped,
            "a1",
            "dropped",
            EventTarget::fleet(),
            &prefs
        ));
        assert_eq!(log.unread(), 2);
        assert_eq!(log.entries()[0].text, "dropped");
        assert_eq!(log.entries()[0].target, EventTarget::fleet());
        assert_eq!(
            EventTarget::history("chat-1").chat_id.as_deref(),
            Some("chat-1")
        );
        // Desktop activity and autonomy alerts are separate kinds and default on.
        assert!(NotifyPrefs::default().allows(EventKind::Desktop));
        assert!(NotifyPrefs::default().allows(EventKind::Autonomy));
        let no_auto = NotifyPrefs {
            autonomy: false,
            ..NotifyPrefs::default()
        };
        assert!(!no_auto.allows(EventKind::Autonomy));
        assert_eq!(EventTarget::visual().screen, "visual");
        assert!(log.push_event(
            EventKind::Desktop,
            "DESKTOP · App",
            "Finished · Fix login flow",
            EventTarget::history("desk-1"),
            &prefs
        ));
        assert_eq!(log.entries()[0].kind, EventKind::Desktop);
    }

    #[test]
    fn quiet_rule_only_notifies_when_unfocused_and_enabled() {
        assert!(should_notify(false, true));
        assert!(!should_notify(true, true));
        assert!(!should_notify(false, false));
        assert!(!should_notify(true, false));
    }

    #[cfg(unix)]
    #[test]
    fn notify_runs_fake_command_once() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "bd_notify_test_{}_{}",
            std::process::id(),
            now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let script = dir.join("fake-notify.sh");
        let record = dir.join("calls.txt");
        fs::write(
            &script,
            "#!/bin/sh\nprintf '%s|%s\\n' \"$1\" \"$2\" >> \"$BD_NOTIFY_RECORD\"\n",
        )
        .unwrap();
        crate::platform::make_executable(&script);

        let old_cmd = std::env::var_os("BUFFDECK_NOTIFY_CMD");
        let old_rec = std::env::var_os("BD_NOTIFY_RECORD");
        unsafe {
            std::env::set_var("BUFFDECK_NOTIFY_CMD", &script);
            std::env::set_var("BD_NOTIFY_RECORD", &record);
        }
        notify("Reply from a1", "the answer");
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut text = fs::read_to_string(&record).unwrap_or_default();
        while text.is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
            text = fs::read_to_string(&record).unwrap_or_default();
        }
        // Give a second call a chance to show up, then check there is exactly one.
        std::thread::sleep(Duration::from_millis(100));
        let text = fs::read_to_string(&record).unwrap_or_default();
        unsafe {
            match old_cmd {
                Some(v) => std::env::set_var("BUFFDECK_NOTIFY_CMD", v),
                None => std::env::remove_var("BUFFDECK_NOTIFY_CMD"),
            }
            match old_rec {
                Some(v) => std::env::set_var("BD_NOTIFY_RECORD", v),
                None => std::env::remove_var("BD_NOTIFY_RECORD"),
            }
        }
        let lines: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
        assert_eq!(lines, vec!["Reply from a1|the answer"]);
        let _ = fs::remove_dir_all(&dir);
    }
}
