//! AGENT MESSAGE target chips, team chips, compare toggle and timeout row.

use super::super::*;
use super::PanelMsgCtx;

impl AppView {
    pub(super) fn panel_msg_chips(
        &mut self,
        mut col: Div,
        ctx: &PanelMsgCtx<'_>,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pal();
        let targets = ctx.targets;
        let teams_now = ctx.teams_now;
        let team_sel = ctx.team_sel.clone();
        let selected = ctx.selected.clone();
        let has_any = ctx.has_any;
        if !has_any {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("No logged-in account or online PC can receive a message yet. Log in to another account, or turn on SHARE ON LAN on this PC and on the other PC."),
            );
        } else {
            let compare_on = self.panel_ui.compare_mode;
            let mut chips = div().flex().flex_wrap().gap_1().flex_1().min_w_0();
            for t in targets {
                let accent = if t.remote {
                    p.violet
                } else {
                    accent_for_slot(t.slot)
                };
                let in_compare = self.panel_ui.compare_targets.iter().any(|x| x == &t.target);
                let is_sel = if compare_on {
                    in_compare
                } else {
                    team_sel.is_none() && selected.as_deref() == Some(t.target.as_str())
                };
                let dot_col = if t.working {
                    p.lime
                } else if t.live {
                    accent
                } else {
                    p.faint
                };
                let target = t.target.clone();
                let label = t.label.clone();
                chips = chips.child(
                    div()
                        .id(format!("msg-target-{}", t.target))
                        .h(px(24.))
                        .px(px(8.))
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .border_1()
                        .when(is_sel, |el| {
                            el.bg(hxa(accent, 0.14)).border_color(hxa(accent, 0.6))
                        })
                        .when(!is_sel, |el| {
                            el.bg(hx(p.bg_deep))
                                .border_color(hx(p.border))
                                .hover(|st| st.bg(hx(p.panel_hi)))
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if this.panel_ui.compare_mode {
                                if let Some(pos) = this
                                    .panel_ui
                                    .compare_targets
                                    .iter()
                                    .position(|x| x == &target)
                                {
                                    this.panel_ui.compare_targets.remove(pos);
                                } else {
                                    this.panel_ui.compare_targets.push(target.clone());
                                }
                                cx.notify();
                            } else {
                                this.msg_target = Some(target.clone());
                                this.panel_ui.followup = None;
                                this.focus_input("msg", window, cx);
                            }
                        }))
                        .child(dot(dot_col, t.working))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(9.5))
                                .text_color(hx(if is_sel { accent } else { p.text_soft }))
                                .whitespace_nowrap()
                                .child(label),
                        ),
                );
            }
            // Named teams from `buffdeck-msg team add` send one broadcast.
            for team in teams_now {
                let tok = format!("@{}", team.name);
                let is_sel = !compare_on && team_sel.as_deref() == Some(tok.as_str());
                let accent = p.lime;
                let tok_click = tok.clone();
                let n = team.targets.len();
                chips = chips.child(
                    div()
                        .id(format!("msg-team-{}", team.name))
                        .h(px(24.))
                        .px(px(8.))
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .border_1()
                        .when(is_sel, |el| {
                            el.bg(hxa(accent, 0.14)).border_color(hxa(accent, 0.6))
                        })
                        .when(!is_sel, |el| {
                            el.bg(hx(p.bg_deep))
                                .border_color(hx(p.border))
                                .hover(|st| st.bg(hx(p.panel_hi)))
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if this.panel_ui.compare_mode {
                                let teams = crate::config::load_settings().teams;
                                match crate::teams::expand_token(&tok_click, &teams) {
                                    Ok(list) => {
                                        for t in list {
                                            if !this.panel_ui.compare_targets.contains(&t) {
                                                this.panel_ui.compare_targets.push(t);
                                            }
                                        }
                                    }
                                    Err(e) => this.toast(e, pal().rose),
                                }
                                cx.notify();
                            } else {
                                this.msg_target = Some(tok_click.clone());
                                this.panel_ui.followup = None;
                                this.focus_input("msg", window, cx);
                            }
                        }))
                        .child(dot(accent, false))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(9.5))
                                .text_color(hx(if is_sel { accent } else { p.text_soft }))
                                .whitespace_nowrap()
                                .child(tok),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(8.5))
                                .text_color(hx(p.muted))
                                .child(format!("{}", n)),
                        ),
                );
            }
            let cmp_on = self.panel_ui.compare_mode;
            let cmp_btn = div()
                .id("msg-compare-toggle")
                .h(px(24.))
                .px(px(8.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .border_1()
                .when(cmp_on, |el| {
                    el.bg(hxa(p.cyan, 0.14)).border_color(hxa(p.cyan, 0.6))
                })
                .when(!cmp_on, |el| {
                    el.bg(hx(p.bg_deep))
                        .border_color(hx(p.border))
                        .hover(|st| st.bg(hx(p.panel_hi)))
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.panel_ui.compare_mode = !this.panel_ui.compare_mode;
                    if this.panel_ui.compare_mode && this.panel_ui.compare_targets.is_empty() {
                        let targets = this.message_targets();
                        if let Some(sel) = this.selected_message_target(&targets) {
                            let t = sel.target.clone();
                            this.panel_ui.compare_targets.push(t);
                        }
                    }
                    cx.notify();
                }))
                .child(icon(
                    IconName::Copy,
                    if cmp_on { p.cyan } else { p.muted },
                    11.,
                ))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(9.))
                        .text_color(hx(if cmp_on { p.cyan } else { p.muted }))
                        .child(if cmp_on {
                            format!("COMPARE · {}", self.panel_ui.compare_targets.len())
                        } else {
                            "COMPARE".to_string()
                        }),
                );
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w_full()
                    .child(chips)
                    .child(cmp_btn),
            );
            if cmp_on {
                let cur = if self.panel_ui.timeout_secs == 0 {
                    compare::DEFAULT_TIMEOUT_SECS
                } else {
                    self.panel_ui.timeout_secs
                };
                let next = match cur {
                    60 => 120,
                    120 => 300,
                    _ => 60,
                };
                col = col.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(
                            button_base(
                                "compare-timeout",
                                format!("TIMEOUT {}s", cur),
                                p.muted,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.panel_ui.timeout_secs = next;
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.faint))
                                .whitespace_normal()
                                .child("Pick two or more chips, then SEND asks each target once."),
                        ),
                );
            }
        }
        col
    }
}
