#![allow(dead_code)]
//! Desktop notifications and the in-app notification event list.
//!
//! Desktop notifications use one seam: when `BUFFDECK_NOTIFY_CMD` is set, that
//! command runs with the title and body as two arguments; otherwise Linux uses
//! `gdbus` (`org.freedesktop.Notifications.Notify`) and Windows uses a hidden
//! PowerShell helper that first tries a native Windows toast (WinRT
//! `Windows.UI.Notifications`) and falls back to a WinForms balloon tip when
//! the toast path fails (for example under PowerShell 7, which cannot load
//! WinRT types). When the Windows tray icon option is on and its icon is
//! active, `crate::tray::show` shows the notice as a balloon from the
//! BuffDeck process first and the PowerShell helper is the fallback. `BD_NOTIFY_DRY=1` is a test-only switch that prints
//! `toast-ok`/`toast-fail:<reason>` without calling `Show`; real
//! notifications clear it. `notify-send` is not used. The bell list
//! always collects events; desktop notifications obey the quiet rule
//! (`should_notify`: only when the window is not focused).

use serde::{Deserialize, Serialize};
use std::process::Command;
#[cfg(windows)]
use std::process::Stdio;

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

#[cfg(windows)]
static NEEDS_CLICK: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Record the waiting item ID from a deliberate Needs You notice click.
#[cfg(windows)]
pub(crate) fn record_needs_click(item_id: &str) {
    if !item_id.trim().is_empty() {
        *NEEDS_CLICK.lock().unwrap_or_else(|e| e.into_inner()) = Some(item_id.to_string());
    }
}

/// Take the item ID of the last clicked Needs You notice, if any.
#[cfg(windows)]
pub(crate) fn take_needs_click() -> Option<String> {
    NEEDS_CLICK.lock().unwrap_or_else(|e| e.into_inner()).take()
}
fn game_active(names: &std::collections::BTreeSet<String>) -> bool {
    names.iter().any(|name| {
        name.starts_with("fortniteclient")
            || matches!(
                name.as_str(),
                "skyrimse" | "tesv" | "gamescope" | "gamemoderun"
            )
    })
}
fn quiet_for(os_state_accepts: bool, scan_ok: bool, game: bool) -> bool {
    !os_state_accepts || !scan_ok || game
}
#[cfg(windows)]
fn notification_state_allows(state: i32) -> bool {
    use windows_sys::Win32::UI::Shell::QUNS_ACCEPTS_NOTIFICATIONS;
    state == QUNS_ACCEPTS_NOTIFICATIONS
}
/// True when desktop alerts must stay quiet: OS fullscreen/busy/lock/quiet
/// state, unreadable process list, or a fullscreen game process. Shared by
/// the native toast helper and the drawn notice toast.
pub(crate) fn desktop_quiet() -> bool {
    #[cfg(windows)]
    let os_accepts = {
        use windows_sys::Win32::UI::Shell::SHQueryUserNotificationState;
        let mut state = 0;
        unsafe { SHQueryUserNotificationState(&mut state) == 0 && notification_state_allows(state) }
    };
    #[cfg(not(windows))]
    let os_accepts = true;
    let scan = crate::workers::running_processes();
    let game = scan.ok && game_active(&scan.names);
    quiet_for(os_accepts, scan.ok, game)
}
#[test]
fn game_alerts_stay_inside_buffdeck() {
    assert!(game_active(
        &["fortniteclient-win64-shipping".into()].into()
    ));
    assert!(game_active(&["skyrimse".into()].into()));
    assert!(!game_active(&["buffdeck".into()].into()));
}
#[test]
fn native_delivery_stays_quiet_in_games_and_non_accepting_desktop() {
    assert!(!quiet_for(true, true, false));
    assert!(quiet_for(false, true, false));
    assert!(quiet_for(true, false, false));
    assert!(quiet_for(true, true, true));
}
#[cfg(windows)]
#[test]
fn windows_notification_state_only_allows_normal_desktop() {
    use windows_sys::Win32::UI::Shell::{
        QUNS_ACCEPTS_NOTIFICATIONS, QUNS_BUSY, QUNS_NOT_PRESENT, QUNS_QUIET_TIME,
        QUNS_RUNNING_D3D_FULL_SCREEN,
    };
    assert!(notification_state_allows(QUNS_ACCEPTS_NOTIFICATIONS));
    for state in [
        QUNS_NOT_PRESENT,
        QUNS_BUSY,
        QUNS_RUNNING_D3D_FULL_SCREEN,
        QUNS_QUIET_TIME,
    ] {
        assert!(!notification_state_allows(state));
    }
}
#[cfg(windows)]
#[test]
fn needs_click_keeps_the_item_id_once() {
    let _ = take_needs_click();
    record_needs_click("fleet-abc");
    assert_eq!(take_needs_click().as_deref(), Some("fleet-abc"));
    assert_eq!(take_needs_click(), None);
    record_needs_click("  ");
    assert_eq!(take_needs_click(), None);
}

