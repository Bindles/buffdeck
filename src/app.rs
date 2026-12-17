use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::config::{self, Profile, Settings, MAX_PROFILES, PROFILE_INPUT_IDS};
use crate::control::{self, Control, RouteAccount, RoutePeer, Routes};
use crate::fleet::{self, AgentBeat, FleetServer, LiveSnapshot, MachineSnapshot, PeerPoller, PeerState, ShareInfo};
use crate::history::{self, AgentNode, ChatSummary};
use crate::pty_session::{encode_key, PtySession, ScreenSnapshot};
use crate::stats::{self, StatsSummary};
use crate::theme::{self, hxa, hx, hsa, pal};
use crate::util::*;
use crate::widgets::*;

pub const TOPBAR_H: f32 = 54.0;
pub const RAIL_W: f32 = 62.0;
pub const TABBAR_H: f32 = 48.0;
pub const OUTER_PAD: f32 = 14.0;
pub const INPUT_IDS: [&str; 12] = [
    "cwd", "search", "peer", "nudge", "machine", "profile0", "profile1", "profile2", "profile3", "port", "msgkey",
    "msg",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nav {
    Deck,
    Fleet,
    Stats,
    History,
    Settings,
}

impl Nav {
    pub const ALL: [Nav; 5] = [Nav::Deck, Nav::Fleet, Nav::Stats, Nav::History, Nav::Settings];
    pub fn label(self) -> &'static str {
        match self {
            Nav::Deck => "DECK",
            Nav::Fleet => "FLEET",
            Nav::Stats => "STATS",
            Nav::History => "HISTORY",
            Nav::Settings => "CONFIG",
        }
    }
    pub fn icon(self) -> IconName {
        match self {
            Nav::Deck => IconName::Terminal,
            Nav::Fleet => IconName::Monitor,
            Nav::Stats => IconName::ChartPie,
            Nav::History => IconName::Clock,
            Nav::Settings => IconName::Settings,
        }
    }
    pub fn idx(self) -> usize {
        match self {
            Nav::Deck => 0,
            Nav::Fleet => 1,
            Nav::Stats => 2,
            Nav::History => 3,
            Nav::Settings => 4,
        }
    }
}

pub struct InputState {
    pub text: String,
    pub focus: FocusHandle,
}

/// How long a fresh CLI tab must settle before BuffDeck types a prompt into it.
/// The CLI can drop input typed earlier (more so when it resumes a crashed session).
const TAB_SETTLE_MS: i64 = 2600;
/// Minimum time between two prompts typed into the same tab. The CLI loses input
/// when two prompts arrive in the same instant.
const INJECT_GAP_MS: i64 = 500;
/// If the tab shows no prompt or model line, it counts ready after this long silence.
const READY_SILENCE_AFTER_MS: i64 = 7000;
const READY_SILENCE_MS: i64 = 900;
/// A tab that never shows a prompt is dropped after this long.
const READY_WAIT_MAX_MS: i64 = 120_000;
/// A queued prompt waits this long for its tab to start at all.
const TAB_START_GRACE_MS: i64 = 20_000;
/// A dead tab gets this long to finish its start before its prompt is dropped.
const DEAD_TAB_GRACE_MS: i64 = 5000;

/// Why a queued prompt cannot be typed into its tab yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InjectWait {
    Ready,
    NotYet,
    GiveUp,
}

/// Decision for one queued prompt: type it now, wait, or drop it with a reason.
fn inject_ready(tab_age_ms: i64, login_screen: bool, has_ui: bool, silent_for_ms: i64) -> InjectWait {
    if login_screen {
        // Typing would go into the login screen.
        return InjectWait::GiveUp;
    }
    if tab_age_ms < TAB_SETTLE_MS {
        return InjectWait::NotYet;
    }
    let ready = has_ui || (tab_age_ms > READY_SILENCE_AFTER_MS && silent_for_ms > READY_SILENCE_MS);
    if ready {
        InjectWait::Ready
    } else if tab_age_ms > READY_WAIT_MAX_MS {
        InjectWait::GiveUp
    } else {
        InjectWait::NotYet
    }
}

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

pub struct LiveState {
    pub session: Arc<PtySession>,
    pub snapshot: ScreenSnapshot,
    pub app_cursor: bool,
    pub seen_bytes: u64,
    pub last_bytes_time: i64,
    pub working: bool,
    pub working_since: i64,
    pub chat: Option<ChatSummary>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub chat_title: Option<String>,
    pub context_tokens: Option<u64>,
    pub context_percent: Option<f32>,
    pub last_activity_at: i64,
    pub selected_agent: Option<String>,
    pub last_chat_refresh: i64,
    pub continue_chat: Option<String>,
    pub last_meta_parse_ms: i64,
    pub dead_notified: bool,
    pub login_screen: bool,
    pub auto_reply_pending: bool,
    pub auto_reply_since: i64,
    /// When a prompt was last typed into this tab (ms); keeps a short gap between prompts.
    pub last_inject_at: i64,
}

impl LiveState {
    pub fn new(session: Arc<PtySession>, continue_chat: Option<String>) -> Self {
        let now = now_ms();
        Self {
            session,
            snapshot: ScreenSnapshot::default(),
            app_cursor: false,
            seen_bytes: 0,
            last_bytes_time: now,
            working: false,
            working_since: now,
            chat: None,
            model: None,
            effort: None,
            chat_title: None,
            context_tokens: None,
            context_percent: None,
            last_activity_at: now,
            selected_agent: None,
            last_chat_refresh: 0,
            continue_chat,
            last_meta_parse_ms: 0,
            dead_notified: false,
            login_screen: false,
            auto_reply_pending: false,
            auto_reply_since: 0,
            last_inject_at: 0,
        }
    }

    pub fn agents(&self) -> &[AgentNode] {
        self.chat.as_ref().map(|c| c.agents.as_slice()).unwrap_or(&[])
    }

    pub fn work_elapsed_ms(&self) -> u64 {
        if self.working {
            (now_ms() - self.working_since).max(0) as u64
        } else {
            0
        }
    }

}

pub struct AppView {
    pub settings: Settings,
    pub profiles: Vec<Profile>,
    pub chats: Vec<ChatSummary>,
    pub desktop: crate::desktop::DesktopData,
    pub stats: StatsSummary,
    pub nav: Nav,
    pub sessions: [Option<Arc<PtySession>>; MAX_PROFILES],
    pub live: [Option<LiveState>; MAX_PROFILES],
    pub active_tab: Option<usize>,
    pub want_grid: (u16, u16),
    pub cell_w: f32,
    pub inputs: HashMap<&'static str, InputState>,
    pub focus_root: FocusHandle,
    pub term_focus: [FocusHandle; MAX_PROFILES],
    pub focused_term: Option<usize>,
    pub nudge_open: bool,
    pub edit_layout: bool,
    pub dragging_divider: bool,
    pub history_selected: Option<String>,
    pub control: Arc<Control>,
    /// Last routes snapshot given to the router; the message box reads targets from it.
    pub routes: Routes,
    pub peers: PeerPoller,
    pub peer_states: Vec<PeerState>,
    pub fleet_server: Option<FleetServer>,
    pub fleet_server_port: u16,
    pub fleet_error: Option<String>,
    pub own_snapshot: Option<MachineSnapshot>,
    pub last_snapshot_ms: i64,
    pub last_history_scan_ms: i64,
    pub last_profiles_refresh_ms: i64,
    pub last_peers_copy_ms: i64,
    pub last_discovery_ms: i64,
    pub toast: Option<(String, u32, i64)>,
    pub cli_install_msg: Arc<Mutex<Option<String>>>,
    pub cli_installing: Arc<AtomicBool>,
    pub cli_seen_msg: Option<String>,
    pub last_minute: u32,
    pub last_msg_rev: u64,
    /// INSPECT agent message box: chosen target, active ask, and last result.
    pub msg_target: Option<String>,
    pub msg_wait: Option<MsgWait>,
    pub msg_job: u64,
    pub msg_done: Arc<Mutex<HashMap<u64, MsgReply>>>,
    pub msg_reply: Option<MsgReply>,
    pub history_selected_tools_only: bool,
}

