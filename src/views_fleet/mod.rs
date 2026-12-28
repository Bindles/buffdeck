//! FLEET: provider machines and accounts, sharing, pairing, peer trust,
//! remote actions, agent messages and the FLEET poll tick.

mod accounts;
mod flock;
mod messages;
mod pcs;
mod prompt;
mod render;
mod strips;
mod tick;
mod workers;

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppView, Nav};
use crate::config;
use crate::fleet::MachineSnapshot;
use crate::peers;
use crate::stats;
use crate::theme::{accent_for_slot, hsa, hx, hxa, pal};
use crate::util::*;
use crate::views_common::{PAGE_PAD_X, PAGE_PAD_Y, SECTION_GAP, page_header};
use crate::widgets::*;

fn age_short(ms: i64) -> String {
    let secs = (ms / 1000).max(0);
    if secs < 60 {
        "<1m".into()
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else {
        format!("{}h", secs / 3600)
    }
}

fn more_messages(n: usize, word: &str, cx: &mut Context<AppView>) -> Stateful<Div> {
    let p = pal();
    div()
        .id(format!("msg-more-{}", word.replace(' ', "-")))
        .w_full()
        .px(px(4.))
        .py(px(2.))
        .rounded(px(5.))
        .cursor_pointer()
        .font_family(FONT_MONO)
        .text_size(px(10.))
        .text_color(hx(p.cyan))
        .hover(|s| s.bg(hxa(p.cyan, 0.1)))
        .child(format!("+{} more {} · open MESSAGES →", n, word))
        .on_click(cx.listener(|this, _, _, cx| {
            this.nav = Nav::Messages;
            cx.notify();
        }))
}

/// Small action button used inside an agent message row (CANCEL, RETRY).
fn row_action(id: String, label: &'static str, color: u32) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(20.))
        .px(px(7.))
        .rounded(px(5.))
        .cursor_pointer()
        .font_family(FONT_MONO)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(10.))
        .whitespace_nowrap()
        .border_1()
        .bg(hxa(color, 0.09))
        .text_color(hx(color))
        .border_color(hxa(color, 0.38))
        .hover(|s| s.bg(hxa(color, 0.2)))
        .child(label)
}

/// Fleet peer trust, remote action, and approval state (item 27).
#[derive(Default)]
pub struct FleetUi {
    /// Request ids already announced with a toast.
    pub seen_requests: Vec<String>,
    /// Result of the last remote action sent from FLEET, for the app tick to toast.
    pub remote_msg: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    /// True while a remote action request is on the wire.
    pub remote_busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Result of the last wake sent from FLEET, shown in the PCs card.
    pub wake_result: Option<String>,
    /// Last time the WORKERS tab reconcile ran (ms).
    pub worker_tabs_ms: i64,
    /// Cached Freebuff accounts → projects by PC view for the FLEET card.
    pub account_projects: Option<crate::account_projects::AccountProjectsView>,
    /// Last time the account projects view was built (ms).
    pub account_projects_ms: i64,
}
