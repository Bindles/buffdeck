use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::actions::{self, Screen as ActionScreen};
use crate::brain::{self, BrainPrompt, BrainQueued};
use crate::config::{
    self, EXTRA_CHAT_TABS, MAX_CHAT_TABS, MAX_PROFILES, PROFILE_INPUT_IDS, Profile, Settings,
    account_tabs, extra_chat_number, is_primary_tab, tab_account,
};
use crate::control::{self, Control, RouteAccount, RoutePeer, Routes};
use crate::fleet::{
    self, AgentBeat, FleetServer, LiveSnapshot, MachineSnapshot, PeerPoller, PeerState, ShareInfo,
};
use crate::history::{AgentNode, ChatSummary};
use crate::instance;
use crate::log::{self, bd_log};
use crate::notify::{self, EventKind, EventLog, EventTarget, NotifyPrefs};
use crate::pty_session::{PtySession, ScreenSnapshot, encode_key};
use crate::restore::{self, RestoreTab};
use crate::scan::{LiveQuery, ScanEngine, ScanOutput, ScanRequest};
use crate::stats::{self, StatsSummary};
use crate::theme::{self, hsa, hx, hxa, pal};
use crate::ui_state::{self, UiState, WindowRect};
use crate::util::*;
use crate::widgets::*;

mod accounts;
mod actions_run;
mod boot;
mod consts;
mod dialogs;
mod events;
mod inputs;
mod install;
mod keys;
mod live;
mod msg_types;
mod nav;
mod pairing;
mod parse;
mod prefs;
mod queues;
mod render;
mod sending;
mod sessions;
mod tabs;
pub(crate) mod tick;
mod view;
pub mod wake;

#[cfg(test)]
mod installer_tests;
#[cfg(test)]
mod tests;

use install::do_install_cli;
use msg_types::msg_reply_from_response;
use nav::PrevFocus;
use parse::local_minute;
use prefs::{event_kind_label, log_settings_error, notify_prefs_from_settings, shortcut_key};
use view::{QueueEditorSnapshot, QueueRowState};

pub use consts::{INPUT_IDS, OUTER_PAD, RAIL_W, TABBAR_H, TOPBAR_H, is_draft_input};
pub use live::{AutoPairState, LiveState};
pub use msg_types::{
    A2aDone, MsgOutcome, MsgReply, MsgTarget, MsgWait, ScreenMeta, message_targets_from_routes,
    pair_code_valid, pick_message_target,
};
pub use nav::{InputState, Nav};
pub use parse::parse_screen_meta;
pub(crate) use parse::{
    RestoreCandidate, incognito_queue_error, restore_entries, sanitized_queues,
};
pub use view::AppView;