/// Turn the router's `/ctl/send` JSON into the result shown in the message box.
fn msg_reply_from_response(resp: &serde_json::Value, label: &str) -> MsgReply {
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

/// Pick the message box target: the chosen one if still offered, else a live local
/// account other than the inspected tab, then any other local account, then any live
/// target, then the first target.
pub fn pick_message_target<'a>(
    targets: &'a [MsgTarget],
    chosen: Option<&str>,
    active: Option<usize>,
) -> Option<&'a MsgTarget> {
    if let Some(t) = chosen {
        if let Some(hit) = targets.iter().find(|x| x.target == t) {
            return Some(hit);
        }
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

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let font_id = window
            .text_system()
            .resolve_font(&font(FONT_MONO));
        let measured = f32::from(
            window
                .text_system()
                .layout_width(font_id, px(crate::views_deck::TERM_FONT), '0'),
        );
        let cell_w = if measured.is_finite() && measured > 4.0 && measured < 20.0 {
            measured
        } else {
            8.1
        };
        let settings = config::load_settings();
        theme::set_theme(&settings.theme);
        let profiles = config::detect_profiles(&settings);
        let desktop = crate::desktop::scan();
        let chats = crate::desktop::merged_chats(&profiles, &desktop);
        let stats = stats::compute_stats(&chats, 14);
        let mut inputs: HashMap<&'static str, InputState> = HashMap::new();
        for id in INPUT_IDS {
            let text = match id {
                "cwd" => {
                    if !settings.last_cwd.trim().is_empty() {
                        settings.last_cwd.clone()
                    } else {
                        config::default_cwd()
                    }
                }
                "machine" => settings.machine_name.clone(),
                "port" => settings.fleet_port.to_string(),
                "msgkey" => settings.msg_key.clone(),
                _ if id.starts_with("profile") => id[7..]
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| settings.profile_names.get(i).cloned())
                    .unwrap_or_default(),
                _ => String::new(),
            };
            inputs.insert(
                id,
                InputState {
                    text,
                    focus: cx.focus_handle(),
                },
            );
        }
        let peers = PeerPoller::start();
        peers.set_peers(settings.peers.clone());
        let control = Control::start();
        let mut app = Self {
            settings,
            profiles,
            chats,
            desktop,
            stats,
            nav: Nav::Deck,
            sessions: std::array::from_fn(|_| None),
            live: std::array::from_fn(|_| None),
            active_tab: Some(0),
            want_grid: (36, 112),
            cell_w,
            inputs,
            focus_root: cx.focus_handle(),
            term_focus: std::array::from_fn(|_| cx.focus_handle()),
            focused_term: None,
            nudge_open: false,
            edit_layout: false,
            dragging_divider: false,
            history_selected: None,
            control,
            routes: Routes::default(),
            peers,
            peer_states: Vec::new(),
            fleet_server: None,
            fleet_server_port: 0,
            fleet_error: None,
            own_snapshot: None,
            last_snapshot_ms: 0,
            last_history_scan_ms: now_ms(),
            last_profiles_refresh_ms: now_ms(),
            last_peers_copy_ms: 0,
            last_discovery_ms: 0,
            toast: None,
            cli_install_msg: Arc::new(Mutex::new(None)),
            cli_installing: Arc::new(AtomicBool::new(false)),
            cli_seen_msg: None,
            last_minute: u32::MAX,
            last_msg_rev: 0,
            msg_target: None,
            msg_wait: None,
            msg_job: 0,
            msg_done: Arc::new(Mutex::new(HashMap::new())),
            msg_reply: None,
            history_selected_tools_only: false,
        };
        app.sync_fleet_server();
        app.rebuild_snapshot();

        // Debug-build test hooks (ignored in release builds).
        #[cfg(debug_assertions)]
        {
            if std::env::var("BUFFDECK_DEV_EDIT").ok().as_deref() == Some("1") {
                app.settings.layout.right_open = true;
                app.edit_layout = true;
            }
            if let Ok(v) = std::env::var("BUFFDECK_DEV_START") {
                for slot in 0..MAX_PROFILES {
                    let want = v == "both" || v == "all" || v.parse::<usize>().ok() == Some(slot);
                    if want {
                        app.active_tab = Some(slot);
                        app.start_session(slot, None, window, cx);
                    }
                }
            }
            if let Ok(v) = std::env::var("BUFFDECK_DEV_THEME") {
                if !v.is_empty() {
                    app.apply_theme(&v, cx);
                }
            }
            if let Ok(v) = std::env::var("BUFFDECK_DEV_NAV") {
                app.nav = match v.as_str() {
                    "fleet" => Nav::Fleet,
                    "stats" => Nav::Stats,
                    "history" => Nav::History,
                    "settings" => Nav::Settings,
                    _ => Nav::Deck,
                };
            }
            if std::env::var("BUFFDECK_DEV_PICK").ok().as_deref() == Some("desktop") {
                app.history_selected = app.chats.iter().find(|c| c.is_desktop()).map(|c| c.key());
            }
            // "target|text": send one message from the INSPECT message box at startup.
            if let Ok(v) = std::env::var("BUFFDECK_DEV_MSG") {
                if let Some((target, text)) = v.split_once('|') {
                    app.msg_target = Some(target.to_string());
                    app.set_input_text("msg", text.to_string());
                    app.send_ui_message(window, cx);
                }
            }
        }

        // Background tick loop: event-driven redraws, faster only while a session is working.
        cx.spawn(async move |this, cx| {
            loop {
                let interval = match this.update(cx, |this, _| this.tick_interval_ms()) {
                    Ok(v) => v,
                    Err(_) => break,
                };
                cx.background_executor()
                    .timer(Duration::from_millis(interval))
                    .await;
                if this.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        app
    }

    pub fn tick_interval_ms(&self) -> u64 {
        if self.live.iter().flatten().any(|l| l.working) {
            80
        } else if self.live.iter().flatten().any(|l| l.session.alive()) {
            200
        } else {
            450
        }
    }

    pub fn any_working(&self) -> bool {
        self.live.iter().flatten().any(|l| l.working)
    }

    pub fn working_count(&self) -> usize {
        self.live.iter().flatten().filter(|l| l.working).count()
    }

    pub fn live_count(&self) -> usize {
        self.live.iter().flatten().count()
    }

    pub fn live_for(&self, slot: usize) -> Option<&LiveState> {
        self.live.get(slot).and_then(|l| l.as_ref())
    }

    pub fn toast(&mut self, msg: impl Into<String>, color: u32) {
        self.toast = Some((msg.into(), color, now_ms()));
    }

    pub fn save_settings(&self) {
        if let Err(e) = config::save_settings(&self.settings) {
            eprintln!("buffdeck: could not save settings: {}", e);
        }
    }

    pub fn refresh_profiles(&mut self, cx: &mut Context<Self>) {
        let fresh = config::detect_profiles(&self.settings);
        let changed = fresh.len() != self.profiles.len()
            || fresh.iter().zip(self.profiles.iter()).any(|(a, b)| {
                a.email != b.email || a.logged_in != b.logged_in || a.name != b.name
            });
        if changed {
            self.profiles = fresh;
            cx.notify();
        }
    }

    pub fn apply_theme(&mut self, name: &str, cx: &mut Context<Self>) {
        self.settings.theme = name.to_string();
        theme::set_theme(name);
        self.save_settings();
        cx.notify();
    }

    // ------------------------------------------------------------------ inputs

    pub fn input_text(&self, id: &str) -> &str {
        self.inputs.get(id).map(|s| s.text.as_str()).unwrap_or("")
    }

    pub fn set_input_text(&mut self, id: &'static str, text: impl Into<String>) {
        if let Some(s) = self.inputs.get_mut(id) {
            s.text = text.into();
        }
    }

    pub fn clear_input(&mut self, id: &'static str) {
        if let Some(s) = self.inputs.get_mut(id) {
            s.text.clear();
        }
    }

    pub fn focus_input(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self.inputs.get(id) {
            window.focus(&s.focus, cx);
            self.focused_term = None;
            cx.notify();
        }
    }

    pub fn paste_into_input(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let pasted = cx
            .read_from_clipboard()
            .and_then(|item| item.text().map(|t| t.to_string()));
        if let Some(text) = pasted {
            let clean: String = text.chars().filter(|c| *c != '\n' && *c != '\r').collect();
            if let Some(s) = self.inputs.get_mut(id) {
                s.text.push_str(&clean);
            }
            cx.notify();
        }
    }

    pub fn input_key(
        &mut self,
        id: &'static str,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &ev.keystroke;
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let alt = ks.modifiers.alt;
        match ks.key.as_str() {
            "enter" => {
                self.input_submit(id, window, cx);
                cx.stop_propagation();
                return;
            }
            "escape" => {
                window.focus(&self.focus_root, cx);
                cx.notify();
                cx.stop_propagation();
                return;
            }
            "backspace" => {
                if let Some(s) = self.inputs.get_mut(id) {
                    if ctrl {
                        let t = s.text.trim_end();
                        let cut = t.rfind(char::is_whitespace).map(|i| i + 1).unwrap_or(0);
                        s.text.truncate(cut);
                    } else {
                        s.text.pop();
                    }
                }
                cx.notify();
                cx.stop_propagation();
                return;
            }
            "v" if ctrl => {
                self.paste_into_input(id, cx);
                cx.stop_propagation();
                return;
            }
            _ => {}
        }
        if ctrl || alt {
            cx.stop_propagation();
            return;
        }
        let mut changed = false;
        if let Some(ch) = ks.key_char.as_deref() {
            if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
                if let Some(s) = self.inputs.get_mut(id) {
                    s.text.push_str(ch);
                    changed = true;
                }
            }
        } else if ks.key == "space" {
            if let Some(s) = self.inputs.get_mut(id) {
                s.text.push(' ');
                changed = true;
            }
        }
        if changed {
            cx.notify();
        }
        cx.stop_propagation();
    }

    pub fn input_submit(
        &mut self,
        id: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match id {
            "cwd" => {
                // Enter in the project path starts the next available account.
                let next = (0..MAX_PROFILES)
                    .find(|s| self.live[*s].is_none() && self.profiles.get(*s).map(|p| p.logged_in).unwrap_or(false))
                    .or_else(|| (0..MAX_PROFILES).find(|s| self.live[*s].is_none()));
                if let Some(slot) = next {
                    self.start_session(slot, None, window, cx);
                } else {
                    self.toast(format!("All {} account slots already have live sessions.", MAX_PROFILES), pal().amber);
                    cx.notify();
                }
            }
            "search" => {}
            "peer" => {
                let raw = self.input_text("peer").to_string();
                if let Some(addr) = config::normalize_peer_addr(&raw, self.settings.fleet_port) {
                    // Adding a PC by address also undoes an earlier manual removal.
                    self.settings.removed_peers.retain(|p| p != &addr);
                    if !self.settings.peers.contains(&addr) {
                        self.settings.peers.push(addr.clone());
                        self.peers.set_peers(self.settings.peers.clone());
                        self.save_settings();
                    }
                    self.clear_input("peer");
                    self.toast(format!("Peer added: {}", addr), pal().cyan);
                } else if !raw.trim().is_empty() {
                    self.toast("Enter a peer as host or host:port.", pal().rose);
                }
                cx.notify();
            }
            "nudge" => {
                let text = self.input_text("nudge").trim().to_string();
                if text.is_empty() {
                    return;
                }
                if let Some(slot) = self.active_tab {
                    if let Some(sess) = &self.sessions[slot] {
                        if sess.alive() {
                            sess.send_text(&text);
                            sess.write_bytes(b"\r");
                            self.clear_input("nudge");
                            self.focus_terminal(slot, window, cx);
                            self.toast("Sent to the CLI terminal.", pal().cyan);
                        } else {
                            self.toast("This session has ended. Start a new one.", pal().rose);
                        }
                    }
                } else {
                    self.toast("Start a session first.", pal().amber);
                }
                cx.notify();
            }
            "machine" => {
                let name = self.input_text("machine").trim().to_string();
                if !name.is_empty() {
                    self.settings.machine_name = name.clone();
                    self.save_settings();
                    self.set_input_text("machine", name);
                    self.update_share_beacon();
                    self.last_snapshot_ms = 0;
                    self.toast("PC name saved.", pal().cyan);
                }
                cx.notify();
            }
            "msgkey" => {
                let key: String = self
                    .input_text("msgkey")
                    .chars()
                    .filter(|c| c.is_ascii_graphic())
                    .take(64)
                    .collect();
                self.settings.msg_key = key.clone();
                self.save_settings();
                self.set_input_text("msgkey", key.clone());
                self.last_snapshot_ms = 0;
                if key.is_empty() {
                    self.toast(
                        "Message key cleared. Any LAN host with SHARE ON LAN can send prompts.",
                        pal().amber,
                    );
                } else {
                    self.toast("Message key saved. Use the same key on your other PCs.", pal().cyan);
                }
                cx.notify();
            }
            "msg" => self.send_ui_message(window, cx),
            _ if id.starts_with("profile") => {
                if let Some(slot) = PROFILE_INPUT_IDS.iter().position(|p| *p == id) {
                    let name = self.input_text(id).trim().to_string();
                    while self.settings.profile_names.len() < MAX_PROFILES {
                        self.settings.profile_names.push(String::new());
                    }
                    self.settings.profile_names[slot] = name;
                    self.save_settings();
                    self.refresh_profiles(cx);
                    self.last_snapshot_ms = 0;
                }
                cx.notify();
            }
            "port" => {
                let raw = self.input_text("port").trim().to_string();
                if let Ok(p) = raw.parse::<u16>() {
                    if p > 0 {
                        self.settings.fleet_port = p;
                        if let Some(s) = self.inputs.get_mut("port") {
                            s.text = p.to_string();
                        }
                        self.save_settings();
                        self.sync_fleet_server();
                        self.last_snapshot_ms = 0;
                        self.toast(format!("Fleet port set to {}.", p), pal().cyan);
                    }
                } else {
                    self.toast("Port must be a number between 1 and 65535.", pal().rose);
                }
                cx.notify();
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ agent message box

    /// Targets the INSPECT message box can send to, from the router's own routes.
    pub fn message_targets(&self) -> Vec<MsgTarget> {
        message_targets_from_routes(&self.routes)
    }

    /// The chosen target if it still exists, else a sensible default.
    pub fn selected_message_target<'a>(&self, targets: &'a [MsgTarget]) -> Option<&'a MsgTarget> {
        pick_message_target(targets, self.msg_target.as_deref(), self.active_tab)
    }

    /// Send the INSPECT message box text to the chosen target and wait for the reply
    /// on a background thread (the router blocks `ask` callers until a reply or drop).
    pub fn send_ui_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.msg_wait.is_some() {
            return;
        }
        let text = self.input_text("msg").trim().to_string();
        if text.is_empty() {
            self.toast("Type a message first.", pal().amber);
            cx.notify();
            return;
        }
        let targets = self.message_targets();
        let Some(sel) = self.selected_message_target(&targets) else {
            self.toast(
                "No logged-in account or online PC can receive a message yet.",
                pal().amber,
            );
            cx.notify();
            return;
        };
        let target = sel.target.clone();
        let label = sel.label.clone();
        self.msg_target = Some(target.clone());
        self.clear_input("msg");
        self.msg_reply = None;
        self.msg_job = self.msg_job.wrapping_add(1);
        let job = self.msg_job;
        self.msg_wait = Some(MsgWait {
            label: label.clone(),
            preview: one_line(&text, 56),
            started_ms: now_ms(),
        });
        if let Ok(mut g) = self.msg_done.lock() {
            g.clear();
        }
        let control = self.control.clone();
        let done = self.msg_done.clone();
        // Wait up to the router's maximum in the background: the UI shows "no reply
        // yet" after the normal ask time, and a late reply still replaces that box.
        let timeout_ms = control::MAX_TIMEOUT_SECS * 1000;
        std::thread::spawn(move || {
            let resp = control.handle_send(&target, &text, None, true, timeout_ms);
            let reply = msg_reply_from_response(&resp, &label);
            if let Ok(mut g) = done.lock() {
                g.insert(job, reply);
            }
        });
        self.focus_input("msg", window, cx);
        cx.notify();
    }

    /// Hide the waiting strip. The message stays pending in the router (it can be
    /// cancelled in FLEET → AGENT MESSAGES); a late reply for this ask still appears
    /// in the box.
    pub fn cancel_ui_message_wait(&mut self, cx: &mut Context<Self>) {
        self.msg_wait = None;
        cx.notify();
    }

    // ------------------------------------------------------------------ sessions

    pub fn focus_terminal(&mut self, slot: usize, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.term_focus[slot], cx);
        self.focused_term = Some(slot);
        self.active_tab = Some(slot);
        cx.notify();
    }

    pub fn start_session(
        &mut self,
        slot: usize,
        continue_chat: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.spawn_session(slot, continue_chat, true, Some(window), cx);
    }

    /// Start a CLI tab. `focus` is false for tabs started quietly to receive a message.
    pub fn spawn_session(
        &mut self,
        slot: usize,
        continue_chat: Option<&str>,
        focus: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if slot >= MAX_PROFILES {
            return;
        }
        if self.sessions[slot].is_some() {
            if focus {
                self.active_tab = Some(slot);
                if let Some(window) = window {
                    self.focus_terminal(slot, window, cx);
                }
            }
            return;
        }
        if !config::cli_installed() {
            if focus {
                self.toast("Freebuff CLI not found. Open CONFIG to install it.", pal().rose);
                self.nav = Nav::Settings;
                cx.notify();
            }
            return;
        }
        let profile = self.profiles[slot].clone();

        let cwd = if let Some(chat_id) = continue_chat {
            let found = self.chats.iter().find(|c| c.slot == slot && c.chat_id == chat_id);
            found
                .map(|c| c.project_root.clone())
                .filter(|p| std::path::Path::new(p).is_dir())
                .unwrap_or_else(|| config::clean_cwd(self.input_text("cwd")))
        } else {
            let typed = self.input_text("cwd").to_string();
            let cleaned = config::clean_cwd(&typed);
            if std::path::Path::new(&cleaned).is_dir() {
                cleaned
            } else if focus {
                let fallback = config::default_cwd();
                self.toast(format!("Folder not found: {}. Using {}", typed.trim(), fallback), pal().amber);
                self.set_input_text("cwd", fallback.clone());
                fallback
            } else {
                config::default_cwd()
            }
        };
        let _ = std::fs::create_dir_all(&profile.config_dir);
        self.settings.last_cwd = cwd.clone();
        self.save_settings();

        let cli_bin = config::cli_bin();
        let wasm = config::default_cli_dir().join("tree-sitter.wasm");
        let (rows, cols) = self.want_grid;
        match PtySession::spawn(
            &cli_bin,
            &profile.config_dir,
            &cwd,
            continue_chat,
            rows,
            cols,
            Some(wasm.as_path()),
            slot,
        ) {
            Ok(sess) => {
                self.sessions[slot] = Some(sess.clone());
                let mut live = LiveState::new(sess.clone(), continue_chat.map(|s| s.to_string()));
                live.last_chat_refresh = 0;
                self.live[slot] = Some(live);
                self.last_history_scan_ms = 0;
                self.update_routes();
                if focus {
                    self.active_tab = Some(slot);
                    self.nav = Nav::Deck;
                    if let Some(window) = window {
                        window.focus(&self.term_focus[slot], cx);
                    }
                    self.focused_term = Some(slot);
                    if !profile.logged_in {
                        self.toast(format!("{} is not logged in yet: press Enter in the terminal, then finish login in your browser.", profile.name), pal().amber);
                    } else {
                        self.toast(format!("Started {} in {}", profile.name, stats::shorten_path(&cwd)), pal().cyan);
                    }
                } else {
                    self.toast(format!("Started {} for an incoming message", profile.name), pal().cyan);
                }
            }
            Err(e) => {
                self.toast(format!("Could not start CLI: {}", e), pal().rose);
            }
        }
        cx.notify();
    }

    pub fn close_session(&mut self, slot: usize, cx: &mut Context<Self>) {
        if let Some(live) = self.live[slot].take() {
            live.session.terminate();
        }
        self.sessions[slot] = None;
        if self.focused_term == Some(slot) {
            self.focused_term = None;
        }
        if self.active_tab == Some(slot) {
            self.active_tab = (0..MAX_PROFILES)
                .find(|s| *s != slot && self.sessions[*s].is_some())
                .or_else(|| (0..MAX_PROFILES).find(|s| self.sessions[*s].is_some()));
        }
        self.last_history_scan_ms = 0;
        self.last_snapshot_ms = 0;
        self.update_routes();
        self.refresh_profiles(cx);
        cx.notify();
    }

    pub fn send_key_bytes(&mut self, slot: usize, bytes: &[u8], cx: &mut Context<Self>) {
        if let Some(sess) = &self.sessions[slot] {
            if sess.alive() {
                sess.write_bytes(bytes);
                if let Some(live) = &mut self.live[slot] {
                    live.last_activity_at = now_ms();
                }
            }
        }
        cx.notify();
    }

    pub fn on_terminal_key(
        &mut self,
        slot: usize,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &ev.keystroke;
        if ks.modifiers.alt && !ks.modifiers.control {
            let target = match ks.key.as_str() {
                "1" => Some(0usize),
                "2" => Some(1usize),
                "3" => Some(2usize),
                "4" => Some(3usize),
                _ => None,
            };
            if let Some(t) = target {
                self.active_tab = Some(t);
                if self.sessions[t].is_some() {
                    self.focus_terminal(t, window, cx);
                } else {
                    cx.notify();
                }
                cx.stop_propagation();
                return;
            }
        }
        if self.focused_term != Some(slot) {
            return;
        }
        let ctrl = ks.modifiers.control;
        let shift = ks.modifiers.shift;
        // Ctrl+Shift+V pastes clipboard text into the CLI.
        if ctrl && shift && ks.key.eq_ignore_ascii_case("v") {
            let pasted = cx
                .read_from_clipboard()
                .and_then(|item| item.text().map(|t| t.to_string()));
            if let (Some(text), Some(live)) = (pasted, self.live[slot].as_ref()) {
                live.session.send_text(&text);
            }
            cx.stop_propagation();
            return;
        }
        let app_cursor = self.live[slot].as_ref().map(|l| l.app_cursor).unwrap_or(false);
        if let Some(bytes) = encode_key(
            &ks.key,
            ks.key_char.as_deref(),
            ctrl,
            ks.modifiers.alt,
            shift,
            app_cursor,
        ) {
            if let Some(sess) = &self.sessions[slot] {
                if sess.alive() {
                    sess.write_bytes(&bytes);
                    if let Some(live) = &mut self.live[slot] {
                        live.last_activity_at = now_ms();
                    }
                }
            }
        }
        cx.stop_propagation();
    }

    // ------------------------------------------------------------------ fleet + snapshot

    pub fn sync_fleet_server(&mut self) {
        if self.settings.share_fleet {
            let port = self.settings.fleet_port;
            if self.fleet_server.is_none() || self.fleet_server_port != port {
                self.fleet_server = None;
                match FleetServer::start(port, Some(self.control.clone())) {
                    Ok(s) => {
                        self.fleet_server_port = port;
                        self.fleet_server = Some(s);
                        self.fleet_error = None;
                    }
                    Err(e) => {
                        self.fleet_server_port = 0;
                        self.fleet_error = Some(e);
                    }
                }
            }
        } else {
            self.fleet_server = None;
            self.fleet_server_port = 0;
            self.fleet_error = None;
        }
        self.update_share_beacon();
    }

    /// Tell the LAN discovery thread what to announce (only while sharing works).
    pub fn update_share_beacon(&self) {
        let info = if self.settings.share_fleet && self.fleet_error.is_none() && self.fleet_server.is_some() {
            Some(ShareInfo {
                beacon_id: config::beacon_id(),
                machine_name: if self.settings.machine_name.trim().is_empty() {
                    config::hostname()
                } else {
                    self.settings.machine_name.clone()
                },
                port: self.settings.fleet_port,
            })
        } else {
            None
        };
        self.peers.set_share(info);
    }

    pub fn set_share_fleet(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.share_fleet = on;
        self.save_settings();
        self.sync_fleet_server();
        self.last_snapshot_ms = 0;
        if on {
            if let Some(err) = &self.fleet_error {
                let e = err.clone();
                self.toast(e, pal().rose);
            } else {
                let ip = config::local_ip().unwrap_or_else(|| "127.0.0.1".into());
                self.toast(format!("Sharing fleet at http://{}:{}/fleet", ip, self.settings.fleet_port), pal().cyan);
            }
        }
        cx.notify();
    }

    pub fn remove_peer(&mut self, addr: &str, cx: &mut Context<Self>) {
        self.settings.peers.retain(|p| p != addr);
        // Remember it so LAN discovery does not add the same PC back later.
        if !self.settings.removed_peers.iter().any(|p| p == addr) {
            self.settings.removed_peers.push(addr.to_string());
        }
        if let Some(st) = self.peer_states.iter().find(|s| s.addr == addr) {
            if let Some(snap) = &st.snapshot {
                for id in [&snap.beacon_id, &snap.machine_id] {
                    if !id.is_empty() && !self.settings.removed_peers.iter().any(|p| p == id) {
                        self.settings.removed_peers.push(id.clone());
                    }
                }
            }
        }
        self.peers.set_peers(self.settings.peers.clone());
        self.save_settings();
        cx.notify();
    }

    pub fn live_snapshot_for(&self, slot: usize) -> Option<LiveSnapshot> {
        let live = self.live_for(slot)?;
        let chat = live.chat.as_ref();
        let mut agents: Vec<AgentBeat> = Vec::new();
        if let Some(c) = chat {
            for n in &c.agents {
                let count: u32 = n.tools.iter().map(|(_, c)| *c).sum();
                let state = if n.is_sub {
                    if n.running { "working" } else { "done" }
                } else if live.working || n.running {
                    "working"
                } else {
                    "idle"
                };
                agents.push(AgentBeat {
                    name: n.name.clone(),
                    template: n.template.clone(),
                    is_sub: n.is_sub,
                    state: state.into(),
                    steps_done: n.steps_done,
                    context_tokens: n.context_tokens,
                    tool_count: count,
                    last_tool: n.last_tool.clone(),
                    task: n.task.clone(),
                    duration_ms: n.duration_ms,
                });
            }
        }
        let last_prompt = chat.map(|c| c.last_prompt.clone()).filter(|s| !s.is_empty());
        let last_prompt_at = chat
            .map(|c| if c.updated_at > 0 { c.updated_at } else { c.created_at })
            .filter(|t| *t > 0);
        let chat_title = live
            .chat_title
            .clone()
            .or_else(|| chat.map(|c| c.title.clone()))
            .filter(|s| !s.is_empty() && s != "New chat");
        Some(LiveSnapshot {
            working: live.working,
            cwd: live.session.cwd.clone(),
            last_prompt,
            last_prompt_at,
            last_activity_at: Some(live.last_activity_at),
            context_tokens: live.context_tokens.or_else(|| chat.map(|c| c.context_tokens).filter(|t| *t > 0)),
            context_percent: live.context_percent,
            model: live.model.clone(),
            chat_id: chat.map(|c| c.chat_id.clone()),
            chat_title,
            agents,
        })
    }

    /// Add PCs found on the LAN (already verified by the discovery thread) to the peer list.
    fn sync_discovered(&mut self, now: i64) -> bool {
        if now - self.last_discovery_ms <= 1000 {
            return false;
        }
        self.last_discovery_ms = now;
        let found = self.peers.discovered();
        let own = config::beacon_id();
        let mut added: Vec<String> = Vec::new();
        for d in found {
            if d.beacon_id == own
                || self.settings.removed_peers.iter().any(|x| x == &d.beacon_id || x == &d.addr)
                || self.settings.peers.iter().any(|p| p == &d.addr)
            {
                continue;
            }
            // Same PC already online under another address (for example added by hand):
            // do not add a second peer entry for it.
            let d_port = d.addr.rsplit_once(':').map(|(_, p)| p.to_string());
            let already_known = self.settings.peers.iter().any(|p| {
                if p.rsplit_once(':').map(|(_, port)| port.to_string()) != d_port {
                    return false;
                }
                self.peer_states.iter().any(|st| {
                    st.addr == *p
                        && st.ok
                        && st
                            .snapshot
                            .as_ref()
                            .map(|s| {
                                s.beacon_id == d.beacon_id
                                    || (!d.machine_name.trim().is_empty()
                                        && (s.machine_name == d.machine_name
                                            || s.hostname == d.machine_name))
                            })
                            .unwrap_or(false)
                })
            });
            if already_known {
                continue;
            }
            // Same PC seen at a new address (DHCP): replace the old address.
            let old_addr = self
                .peer_states
                .iter()
                .find(|s| s.snapshot.as_ref().map(|m| m.beacon_id == d.beacon_id).unwrap_or(false))
                .map(|s| s.addr.clone());
            if let Some(old) = old_addr {
                self.settings.peers.retain(|p| p != &old);
            }
            self.settings.peers.push(d.addr.clone());
            let label = if d.machine_name.trim().is_empty() {
                d.addr.clone()
            } else {
                format!("{} ({})", one_line(&d.machine_name, 40), d.addr)
            };
            added.push(label);
        }
        if added.is_empty() {
            return false;
        }
        self.peers.set_peers(self.settings.peers.clone());
        self.save_settings();
        self.last_snapshot_ms = 0;
        self.toast(format!("Found on the LAN: {}", added.join(", ")), pal().cyan);
        true
    }

    /// Give the message router the current list of local tabs and known PCs.
    pub fn update_routes(&mut self) {
        let pc_name = if self.settings.machine_name.trim().is_empty() {
            config::hostname()
        } else {
            self.settings.machine_name.clone()
        };
        let accounts: Vec<RouteAccount> = self
            .profiles
            .iter()
            .map(|p| {
                let live = self.live_for(p.slot);
                RouteAccount {
                    slot: p.slot,
                    name: p.name.clone(),
                    logged_in: p.logged_in,
                    live: live.is_some(),
                    cwd: live.map(|l| l.session.cwd.clone()).unwrap_or_default(),
                    working: live.map(|l| l.working).unwrap_or(false),
                }
            })
            .collect();
        // One route per PC: the same machine can show up under several addresses
        // (added by hand, found by discovery on another interface). Prefer the online
        // entry, and a LAN address over loopback.
        let mut peers: Vec<RoutePeer> = Vec::new();
        let mut peer_index: HashMap<String, usize> = HashMap::new();
        for st in &self.peer_states {
            let snap = st.snapshot.as_ref();
            let name = snap
                .map(|s| {
                    if s.machine_name.trim().is_empty() {
                        s.hostname.clone()
                    } else {
                        s.machine_name.clone()
                    }
                })
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| st.addr.clone());
            let hostname = snap.map(|s| s.hostname.clone()).unwrap_or_default();
            let accounts: Vec<RouteAccount> = snap
                .map(|s| {
                    s.accounts
                        .iter()
                        .filter(|a| a.slot < MAX_PROFILES)
                        .map(|a| RouteAccount {
                            slot: a.slot,
                            name: a.name.clone(),
                            logged_in: a.logged_in,
                            live: a.live,
                            cwd: a.cwd.clone().unwrap_or_default(),
                            working: a.status == "working",
                        })
                        .collect()
                })
                .unwrap_or_default();
            let key = snap
                .map(|s| {
                    if !s.beacon_id.is_empty() {
                        s.beacon_id.clone()
                    } else if !s.machine_id.is_empty() {
                        s.machine_id.clone()
                    } else {
                        st.addr.clone()
                    }
                })
                .unwrap_or_else(|| st.addr.clone());
            let rp = RoutePeer {
                addr: st.addr.clone(),
                name,
                hostname,
                ok: st.ok,
                accounts,
            };
            if let Some(&i) = peer_index.get(&key) {
                let cur = &peers[i];
                let better = (rp.ok && !cur.ok)
                    || (rp.ok == cur.ok
                        && cur.addr.starts_with("127.0.0.1:")
                        && !rp.addr.starts_with("127.0.0.1:"));
                if better {
                    peers[i] = rp;
                }
                continue;
            }
            peer_index.insert(key, peers.len());
            peers.push(rp);
        }
        let sharing =
            self.settings.share_fleet && self.fleet_error.is_none() && self.fleet_server.is_some();
        let share_error = if self.settings.share_fleet {
            self.fleet_error.clone().unwrap_or_default()
        } else {
            String::new()
        };
        let routes = Routes {
            pc_name,
            hostname: config::hostname(),
            local_ip: config::local_ip().unwrap_or_default(),
            fleet_port: if sharing { self.settings.fleet_port } else { 0 },
            sharing,
            share_error,
            msg_key: self
                .settings
                .msg_key
                .chars()
                .filter(|c| c.is_ascii_graphic())
                .take(64)
                .collect(),
            accounts,
            peers,
        };
        self.routes = routes.clone();
        self.control.set_routes(routes);
    }

    /// Type queued agent messages into their target terminals. Messages for tabs that
    /// are still starting stay in the queue until the CLI is ready for input.
    pub fn deliver_injections(&mut self, now: i64) -> bool {
        let injs = self.control.take_injections();
        if injs.is_empty() {
            return false;
        }
        let mut changed = false;
        let mut requeue: Vec<control::Injection> = Vec::new();
        for inj in injs {
            let slot = inj.slot;
            if slot >= MAX_PROFILES {
                self.control.drop_injection(&inj, "the target slot does not exist");
                continue;
            }
            let Some(sess) = self.sessions[slot].clone() else {
                // No session yet: the tick loop starts queued tabs. If none starts,
                // drop the prompt after a short wait so the failure is visible.
                if now - inj.created_at > TAB_START_GRACE_MS {
                    self.control.drop_injection(&inj, "the tab did not start");
                    eprintln!(
                        "buffdeck: dropped a queued message for a{} (the tab did not start)",
                        slot + 1
                    );
                } else {
                    requeue.push(inj);
                }
                continue;
            };
            if !sess.alive() {
                // The tab died before the message could be typed; drop it after a short wait.
                if now - sess.started_at > DEAD_TAB_GRACE_MS {
                    self.control.drop_injection(&inj, "the tab is not running");
                    eprintln!(
                        "buffdeck: dropped a queued message for a{} (the tab is not running)",
                        slot + 1
                    );
                    continue;
                }
                requeue.push(inj);
                continue;
            }
            let wait = match self.live[slot].as_ref() {
                Some(l) => {
                    // A chat folder can exist before the TUI is ready for input (a
                    // resumed crashed session writes only a log at first), so wait for
                    // real UI: the model or title line, or a chat with messages.
                    let has_ui = l.model.is_some()
                        || l.chat_title.is_some()
                        || l.chat.as_ref().map(|c| c.messages > 0).unwrap_or(false);
                    inject_ready(
                        now - sess.started_at,
                        l.login_screen,
                        has_ui,
                        now - l.last_bytes_time,
                    )
                }
                None => InjectWait::NotYet,
            };
            match wait {
                InjectWait::Ready => {}
                InjectWait::NotYet => {
                    requeue.push(inj);
                    continue;
                }
                InjectWait::GiveUp => {
                    self.control.drop_injection(
                        &inj,
                        "the tab was not ready (login screen or no prompt)",
                    );
                    eprintln!(
                        "buffdeck: dropped a queued message for a{} (the tab was not ready)",
                        slot + 1
                    );
                    continue;
                }
            }
            // Type one message per slot and leave a short gap before the next one.
            let since_last = self
                .live[slot]
                .as_ref()
                .map(|l| now - l.last_inject_at)
                .unwrap_or(i64::MAX);
            if since_last < INJECT_GAP_MS {
                requeue.push(inj);
                continue;
            }
            sess.send_text(&inj.text);
            sess.write_bytes(b"\r");
            eprintln!(
                "buffdeck: typed message #{} into a{} ({} ms after the tab started)",
                inj.id,
                slot + 1,
                (now - sess.started_at).max(0)
            );
            if let Some(live) = self.live[slot].as_mut() {
                live.last_activity_at = now;
                live.last_inject_at = now;
            }
            changed = true;
        }
        for inj in requeue.into_iter().rev() {
            self.control.requeue_injection(inj);
        }
        changed
    }

    pub fn rebuild_snapshot(&mut self) {
        let live: Vec<Option<LiveSnapshot>> = (0..MAX_PROFILES).map(|s| self.live_snapshot_for(s)).collect();
        let snap = fleet::build_snapshot(&self.settings, &self.profiles, &self.chats, &self.stats, &live, crate::desktop::fleet_snapshot(&self.desktop));
        if let Some(server) = &self.fleet_server {
            server.update(&snap);
        }
        self.own_snapshot = Some(snap);
        self.last_snapshot_ms = now_ms();
        self.update_routes();
    }

    // ------------------------------------------------------------------ CLI installer

    pub fn install_cli(&mut self, cx: &mut Context<Self>) {
        if self.cli_installing.load(Ordering::Relaxed) {
            return;
        }
        self.cli_installing.store(true, Ordering::Relaxed);
        if let Ok(mut g) = self.cli_install_msg.lock() {
            *g = Some("Downloading the official Freebuff CLI v0.2.39 (about 52 MB) and checking its checksum…".into());
        }
        let msg = self.cli_install_msg.clone();
        let flag = self.cli_installing.clone();
        let dir = config::default_cli_dir();
        std::thread::spawn(move || {
            let result = do_install_cli(&dir);
            if let Ok(mut g) = msg.lock() {
                *g = Some(result);
            }
            flag.store(false, Ordering::Relaxed);
        });
        cx.notify();
    }

    // ------------------------------------------------------------------ periodic tick

    pub fn tick(&mut self, cx: &mut Context<Self>) {
        let now = now_ms();
        let mut dirty = false;

        // Tabs that an incoming agent message asked us to start. This runs in the tick
        // loop, not in render: a covered or minimized window does not render.
        for slot in self.control.take_starts() {
            if slot < MAX_PROFILES && self.sessions[slot].is_none() {
                self.spawn_session(slot, None, false, None, cx);
            }
        }

        // Install / CLI background message.
        let cli_msg_arc = self.cli_install_msg.clone();
        let cli_msg_now = cli_msg_arc.lock().ok().and_then(|g| g.clone());
        if let Some(msg) = cli_msg_now {
            if self.cli_seen_msg.as_ref() != Some(&msg) {
                self.cli_seen_msg = Some(msg.clone());
                let color = if msg.starts_with("ok:") {
                    self.last_history_scan_ms = 0;
                    self.last_profiles_refresh_ms = 0;
                    pal().lime
                } else if msg.starts_with("err:") {
                    pal().rose
                } else {
                    pal().cyan
                };
                self.toast(
                    msg.trim_start_matches("ok:")
                        .trim_start_matches("err:")
                        .trim(),
                    color,
                );
                dirty = true;
            }
        }

        // Terminal sessions: feed screen snapshots and live status.
        for slot in 0..MAX_PROFILES {
            let Some(live_before) = self.live[slot].as_ref() else {
                continue;
            };
            let sess = live_before.session.clone();
            let bytes = sess.bytes_since();
            let alive = sess.alive();
            let focused = self.focused_term == Some(slot);
            let bytes_changed = bytes != live_before.seen_bytes;
            let need_snap = bytes_changed || now - live_before.last_meta_parse_ms > 1500;
            if need_snap {
                let snap = sess.snapshot(focused);
                let text = snap.text.clone();
                let parsed_meta = parse_screen_meta(&text);
                if let Some(live) = self.live[slot].as_mut() {
                    live.snapshot = snap;
                    live.app_cursor = sess
                        .parser
                        .lock()
                        .map(|p| p.screen().application_cursor())
                        .unwrap_or(false);
                    live.seen_bytes = bytes;
                    live.last_meta_parse_ms = now;
                    if bytes_changed {
                        live.last_bytes_time = now;
                        live.last_activity_at = now;
                    }
                    {
                        let m = &parsed_meta;
                        live.login_screen = m.login_screen;
                        if m.login_screen {
                            // Login modal hides the TUI: drop stale model/chat/context data.
                            live.model = None;
                            live.effort = None;
                            live.chat_title = None;
                            live.context_tokens = None;
                            live.context_percent = None;
                        }
                        if m.model.is_some() {
                            live.model = m.model.clone();
                        }
                        if m.effort.is_some() {
                            live.effort = m.effort.clone();
                        }
                        if m.chat_title.is_some() {
                            live.chat_title = m.chat_title.clone();
                        }
                        if m.context_tokens.is_some() {
                            live.context_tokens = m.context_tokens;
                        }
                        if m.context_percent.is_some() {
                            live.context_percent = m.context_percent;
                        }
                    }
                }
                if bytes_changed {
                    dirty = true;
                }
            }

            // Chat history refresh for this live session.
            let refresh_after = if self.live[slot].as_ref().map(|l| l.working).unwrap_or(false) {
                420
            } else {
                1800
            };
            let last_ref = self.live[slot].as_ref().map(|l| l.last_chat_refresh).unwrap_or(0);
            if bytes_changed || now - last_ref > refresh_after {
                if let Some(profile) = self.profiles.get(slot).cloned() {
                    let floor = self.live[slot]
                        .as_ref()
                        .map(|l| l.session.started_at - 8000)
                        .unwrap_or(now - 60_000);
                    let pid = self.live[slot].as_ref().and_then(|l| l.session.pid);
                    let chat = match pid {
                        Some(pid) => history::chat_for_pid(&profile, pid, floor),
                        None => history::latest_chat_since(&profile, floor),
                    };
                    if let Some(live) = self.live[slot].as_mut() {
                        live.last_chat_refresh = now;
                        if let Some(c) = chat {
                            let old_steps = live.chat.as_ref().map(|o| o.steps.len()).unwrap_or(0);
                            let old_upd = live.chat.as_ref().map(|o| o.updated_at).unwrap_or(0);
                            let old_unclosed = live.chat.as_ref().map(|o| o.unclosed_steps).unwrap_or(0);
                            if old_steps != c.steps.len() || old_upd != c.updated_at || old_unclosed != c.unclosed_steps {
                                dirty = true;
                            }
                            live.chat = Some(c);
                        }
                    }
                }
            }

            // Working status.
            let mut now_working = false;
            if alive {
                if let Some(live) = self.live[slot].as_ref() {
                    let unclosed = live.chat.as_ref().map(|c| c.unclosed_steps > 0).unwrap_or(false);
                    let recent_ai = live
                        .chat
                        .as_ref()
                        .map(|c| now - c.updated_at < 2600)
                        .unwrap_or(false);
                    let recent_bytes = now - live.last_bytes_time < 1100;
                    now_working = unclosed || (recent_ai && recent_bytes);
                }
            }
            let mut working_changed = false;
            if let Some(live) = self.live[slot].as_mut() {
                if live.working != now_working {
                    if now_working {
                        live.working_since = now;
                        live.auto_reply_pending = false;
                    } else {
                        // Session finished a run: refresh history soon.
                        self.last_history_scan_ms = 0;
                        live.last_chat_refresh = 0;
                        live.auto_reply_pending = true;
                        live.auto_reply_since = now;
                    }
                    live.working = now_working;
                    working_changed = true;
                    dirty = true;
                }
                if !alive && !live.dead_notified {
                    live.dead_notified = true;
                    dirty = true;
                }
            }
            if working_changed {
                // Keep the router's working flag fresh: a message sent right after a turn
                // ends must still see the tab as idle and get the auto-reply.
                self.update_routes();
            }

            // A message arrived while this tab was idle: send the agent's last answer back
            // when its turn ends, so the sender gets a reply without an extra model turn.
            let auto_due = self
                .live[slot]
                .as_ref()
                .map(|l| {
                    l.auto_reply_pending
                        && !l.working
                        && l.chat.as_ref().map(|c| c.last_ai_done).unwrap_or(false)
                        && (l.last_chat_refresh >= l.auto_reply_since
                            || now - l.auto_reply_since > 2500)
                })
                .unwrap_or(false);
            if auto_due {
                let (reply, last_prompt) = match self.live[slot].as_ref() {
                    Some(l) => (
                        l.chat.as_ref().map(|c| c.last_ai.clone()).unwrap_or_default(),
                        l.chat
                            .as_ref()
                            .map(|c| c.last_prompt.clone())
                            .unwrap_or_default(),
                    ),
                    None => (String::new(), String::new()),
                };
                if self.control.finish_turn(slot, &reply, &last_prompt) {
                    if let Some(l) = self.live[slot].as_mut() {
                        l.auto_reply_pending = false;
                    }
                    dirty = true;
                } else {
                    // History may not be flushed yet: retry on later ticks for a short while.
                    let still_pending = self.control.has_auto_pending(slot);
                    let expired = self
                        .live[slot]
                        .as_ref()
                        .map(|l| now - l.auto_reply_since > 15_000)
                        .unwrap_or(true);
                    if !still_pending || expired {
                        if let Some(l) = self.live[slot].as_mut() {
                            l.auto_reply_pending = false;
                        }
                    }
                }
            }

            // A queued message can start right after the previous turn, so the tab may
            // never show an idle gap. Use the per-turn answers from the chat history:
            // every finished turn sends its answer back for the message id in its prompt.
            if self.control.has_auto_pending(slot) {
                let chat = self.live[slot].as_ref().and_then(|l| l.chat.clone());
                if let Some(chat) = chat {
                    let mut replied = false;
                    for (prompt, answer) in &chat.turn_answers {
                        if !prompt.contains("[BuffDeck msg #") || answer.trim().is_empty() {
                            continue;
                        }
                        if self.control.finish_turn(slot, answer, prompt) {
                            replied = true;
                        }
                    }
                    if replied {
                        dirty = true;
                    }
                }
            }
        }

        // Type queued agent messages into their target terminals.
        if self.deliver_injections(now) {
            dirty = true;
        }

        // Profiles can change while a login happens inside a terminal.
        if now - self.last_profiles_refresh_ms > 4000 {
            self.last_profiles_refresh_ms = now;
            let before = self.profiles.clone();
            self.refresh_profiles(cx);
            if before.iter().zip(self.profiles.iter()).any(|(a, b)| a.logged_in != b.logged_in || a.email != b.email) {
                dirty = true;
            }
        }

        // History + stats rescan.
        let any_working = self.any_working();
        let scan_every = if any_working { 2200 } else { 6000 };
        if now - self.last_history_scan_ms > scan_every {
            self.last_history_scan_ms = now;
            let desktop = crate::desktop::scan().keep_failed_from(&self.desktop);
            let new_chats = crate::desktop::merged_chats(&self.profiles, &desktop);
            let desktop_changed = desktop != self.desktop;
            let changed = new_chats.len() != self.chats.len()
                || new_chats
                    .iter()
                    .zip(self.chats.iter())
                    .any(|(a, b)| {
                        a.updated_at != b.updated_at
                            || a.title != b.title
                            || a.steps.len() != b.steps.len()
                            || a.unclosed_steps != b.unclosed_steps
                            || a.desktop != b.desktop
                    });
            if desktop_changed {
                self.desktop = desktop;
            }
            if changed {
                self.chats = new_chats;
                self.stats = stats::compute_stats(&self.chats, 14);
                dirty = true;
            } else if desktop_changed {
                dirty = true;
            }
        }

        // Peers.
        if now - self.last_peers_copy_ms > 900 {
            self.last_peers_copy_ms = now;
            let states = self.peers.states();
            let changed = states.len() != self.peer_states.len()
                || states.iter().zip(self.peer_states.iter()).any(|(a, b)| {
                    a.ok != b.ok || a.last_ok_ms != b.last_ok_ms || a.error != b.error
                });
            if changed {
                self.peer_states = states;
                dirty = true;
            }
        }

        // LAN discovery: add PCs that announce themselves on the network.
        if self.sync_discovered(now) {
            dirty = true;
        }

        // Publish our own snapshot periodically.
        if now - self.last_snapshot_ms > 1500 {
            self.rebuild_snapshot();
        }

        // Expire toast.
        if let Some((_, _, ts)) = &self.toast {
            if now - ts > 7000 {
                self.toast = None;
                dirty = true;
            }
        }

        // Clock minute granularity to keep idle redraws near zero.
        let minute = hour_of(now) * 60 + (local_minute(now));
        if minute != self.last_minute {
            self.last_minute = minute;
            dirty = true;
        }

        // Keep ticking (and redrawing) while queued messages or tab starts are pending.
        if self.control.has_work() {
            dirty = true;
        }

        // Redraw when the pending/dropped message lists change.
        let msg_rev = self.control.revision();
        if msg_rev != self.last_msg_rev {
            self.last_msg_rev = msg_rev;
            dirty = true;
        }

        // INSPECT agent message box: keep the wait timer moving and collect the result.
        if let Some(w) = &self.msg_wait {
            dirty = true;
            // After the normal ask time, say "no reply yet" but keep listening in the
            // background: a late reply replaces that box when it arrives.
            if now - w.started_ms > (control::DEFAULT_TIMEOUT_SECS as i64) * 1000 {
                let label = w.label.clone();
                self.msg_wait = None;
                self.msg_reply = Some(MsgReply {
                    outcome: MsgOutcome::NoReplyYet,
                    target_label: label.clone(),
                    text: "No reply yet. The message is still pending; a late reply will appear here. See FLEET → AGENT MESSAGES for its state.".into(),
                    from: String::new(),
                    auto: false,
                });
                self.toast(format!("No reply yet from {}", label), pal().amber);
                dirty = true;
            }
        }
        // Only the result of the current ask is kept; older late results are dropped.
        let msg_done = self.msg_done.lock().ok().and_then(|mut g| {
            let r = g.remove(&self.msg_job);
            g.clear();
            r
        });
        if let Some(reply) = msg_done {
            self.msg_wait = None;
            let already_said = reply.outcome == MsgOutcome::NoReplyYet
                && self.msg_reply.as_ref().map(|r| r.outcome) == Some(MsgOutcome::NoReplyYet);
            if !already_said {
                let (note, color) = match reply.outcome {
                    MsgOutcome::Reply => {
                        let from = if self.settings.machine_name.is_empty() {
                            reply.from.as_str()
                        } else {
                            reply
                                .from
                                .strip_prefix(&format!("{}/", self.settings.machine_name))
                                .unwrap_or(reply.from.as_str())
                        };
                        (format!("Reply from {}", from), pal().lime)
                    }
                    MsgOutcome::NoReplyYet => {
                        (format!("No reply yet from {}", reply.target_label), pal().amber)
                    }
                    MsgOutcome::Error => {
                        (format!("Not sent: {}", one_line(&reply.text, 70)), pal().rose)
                    }
                };
                self.toast(note, color);
            }
            self.msg_reply = Some(reply);
            dirty = true;
        }

        if dirty {
            cx.notify();
        }
    }

    // ------------------------------------------------------------------ root UI

    fn render_topbar(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal();
        let now = now_ms();
        let machine = if self.settings.machine_name.trim().is_empty() {
            config::hostname()
        } else {
            self.settings.machine_name.clone()
        };
        let live = self.live_count();
        let working = self.working_count();
        let peers_online = self.peer_states.iter().filter(|s| s.ok).count();
        let accent_ok = if working > 0 { p.lime } else if live > 0 { p.cyan } else { p.muted };
        let status_text = if working > 0 {
            format!("{} WORKING", working)
        } else if live > 0 {
            format!("{} LIVE · IDLE", live)
        } else {
            "NO LIVE SESSIONS".to_string()
        };

        let mut bar = div()
            .h(px(TOPBAR_H))
            .flex_none()
            .flex()
            .items_center()
            .gap_3()
            .px(px(16.))
            .bg(hx(p.bg_deep))
            .border_b_1()
            .border_color(hx(p.border))
            // brand mark
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .size(px(30.))
                            .rounded(px(9.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(linear_gradient(
                                135.,
                                linear_color_stop(hsa(p.cyan, 1.0), 0.),
                                linear_color_stop(hsa(p.violet, 1.0), 1.),
                            ))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(16.))
                                    .text_color(hx(p.bg_deep))
                                    .child("B"),
                            ),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(17.))
                            .text_color(hx(p.text))
                            .child("BUFFDECK"),
                    ),
            )
            // PC chip
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .bg(hxa(p.panel_hi, 0.8))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(icon(IconName::Monitor, p.cyan, 14.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(11.5))
                            .text_color(hx(p.text))
                            .child(machine),
                    ),
            )
            // live status chip
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .bg(hxa(accent_ok, 0.08))
                    .border_1()
                    .border_color(hxa(accent_ok, 0.35))
                    .child(dot(accent_ok, working > 0))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.5))
                            .text_color(hx(accent_ok))
                            .child(status_text),
                    ),
            );

        if peers_online > 0 {
            bar = bar.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .bg(hxa(p.violet, 0.08))
                    .border_1()
                    .border_color(hxa(p.violet, 0.3))
                    .child(icon(IconName::Network, p.violet, 13.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.5))
                            .text_color(hx(p.violet))
                            .child(format!("{} PEER{} ONLINE", peers_online, if peers_online == 1 { "" } else { "S" })),
                    ),
            );
        }

        bar = bar.child(div().flex_1());

        let toast_el: Option<Div> = match &self.toast {
            Some((msg, color, ts)) if now - ts < 7000 => Some(
                div()
                    .max_w(px(460.))
                    .h(px(30.))
                    .px(px(12.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .bg(hxa(*color, 0.1))
                    .border_1()
                    .border_color(hxa(*color, 0.4))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.5))
                            .text_color(hx(*color))
                            .truncate()
                            .child(msg.clone()),
                    ),
            ),
            _ => None,
        };
        if let Some(el) = toast_el {
            bar = bar.child(el);
        }

        bar = bar.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_end()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(15.))
                                .text_color(hx(p.text))
                                .child(fmt_clock(now)),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.muted))
                                .child(short_date(now)),
                        ),
                ),
        );
        bar
    }

    fn rail_item(&self, nav: Nav, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = pal();
        let active = self.nav == nav;
        let accent = p.cyan;
        // Small count badge on FLEET while messages wait or were dropped.
        let msg_badge = if nav == Nav::Fleet {
            let (pending, dropped) = self.control.message_rows();
            let n = pending.len() + dropped.len();
            if n > 0 {
                Some((n, if pending.is_empty() { p.rose } else { p.amber }))
            } else {
                None
            }
        } else {
            None
        };
        div()
            .id(format!("rail-{}", nav.idx()))
            .relative()
            .w(px(46.))
            .h(px(46.))
            .rounded(px(11.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_0p5()
            .cursor_pointer()
            .when(active, |el| {
                el.bg(hxa(accent, 0.13))
                    .border_1()
                    .border_color(hxa(accent, 0.4))
            })
            .when(!active, |el| el.hover(|s| s.bg(hxa(p.text, 0.06))))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.nav = nav;
                cx.notify();
            }))
            .child(icon(nav.icon(), if active { accent } else { p.muted }, 17.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(7.5))
                    .text_color(hx(if active { accent } else { p.muted }))
                    .child(nav.label()),
            )
            .when_some(msg_badge, |el, (n, col)| {
                el.child(
                    div()
                        .absolute()
                        .top(px(2.))
                        .right(px(2.))
                        .min_w(px(13.))
                        .h(px(13.))
                        .px(px(3.))
                        .rounded(px(999.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(hx(col))
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(7.5))
                        .text_color(hx(p.bg_deep))
                        .child(format!("{}", n.min(99))),
                )
            })
    }

    fn render_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal();
        div()
            .w(px(RAIL_W))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .py(px(12.))
            .gap_2()
            .bg(hx(p.bg_deep))
            .border_r_1()
            .border_color(hx(p.border))
            .children(Nav::ALL.iter().map(|n| self.rail_item(*n, cx)))
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .size(px(8.))
                            .rounded(px(999.))
                            .bg(if self.any_working() { hx(p.lime) } else if self.live_count() > 0 { hx(p.cyan) } else { hxa(p.faint, 1.0) }),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(8.))
                            .text_color(hx(p.muted))
                            .child(format!("v{}", config::VERSION)),
                    ),
            )
    }
}

