//! CHAT top bar: tab chips for switching the focused chat, session details
//! and quick buttons (OPEN DECK, PROMPTS).

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppView, Nav};
use crate::config::{MAX_CHAT_TABS, tab_account};
use crate::stats::shorten_path;
use crate::theme::{accent_for_slot, hsa, hx, hxa, pal};
use crate::util::*;
use crate::views_overview::VisualMode;
use crate::widgets::*;

/// Values the top bar shows for the focused chat on this render.
pub(super) struct ChatTopBar<'a> {
    pub(super) tab: usize,
    pub(super) accent: u32,
    pub(super) working: bool,
    pub(super) plan_on: bool,
    pub(super) name: &'a str,
    pub(super) status_color: u32,
    pub(super) status_text: &'a str,
    pub(super) model_txt: &'a str,
    pub(super) chat_title: &'a str,
    pub(super) tool: Option<&'a str>,
    pub(super) tokens: Option<u64>,
    pub(super) pct: Option<f32>,
    pub(super) cwd: &'a str,
}

impl AppView {
    /// Tab chips for switching the focused chat without leaving CHAT mode.
    fn chat_tab_chips(&self, tab: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = pal();
        // Tab chips for switching the focused chat without leaving CHAT mode.
        let mut chips: Vec<AnyElement> = Vec::new();
        for t in 0..MAX_CHAT_TABS {
            if self.live.get(t).and_then(|l| l.as_ref()).is_none() {
                continue;
            }
            let t_accent = accent_for_slot(tab_account(t));
            let t_live = self.live[t].as_ref();
            let t_working = t_live.is_some_and(|l| l.working && l.session.alive());
            let t_alive = t_live.is_some_and(|l| l.session.alive());
            let t_sel = t == tab;
            let t_name = self.tab_name(t);
            let t_title = self.tab_title(t);
            let t_q = self
                .prompt_queues
                .get(t)
                .map(|q| q.items.len())
                .unwrap_or(0);
            let mut chip = div()
                .id(format!("chat-tab-{}", t))
                .h(px(28.))
                .px(px(9.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap_1()
                .flex_none()
                .cursor_pointer()
                .border_1()
                .when(t_sel, |el| {
                    el.bg(linear_gradient(
                        120.,
                        linear_color_stop(hsa(t_accent, 0.22), 0.),
                        linear_color_stop(hsa(p.violet, 0.12), 1.),
                    ))
                    .border_color(hxa(t_accent, 0.65))
                })
                .when(!t_sel, |el| {
                    el.bg(hx(p.panel))
                        .border_color(hx(p.border))
                        .hover(|s| s.bg(hx(p.panel_hi)).border_color(hxa(t_accent, 0.4)))
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.active_tab = Some(t);
                    this.account_last_tab[tab_account(t)] = t;
                    this.visual_ui.selected_tab = Some(t);
                    this.visual_ui.mode = VisualMode::Chat;
                    this.visual_ui.chat_seen_len = usize::MAX;
                    this.sync_plan_gate(t);
                    this.focus_input("chat", window, cx);
                    cx.notify();
                }))
                .child(dot(
                    if !t_alive {
                        p.rose
                    } else if t_working {
                        p.lime
                    } else {
                        t_accent
                    },
                    t_working,
                ))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(if t_sel {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_size(px(10.))
                        .text_color(hx(if t_sel { p.text } else { p.text_soft }))
                        .child(format!("{} · {}", t_name, one_line(&t_title, 18))),
                );
            if t_q > 0 {
                chip = chip.child(pill(format!("Q{}", t_q), p.amber, 0.14, p.amber));
            }
            chips.push(chip.into_any_element());
        }
        chips
    }

    /// Chat top bar: switching chips + session details + quick buttons.
    pub(super) fn render_chat_top_bar(&self, bar: &ChatTopBar<'_>, cx: &mut Context<Self>) -> Div {
        let p = pal();
        let accent = bar.accent;
        let working = bar.working;
        let plan_on = bar.plan_on;
        let tab = bar.tab;
        let status_color = bar.status_color;
        let name = bar.name;
        let status_text = bar.status_text;
        let model_txt = bar.model_txt;
        let chat_title = bar.chat_title;
        let tool = bar.tool;
        let tokens = bar.tokens;
        let pct = bar.pct;
        let cwd = bar.cwd;
        let chips = self.chat_tab_chips(tab, cx);
        div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(12.))
            .rounded(px(14.))
            .bg(linear_gradient(
                135.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(accent, if working { 0.14 } else { 0.06 }), 1.),
            ))
            .border_1()
            .border_color(hxa(accent, if working { 0.55 } else { 0.3 }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .children(chips),
                    )
                    .child(
                        button_base("chat-open-deck", "OPEN DECK", accent, false).on_click(
                            cx.listener(move |this, _, window, cx| {
                                this.activate_tab(tab, window, cx);
                            }),
                        ),
                    )
                    .child(
                        button_base("chat-open-prompts", "PROMPTS", p.amber, false).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.prompts_ui.selected = Some(crate::prompts::tab_key(tab));
                                this.nav = Nav::Prompts;
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .flex_wrap()
                    .child(dot(status_color, working))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(12.))
                            .text_color(hx(status_color))
                            .child(format!("{} · {}", name, status_text)),
                    )
                    .child(pill(one_line(model_txt, 32), p.cyan, 0.08, p.cyan))
                    .when(plan_on, |el| {
                        el.child(pill("PLAN · READ-ONLY", p.amber, 0.16, p.amber))
                    })
                    .when_some(
                        (!chat_title.trim().is_empty() && chat_title != "New chat")
                            .then(|| chat_title.to_string()),
                        |el, t| {
                            el.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.text_soft))
                                    .truncate()
                                    .child(one_line(&t, 46)),
                            )
                        },
                    )
                    .child(div().flex_1())
                    .when_some(tool, |el, t| {
                        el.child(pill(
                            format!("TOOL {}", one_line(t, 24)),
                            p.violet,
                            0.1,
                            p.violet,
                        ))
                    })
                    .when_some(tokens, |el, t| {
                        let label = match pct {
                            Some(pc) => format!("CTX {} · {:.0}%", fmt_k(t), pc),
                            None => format!("CTX {}", fmt_k(t)),
                        };
                        el.child(pill(label, p.lime, 0.08, p.lime))
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(icon(IconName::FolderOpen, p.muted, 11.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .truncate()
                            .child(shorten_path(cwd)),
                    )
                    .when_some(pct, |el, pc| {
                        el.child(div().w(px(120.)).flex_none().child(progress(
                            pc / 100.0,
                            if pc < 50.0 {
                                p.lime
                            } else if pc < 78.0 {
                                p.amber
                            } else {
                                p.rose
                            },
                            5.,
                        )))
                    }),
            )
    }
}
