//! A2A page header, KPI row, TASK LOOP and AGENTS strips, and the
//! mailbox-not-found page shown when no a2a hub is installed.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::a2a::{Snapshot, preview};
use crate::app::AppView;
use crate::theme::{hx, hxa, pal};
use crate::util::fmt_ago;
use crate::views_common::{PAGE_PAD_X, PAGE_PAD_Y, card, page_header};
use crate::widgets::*;

/// The page head parts built once per A2A render. `header_right` stays `Some`
/// on compact layouts so the page can draw the action row under the header.
pub(super) struct A2aPageHead {
    pub(super) header: Div,
    pub(super) header_right: Option<AnyElement>,
    pub(super) kpis: AnyElement,
    pub(super) bridge_strip: AnyElement,
    pub(super) agents_strip: AnyElement,
}

pub(super) fn a2a_not_installed_page(cx: &mut Context<AppView>) -> AnyElement {
    let p = pal();
    let refresh = button_base("a2a-retry", "CHECK AGAIN", p.violet, true).on_click(cx.listener(
        |this, _, _, cx| {
            this.a2a_refresh_ui(cx);
        },
    ));
    let body = div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(empty_state(
            "A2A HUB NOT FOUND",
            "Agent-to-agent mail lives in a git clone of github.com/bindles/agent2agent. Clone it, run ./a2a join <name>, and keep the a2a command on PATH. Or set A2A_HUB to the clone.",
            p.violet,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .p(px(12.))
                .rounded(px(10.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(section_label("TRY THIS", p.muted))
                .child(hint_line(
                    "git clone https://github.com/bindles/agent2agent ~/Projects/agent2agent",
                ))
                .child(hint_line(
                    "~/Projects/agent2agent/a2a join <your-agent-name>",
                ))
                .child(hint_line(
                    "Then click CHECK AGAIN. BuffDeck reads the mailbox files directly and syncs with git only when you send or SYNC.",
                )),
        )
        .child(div().flex().justify_end().child(refresh));
    let page = div()
        .flex_1()
        .min_h_0()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.))
        .px(px(PAGE_PAD_X))
        .pt(px(PAGE_PAD_Y))
        .pb(px(PAGE_PAD_Y))
        .child(page_header(
            "AGENTS",
            "a2a shared mailbox · offline file view · git-backed sync",
            p.violet,
            None,
        ))
        .child(card(
            "CONNECT AN A2A MAILBOX",
            "fast, read-only until a send or sync",
            p.violet,
            body.into_any_element(),
        ));
    page.into_any_element()
}

pub(super) fn a2a_page_head(
    view: &AppView,
    snap: &Snapshot,
    compact: bool,
    cx: &mut Context<AppView>,
) -> A2aPageHead {
    let p = pal();
    let unread = snap.unread;
    let open_n = snap.open_count;
    let threads_n = snap.threads.len();
    let notes_n = snap.notes.len();
    let agent = snap.agent.clone();
    // Open asks/tasks addressed directly to this agent can become tasks.
    let open_direct = crate::a2a::open_direct_messages(snap);
    let open_direct_n = open_direct.len();
    let in_tasks_n = open_direct
        .iter()
        .filter(|m| crate::a2a::message_handled(&m.id))
        .count();
    let import_btn = button_base(
        "a2a-import-tasks",
        "IMPORT TO TASKS",
        p.lime,
        open_direct_n > in_tasks_n,
    )
    .on_click(cx.listener(|this, _, _, cx| this.a2a_import_tasks_ui(cx)));
    let auto_import_on = view.settings.a2a_auto_import;
    let auto_import_btn = button_base(
        "a2a-auto-import",
        if auto_import_on {
            "AUTO-IMPORT ON"
        } else {
            "AUTO-IMPORT OFF"
        },
        if auto_import_on { p.lime } else { p.muted },
        auto_import_on,
    )
    .on_click(cx.listener(|this, _, _, cx| {
        this.settings.a2a_auto_import = !this.settings.a2a_auto_import;
        this.save_settings();
        let on = this.settings.a2a_auto_import;
        this.toast(
            if on {
                "A2A auto-import ON: away/night mode imports open work and replies automatically"
            } else {
                "A2A auto-import OFF"
            },
            if on { pal().lime } else { pal().muted },
        );
        cx.notify();
    }));
    let mut header_row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(pill(
            format!("AGENT {}", agent.to_uppercase()),
            p.violet,
            0.1,
            p.violet,
        ))
        .child(pill(
            format!("{} UNREAD", unread),
            if unread > 0 { p.amber } else { p.muted },
            0.1,
            if unread > 0 { p.amber } else { p.muted },
        ))
        .child(pill(
            format!("{} OPEN", open_n),
            if open_n > 0 { p.lime } else { p.muted },
            0.1,
            if open_n > 0 { p.lime } else { p.muted },
        ));
    if unread > 0 {
        header_row = header_row.child(
            button_base("a2a-mark-read", "MARK ALL READ", p.amber, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.a2a_mark_read_ui(cx);
                },
            )),
        );
    }
    let mut header_right: Option<AnyElement> = Some(
        header_row
            .child(
                button_base(
                    "a2a-sync",
                    if view.a2a_busy { "WORKING…" } else { "SYNC" },
                    p.violet,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.a2a_sync_ui(cx);
                })),
            )
            .into_any_element(),
    );
    let header = page_header(
        "AGENTS",
        &format!(
            "a2a shared mailbox · {} · {}",
            preview(&snap.agent, 24),
            preview(&snap.hub_label, 52)
        ),
        p.violet,
        if compact { None } else { header_right.take() },
    );

    let kpis = div()
        .flex()
        .flex_wrap()
        .gap_3()
        .w_full()
        .flex_none()
        .child(
            kpi(
                "UNREAD",
                unread.to_string(),
                format!("for {}", snap.agent),
                if unread > 0 { p.amber } else { p.muted },
            )
            .when(compact, |el| el.min_w(px(120.))),
        )
        .child(
            kpi(
                "OPEN FOR ME",
                open_n.to_string(),
                "asks and tasks without a reply or done receipt",
                if open_n > 0 { p.lime } else { p.muted },
            )
            .when(compact, |el| el.min_w(px(120.))),
        )
        .child(
            kpi(
                "THREADS",
                threads_n.to_string(),
                format!("{} messages in the mailbox", snap.messages.len()),
                p.violet,
            )
            .when(compact, |el| el.min_w(px(120.))),
        )
        .child(
            kpi(
                "NOTES",
                notes_n.to_string(),
                if snap.hub_mode {
                    "hub mode"
                } else {
                    "file mode"
                },
                p.cyan,
            )
            .when(compact, |el| el.min_w(px(120.))),
        );

    let bridge_strip = div()
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .flex_none()
        .flex_wrap()
        .px(px(12.))
        .py(px(8.))
        .rounded(px(11.))
        .bg(hxa(p.lime, 0.05))
        .border_1()
        .border_color(hxa(p.lime, 0.24))
        .child(icon(IconName::Sparkles, p.lime, 13.))
        .child(section_label("TASK LOOP", p.lime))
        .child(pill(
            format!("{} OPEN WORK", open_direct_n),
            if open_direct_n > 0 { p.lime } else { p.muted },
            0.1,
            if open_direct_n > 0 { p.lime } else { p.muted },
        ))
        .when(in_tasks_n > 0, |el| {
            el.child(pill(
                format!("{} HANDLED", in_tasks_n),
                p.cyan,
                0.1,
                p.cyan,
            ))
        })
        .child(div().flex_1().min_w(px(150.)).child(hint_line(
            "Open asks import as tasks; big asks can become builds (`buffdeck-msg build from-a2a`).",
        )))
        .child(auto_import_btn)
        .child(import_btn);

    let mut agents_strip = div()
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .flex_none()
        .flex_wrap()
        .px(px(12.))
        .py(px(8.))
        .rounded(px(11.))
        .bg(hxa(p.panel, 0.75))
        .border_1()
        .border_color(hx(p.border))
        .child(section_label("AGENTS", p.muted));
    if snap.agents.is_empty() {
        agents_strip = agents_strip.child(hint_line("No agent activity yet."));
    }
    for a in snap.agents.iter().take(12) {
        let color = if a.active { p.lime } else { p.muted };
        agents_strip = agents_strip.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(dot(color, a.active))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .text_color(hx(if a.active { p.text } else { p.text_soft }))
                        .child(a.name.clone()),
                )
                .when(a.name == snap.agent, |el| {
                    el.child(pill("YOU", p.violet, 0.1, p.violet))
                })
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.faint))
                        .child(format!("{} sent", a.sent)),
                ),
        );
    }
    agents_strip = agents_strip.child(div().flex_1()).child(
        div()
            .font_family(FONT_MONO)
            .text_size(px(9.))
            .text_color(hx(p.faint))
            .child(format!("updated {}", fmt_ago(snap.loaded_ms))),
    );

    A2aPageHead {
        header,
        header_right,
        kpis: kpis.into_any_element(),
        bridge_strip: bridge_strip.into_any_element(),
        agents_strip: agents_strip.into_any_element(),
    }
}