/// Download, checksum-verify and install the official Freebuff CLI into the standard config dir.
fn do_install_cli(dir: &std::path::Path) -> String {
    let cfg = dir.to_string_lossy().to_string();
    let script = format!(
        r#"set -e
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
curl -fsSL --max-time 240 -o "$TMP/cli.tgz" "https://codebuff.com/api/releases/download/0.2.39/freebuff-linux-x64.tar.gz"
SUM=$(sha256sum "$TMP/cli.tgz" | cut -d' ' -f1)
if [ "$SUM" != "838488035fc9af0fc3f032088db4334b5a1493e3476339e6c0a445d4880fa16d" ]; then echo "checksum mismatch: $SUM"; exit 2; fi
tar -xzf "$TMP/cli.tgz" -C "$TMP" || tar -xJf "$TMP/cli.tgz" -C "$TMP"
mkdir -p "{cfg}"
cp "$TMP/freebuff" "$TMP/tree-sitter.wasm" "{cfg}/"
chmod +x "{cfg}/freebuff"
echo installed
"#
    );
    match std::process::Command::new("bash").arg("-c").arg(&script).output() {
        Ok(out) if out.status.success() => {
            if dir.join("freebuff").is_file() {
                "ok: Freebuff CLI v0.2.39 installed and checked.".into()
            } else {
                "err: install finished but the freebuff binary is missing.".into()
            }
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr);
            let stdout = String::from_utf8_lossy(&out.stdout);
            format!(
                "err: install failed: {}",
                one_line(if err.trim().is_empty() { &stdout } else { &err }, 220)
            )
        }
        Err(e) => format!("err: could not run installer: {}", e),
    }
}