/// Send one desktop notification. Never blocks the caller: the command is
/// spawned and not waited for. Failures are ignored.
pub fn notify(title: &str, body: &str) {
    deliver(None, title, body);
}

/// Send the Needs You notice with the waiting item ID attached for a later
/// click. The item ID is kept only for the tray balloon path; the Windows
/// toast with the tray icon off stays display-only, so a click does nothing.
pub fn notify_needs(item_id: &str, title: &str, body: &str) {
    deliver(Some(item_id), title, body);
}
fn deliver(item_id: Option<&str>, title: &str, body: &str) {
    if let Ok(cmd) = std::env::var("BUFFDECK_NOTIFY_CMD") {
        let cmd = cmd.trim();
        if !cmd.is_empty() {
            let _ = Command::new(cmd).arg(title).arg(body).spawn();
            return;
        }
    }
    let item_id = item_id.map(str::to_owned);
    let (title, body) = (title.to_owned(), body.to_owned());
    std::thread::spawn(move || {
        if !desktop_quiet() {
            send_native(item_id.as_deref(), &title, &body)
        }
    });
}
fn send_native(item_id: Option<&str>, title: &str, body: &str) {
    #[cfg(windows)]
    {
        let shown = match item_id {
            Some(id) => crate::tray::show_needs(id, title, body),
            None => crate::tray::show(title, body),
        };
        if shown {
            return;
        }
        notify_windows(title, body);
    }
    #[cfg(not(windows))]
    {
        let _ = item_id;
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
}

/// UTF-8 bytes as lowercase hex. Used to pass notification text to PowerShell
/// through environment variables with no quoting or escaping risk.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn hex_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for b in text.as_bytes() {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Base64 of a UTF-16LE string for `powershell -EncodedCommand`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn powershell_encoded(script: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = script
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// PowerShell script for a hidden desktop notification. Title and body arrive in
/// `BD_NOTIFY_TITLE_HEX` and `BD_NOTIFY_BODY_HEX` (UTF-8 hex). The script first
/// tries a native Windows toast (WinRT `Windows.UI.Notifications`, AppId of
/// Windows PowerShell 5.1) and falls back to a hidden WinForms balloon tip when
/// any toast step fails. A real toast uses `duration="long"`, stays for the
/// shared hold time (`BD_NOTIFY_HOLD_MS`, from notice_toast::hold_ms), then
/// calls `Hide` (when available). With `BD_NOTIFY_DRY=1` it
/// builds the toast XML and notifier but never calls `Show`: it prints
/// `toast-ok` or `toast-fail:<reason>` and exits (headless checks, no visible
/// notification). `BD_NOTIFY_DRY` is test-only; `notify_windows` clears it.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn windows_notify_script() -> &'static str {
    r#"$ErrorActionPreference='Stop'
function BD-Dec([string]$h){
  if(-not $h){ return '' }
  $b=New-Object byte[] ([int]($h.Length/2))
  for($i=0;$i -lt $b.Length;$i++){ $b[$i]=[Convert]::ToByte($h.Substring($i*2,2),16) }
  [Text.Encoding]::UTF8.GetString($b)
}
function BD-Esc([string]$s){
  if(-not $s){ return '' }
  $s.Replace('&','&amp;').Replace('<','&lt;').Replace('>','&gt;').Replace('"','&quot;').Replace("'",'&apos;')
}
try { $title=BD-Dec $env:BD_NOTIFY_TITLE_HEX; $body=BD-Dec $env:BD_NOTIFY_BODY_HEX } catch { $title=''; $body='' }
$dry=($env:BD_NOTIFY_DRY -eq '1')
$hold=10000
try { if([int]$env:BD_NOTIFY_HOLD_MS -gt 0){ $hold=[int]$env:BD_NOTIFY_HOLD_MS } } catch {}
try {
  [void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
  [void][Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime]
  $xml=New-Object Windows.Data.Xml.Dom.XmlDocument
  $xml.LoadXml('<toast duration="long"><visual><binding template="ToastText02"><text id="1">' + (BD-Esc $title) + '</text><text id="2">' + (BD-Esc $body) + '</text></binding></visual></toast>')
  $toast=New-Object Windows.UI.Notifications.ToastNotification $xml
  $appId='{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'
  $notifier=[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($appId)
  if($dry){
    [Console]::Out.WriteLine('toast-ok')
    exit 0
  }
  $notifier.Show($toast)
  Start-Sleep -Milliseconds $hold
  try { $notifier.Hide($toast) } catch {}
  exit 0
} catch {
  if($dry){
    [Console]::Out.WriteLine('toast-fail:' + ($_.Exception.Message -replace '[\r\n]+',' '))
    exit 1
  }
}
$ErrorActionPreference='SilentlyContinue'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$ni=New-Object System.Windows.Forms.NotifyIcon
$ni.Icon=[System.Drawing.SystemIcons]::Information
$ni.BalloonTipTitle=$title
$ni.BalloonTipText=$body
$ni.Visible=$true
$ni.ShowBalloonTip($hold)
Start-Sleep -Milliseconds $hold
$ni.Dispose()
"#
}

/// Windows desktop notification: spawn a hidden PowerShell helper (native
/// toast first, WinForms balloon fallback), then reap it on a background thread
/// so a stuck process cannot linger. Returns at once; failures are ignored.
#[cfg(windows)]
fn notify_windows(title: &str, body: &str) {
    let Some(ps) = crate::platform::powershell_program() else {
        return;
    };
    let encoded = powershell_encoded(windows_notify_script());
    let spawned = crate::platform::hidden_command(ps.as_os_str())
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-EncodedCommand",
            &encoded,
        ])
        .env_remove("BD_NOTIFY_DRY")
        .env("BD_NOTIFY_TITLE_HEX", hex_encode(title))
        .env("BD_NOTIFY_BODY_HEX", hex_encode(body))
        .env(
            "BD_NOTIFY_HOLD_MS",
            crate::notice_toast::hold_ms(&format!("{title}\n{body}")).to_string(),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = spawned else {
        return;
    };
    let reap_ms = crate::notice_toast::hold_ms(&format!("{title}\n{body}")) + 6_000;
    std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(reap_ms as u64);
        loop {
            match child.try_wait() {
                Ok(Some(_)) | Err(_) => break,
                Ok(None) if std::time::Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(100)),
            }
        }
    });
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

    #[test]
    fn windows_notify_payload_is_encoded_safely() {
        // Hex carries quotes, backticks and non-ASCII with no escaping needed.
        assert_eq!(hex_encode("A'b`c"), "4127626063");
        assert_eq!(hex_encode("·ok"), "c2b76f6b");
        // Base64 of UTF-16LE "hi" (68 00 69 00) is aABpAA==.
        assert_eq!(powershell_encoded("hi"), "aABpAA==");
        let script = windows_notify_script();
        assert!(script.contains("NotifyIcon"));
        assert!(script.contains("ShowBalloonTip"));
        assert!(script.contains("BD_NOTIFY_TITLE_HEX"));
        assert!(script.contains("BD_NOTIFY_BODY_HEX"));
        // The title and body are never interpolated into the script text.
        let enc = powershell_encoded(script);
        assert!(
            enc.chars()
                .all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c))
        );
    }

    #[test]
    fn windows_notify_script_tries_toast_then_balloon_fallback() {
        let script = windows_notify_script();
        // Native WinRT toast first, WinForms balloon fallback later in the script.
        let toast_at = script
            .find("Windows.UI.Notifications")
            .expect("toast WinRT type");
        let balloon_at = script.find("ShowBalloonTip").expect("balloon fallback");
        assert!(toast_at < balloon_at, "toast is tried before the fallback");
        assert!(script.contains("ToastNotificationManager"));
        assert!(script.contains("CreateToastNotifier"));
        assert!(script.contains("ToastText02"));
        assert!(script.contains("duration=\"long\""));
        assert!(script.contains("WindowsPowerShell\\v1.0\\powershell.exe"));
        assert!(script.contains("Start-Sleep -Milliseconds $hold"));
        assert!(script.contains("$notifier.Hide($toast)"));
        assert!(script.contains("ShowBalloonTip($hold)"));
        assert!(script.contains("BD_NOTIFY_HOLD_MS"));
        assert!(!script.contains("12000"));
        // Title and body are XML-escaped before LoadXml.
        assert!(script.contains("$xml.LoadXml("));
        assert!(script.contains(".Replace('&','&amp;')"));
        assert!(script.contains(".Replace('<','&lt;')"));
        assert!(script.contains(".Replace('>','&gt;')"));
        assert!(script.contains(".Replace('\"','&quot;')"));
        assert!(script.contains(".Replace(\"'\",'&apos;')"));
        // Dry-run switch: checked before Show; Show exists only after it.
        let dry_at = script.find("BD_NOTIFY_DRY").expect("dry-run switch");
        let show_at = script.find("$notifier.Show($toast)").expect("toast Show");
        assert!(dry_at < show_at, "dry-run check comes before Show");
        assert!(script.contains("toast-ok"));
        assert!(script.contains("toast-fail:"));
        assert_eq!(
            script.matches("$notifier.Show($toast)").count(),
            1,
            "Show is called in the toast path only"
        );
        let hide_at = script.find("$notifier.Hide($toast)").expect("toast Hide");
        assert!(show_at < hide_at, "Hide comes after Show");
        assert!(
            script.contains("try { $notifier.Hide($toast) } catch {}"),
            "a missing Hide must not fall through to the balloon"
        );
        // Malformed hex cannot abort the script before the fallback.
        assert!(script.contains("catch { $title=''; $body='' }"));
        // Only the hex env vars carry model-free text into the script.
        assert!(script.contains("BD_NOTIFY_TITLE_HEX"));
        assert!(script.contains("BD_NOTIFY_BODY_HEX"));
    }

    /// Real hidden PowerShell dry run: builds the WinRT toast and notifier
    /// without calling `Show` (no visible notification), then prints the marker.
    #[cfg(windows)]
    #[test]
    fn windows_toast_dry_run_reaches_winrt_without_showing() {
        let Some(ps) = crate::platform::powershell_program() else {
            return;
        };
        let encoded = powershell_encoded(windows_notify_script());
        let out = crate::platform::hidden_command(ps.as_os_str())
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-EncodedCommand",
                &encoded,
            ])
            .env("BD_NOTIFY_DRY", "1")
            .env("BD_NOTIFY_TITLE_HEX", hex_encode("Dry & <run> \"ok\""))
            .env("BD_NOTIFY_BODY_HEX", hex_encode("No toast is shown"))
            .stdin(Stdio::null())
            .output()
            .expect("run hidden PowerShell dry run");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success() && stdout.contains("toast-ok"),
            "toast dry run failed: status={:?} stdout={stdout:?} stderr={stderr:?}",
            out.status
        );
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