fn local_minute(ts_ms: i64) -> u32 {
    use chrono::Timelike;
    local_dt(ts_ms).map(|d| d.minute()).unwrap_or(0)
}

/// Pull the live model/context/chat facts out of the CLI's bottom status lines.
pub fn parse_screen_meta(text: &str) -> ScreenMeta {
    let mut meta = ScreenMeta::default();
    // Login screen: the TUI underneath is hidden, so do not report stale model/chat data.
    if text.contains("Press ENTER to login") {
        meta.login_screen = true;
        return meta;
    }
    let lines: Vec<&str> = text.lines().collect();
    let n = lines.len();
    let start = n.saturating_sub(16);
    // Model + effort: the CLI prints "<model> • <effort>" in its status bar. On narrow
    // terminals that line wraps, so scan the bottom lines for the "• <effort>" pattern.
    const BULLET: &str = " • ";
    for line in lines.iter().skip(start) {
        let mut search: &str = line;
        while let Some(pos) = search.find(BULLET) {
            let before = &search[..pos];
            let after = search[pos + BULLET.len()..].trim_start();
            let word: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            if matches!(
                word.as_str(),
                "High" | "Medium" | "Low" | "Minimal" | "Max" | "None" | "Off" | "Auto"
            ) {
                let model = before
                    .rsplit(" · ")
                    .next()
                    .unwrap_or(before)
                    .rsplit(" • ")
                    .next()
                    .unwrap_or(before)
                    .trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
                    .trim();
                if !model.is_empty() && model.len() <= 48 {
                    meta.model = Some(model.to_string());
                    meta.effort = Some(word);
                    break;
                }
            }
            search = &search[pos + BULLET.len()..];
        }
        if meta.model.is_some() {
            break;
        }
    }
    // Chat title from the "Chat: <title>" segment.
    for line in lines.iter().rev().take(8) {
        if let Some(pos) = line.find("Chat: ") {
            let rest = &line[pos + 6..];
            let title = rest.split(" · ").next().unwrap_or(rest).trim();
            if !title.is_empty() && title != "New chat" {
                meta.chat_title = Some(title.to_string());
            }
            break;
        }
    }
    // Context pill like "8.2K (1%)".
    for line in lines.iter().skip(n.saturating_sub(18)).rev() {
        if let Some((tokens, pct)) = parse_ctx_pill(line) {
            meta.context_tokens = Some(tokens);
            meta.context_percent = Some(pct);
            break;
        }
    }
    meta
}

/// Finds `8.2K (1%)`-style context pills.
fn parse_ctx_pill(line: &str) -> Option<(u64, f32)> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if bytes[i] == b'(' {
            let mut j = i + 1;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b'.') {
                j += 1;
            }
            if j > i + 1 && j + 1 < bytes.len() && bytes[j] == b'%' && bytes[j + 1] == b')' {
                let pct: f32 = line[i + 1..j].parse().ok()?;
                // token value sits before " (" (possibly after spaces)
                let before = line[..i].trim_end();
                let start = before
                    .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
                    .map(|k| k + 1)
                    .unwrap_or(0);
                let tok_str = &before[start..];
                if let Some(tok) = parse_tok_str(tok_str) {
                    return Some((tok, pct));
                }
            }
        }
        i += 1;
    }
    None
}

fn parse_tok_str(s: &str) -> Option<u64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let last = s.chars().last()?;
    let (num, mult) = match last {
        'K' | 'k' => (&s[..s.len() - 1], 1_000.0),
        'M' | 'm' => (&s[..s.len() - 1], 1_000_000.0),
        'G' | 'g' => (&s[..s.len() - 1], 1_000_000_000.0),
        _ => (s, 1.0),
    };
    let v: f64 = num.parse().ok()?;
    Some((v * mult).round() as u64)
}

impl Focusable for AppView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_root.clone()
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal();
        let vp = window.viewport_size();
        let vw = f32::from(vp.width);

        let content = match self.nav {
            Nav::Deck => self.render_deck(window, cx).into_any_element(),
            Nav::Fleet => self.render_fleet(window, cx).into_any_element(),
            Nav::Stats => self.render_stats(window, cx).into_any_element(),
            Nav::History => self.render_history(window, cx).into_any_element(),
            Nav::Settings => self.render_settings(window, cx).into_any_element(),
        };

        div()
            .id("buffdeck-root")
            .track_focus(&self.focus_root)
            .size_full()
            .flex()
            .flex_col()
            .bg(hx(p.bg))
            .text_color(hx(p.text))
            .font_family(FONT_UI)
            .text_size(px(13.))
            .overflow_hidden()
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _window, cx| {
                if this.dragging_divider {
                    let x = f32::from(ev.position.x);
                    let w = (vw - x).clamp(300.0, 620.0);
                    if (w - this.settings.layout.right_width).abs() > 0.5 {
                        this.settings.layout.right_width = w;
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _window, cx| {
                    if this.dragging_divider {
                        this.dragging_divider = false;
                        this.save_settings();
                        cx.notify();
                    }
                }),
            )
            .child(self.render_topbar(window, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.render_rail(cx))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .child(content),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        inject_ready, message_targets_from_routes, msg_reply_from_response, pick_message_target,
        InjectWait, MsgOutcome, MsgTarget, RouteAccount, RoutePeer, Routes, READY_SILENCE_AFTER_MS,
        READY_SILENCE_MS, READY_WAIT_MAX_MS, TAB_SETTLE_MS,
    };

    fn target(target: &str, slot: usize, remote: bool, live: bool) -> MsgTarget {
        MsgTarget {
            target: target.into(),
            label: target.into(),
            slot,
            remote,
            live,
            working: false,
        }
    }

    fn acc(slot: usize, name: &str, logged_in: bool, live: bool, working: bool) -> RouteAccount {
        RouteAccount {
            slot,
            name: name.into(),
            logged_in,
            live,
            cwd: String::new(),
            working,
        }
    }

    fn peer(addr: &str, name: &str, accounts: Vec<RouteAccount>) -> RoutePeer {
        RoutePeer {
            addr: addr.into(),
            name: name.into(),
            hostname: format!("host-{}", addr),
            ok: true,
            accounts,
        }
    }

    fn value(json: &str) -> serde_json::Value {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn inject_ready_rules() {
        // A fresh tab must settle, even when the model line is already drawn.
        assert_eq!(inject_ready(1500, false, true, 100), InjectWait::NotYet);
        assert_eq!(inject_ready(TAB_SETTLE_MS - 1, false, true, 100), InjectWait::NotYet);
        // A login screen always stops the prompt.
        assert_eq!(inject_ready(TAB_SETTLE_MS + 50, true, true, 100), InjectWait::GiveUp);
        // After settling, real UI means ready; no UI means wait.
        assert_eq!(inject_ready(TAB_SETTLE_MS, false, true, 100), InjectWait::Ready);
        assert_eq!(inject_ready(TAB_SETTLE_MS, false, false, 100), InjectWait::NotYet);
        // Without real UI, a long quiet tab still counts ready.
        assert_eq!(
            inject_ready(READY_SILENCE_AFTER_MS + 1, false, false, READY_SILENCE_MS + 1),
            InjectWait::Ready
        );
        assert_eq!(
            inject_ready(READY_SILENCE_AFTER_MS + 1, false, false, READY_SILENCE_MS),
            InjectWait::NotYet
        );
        // A tab that never shows a prompt is dropped after the limit.
        assert_eq!(
            inject_ready(READY_WAIT_MAX_MS + 1, false, false, 10),
            InjectWait::GiveUp
        );
        assert_eq!(
            inject_ready(READY_WAIT_MAX_MS + 1, false, true, 10),
            InjectWait::Ready
        );
    }

    #[test]
    fn reply_mapping() {
        let reply = msg_reply_from_response(
            &value(r#"{"ok": true, "id": "m1", "target": "a2", "reply": "done", "from": "pc/Beta/a2", "auto": true}"#),
            "a2 Beta",
        );
        assert_eq!(reply.outcome, MsgOutcome::Reply);
        assert_eq!(reply.text, "done");
        assert_eq!(reply.from, "pc/Beta/a2");
        assert!(reply.auto);
        assert_eq!(reply.target_label, "a2 Beta");

        let pending = msg_reply_from_response(&value(r#"{"ok": true, "pending": true}"#), "a2 Beta");
        assert_eq!(pending.outcome, MsgOutcome::NoReplyYet);
        assert!(pending.text.contains("still pending"));

        let err = msg_reply_from_response(
            &value(r#"{"ok": false, "error": "a2 (Beta) is not logged in on this PC"}"#),
            "a2 Beta",
        );
        assert_eq!(err.outcome, MsgOutcome::Error);
        assert_eq!(err.text, "a2 (Beta) is not logged in on this PC");
    }

    #[test]
    fn target_pick_defaults() {
        let targets = vec![
            target("a1", 0, false, true),
            target("a2", 1, false, false),
            target("PC-B/a1", 0, true, true),
        ];
        // A chosen target wins while it still exists.
        assert_eq!(
            pick_message_target(&targets, Some("PC-B/a1"), Some(0))
                .unwrap()
                .target,
            "PC-B/a1"
        );
        // A stale choice falls back to another local account (a2, even though its tab
        // is not running yet: sending starts it) rather than the active tab.
        assert_eq!(
            pick_message_target(&targets, Some("gone"), Some(0))
                .unwrap()
                .target,
            "a2"
        );
        // With a live local account other than the active tab, that one wins.
        assert_eq!(
            pick_message_target(&targets, None, Some(1)).unwrap().target,
            "a1"
        );
        // No other local account: a live remote target wins over the active tab.
        let only_a1 = vec![
            target("a1", 0, false, false),
            target("PC-B/a1", 0, true, true),
        ];
        assert_eq!(
            pick_message_target(&only_a1, None, Some(0)).unwrap().target,
            "PC-B/a1"
        );
        // With nothing else, the active tab is still offered.
        let just_a1 = vec![target("a1", 0, false, false)];
        assert_eq!(
            pick_message_target(&just_a1, None, Some(0)).unwrap().target,
            "a1"
        );
        let remote_only = vec![target("PC-B/a1", 0, true, true)];
        assert_eq!(
            pick_message_target(&remote_only, None, Some(0))
                .unwrap()
                .target,
            "PC-B/a1"
        );
        assert!(pick_message_target(&[], None, Some(0)).is_none());
    }

    #[test]
    fn targets_from_routes_skip_bad_peers() {
        let routes = Routes {
            pc_name: "pc-a".into(),
            hostname: "host-a".into(),
            local_ip: "10.0.0.5".into(),
            accounts: vec![
                acc(0, "Alpha", true, true, true),
                acc(1, "Beta", false, false, false),
            ],
            peers: vec![
                peer("10.0.0.6:8791", "PC-B", vec![acc(0, "Delta", true, false, false)]),
                peer("10.0.0.7:8791", "work/desk", vec![acc(0, "Eps", true, true, false)]),
                peer("10.0.0.8:8791", "pc-a", vec![acc(0, "Zeta", true, true, false)]),
                peer("10.0.0.9:8791", "PC-C", vec![acc(0, "Eta", true, true, false)]),
                peer("10.0.0.10:8791", "PC-C", vec![acc(0, "Theta", true, true, false)]),
            ],
            ..Default::default()
        };
        let targets = message_targets_from_routes(&routes);
        let names: Vec<&str> = targets.iter().map(|t| t.target.as_str()).collect();
        assert_eq!(names, vec!["a1", "PC-B/a1"]);
        assert!(targets[0].live && targets[0].working && !targets[0].remote);
        assert!(targets[1].remote && !targets[1].live);
    }
}
