//! VISUAL OVERVIEW recent chat card.

use super::super::*;

impl AppView {
    pub(in crate::views_overview) fn render_visual_recent_card(
        &self,
        c: &ChatSummary,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let desktop = c.is_desktop();
        let accent = if desktop {
            p.blue
        } else {
            accent_for_slot(c.slot.min(MAX_PROFILES - 1))
        };
        let source = if desktop {
            "DESKTOP".to_string()
        } else {
            format!("A{}", c.slot.min(MAX_PROFILES - 1) + 1)
        };
        let key = c.key();
        let chat_id = c.chat_id.clone();
        let slot = c.slot.min(MAX_PROFILES - 1);
        let title = if !c.title.trim().is_empty() {
            c.title.clone()
        } else if !c.first_prompt.trim().is_empty() {
            c.first_prompt.clone()
        } else {
            c.chat_id.clone()
        };
        let project = if !c.project_root.trim().is_empty() {
            shorten_path(&c.project_root)
        } else if !c.project.trim().is_empty() {
            c.project.clone()
        } else {
            shorten_path(&c.dir.to_string_lossy())
        };
        let prompt = if !c.last_prompt.trim().is_empty() {
            c.last_prompt.clone()
        } else {
            c.first_prompt.clone()
        };
        let answer = if !c.last_ai.trim().is_empty() {
            c.last_ai.clone()
        } else {
            c.turn_answers
                .last()
                .map(|(_, a)| a.clone())
                .unwrap_or_default()
        };
        let when = if c.updated_at > 0 {
            fmt_ago(c.updated_at)
        } else {
            String::new()
        };
        let can_resume = !desktop && self.live.get(slot).and_then(|l| l.as_ref()).is_none();
        let key_click = key.clone();
        let code_folder = crate::workbench::chat_project_folder(&c.project_root, &c.project);

        let mut meta = div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .child(pill(source, accent, 0.12, accent))
            .when(!when.is_empty(), |el| {
                el.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .child(when),
                )
            })
            .child(div().flex_1());
        if c.prompt_tokens > 0 {
            meta = meta.child(pill(
                format!("{} tok", fmt_k(c.prompt_tokens)),
                p.cyan,
                0.08,
                p.cyan,
            ));
        }
        if c.tool_calls > 0 {
            meta = meta.child(pill(
                format!("{} tools", c.tool_calls),
                p.violet,
                0.08,
                p.violet,
            ));
        }
        if c.credits > 0.0 {
            meta = meta.child(pill(format!("{:.2} cr", c.credits), p.amber, 0.08, p.amber));
        }

        let mut actions = div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .flex_wrap()
            .child(
                button_base(
                    format!("visual-recent-open-{}", c.key()),
                    "HISTORY",
                    accent,
                    false,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.history_selected = Some(key_click.clone());
                    this.nav = Nav::History;
                    window.focus(&this.focus_root, cx);
                    cx.notify();
                })),
            );
        if let Some(folder) = code_folder {
            actions = actions.child(
                button_base(format!("visual-code-{}", c.key()), "CODE", p.cyan, false).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.open_folder_in_code(&folder, cx);
                    }),
                ),
            );
        }
        if can_resume {
            actions = actions.child(
                button_base(
                    format!("visual-recent-resume-{}", c.key()),
                    "RESUME",
                    p.lime,
                    true,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.active_tab = Some(slot);
                    this.account_last_tab[slot] = slot;
                    this.start_session(slot, Some(&chat_id), window, cx);
                    cx.notify();
                })),
            );
        }

        div()
            .id(format!("visual-recent-{}", c.key()))
            .flex_1()
            .min_w(px(260.))
            .flex()
            .flex_col()
            .gap_2()
            .p(px(12.))
            .rounded(px(14.))
            .bg(linear_gradient(
                165.,
                linear_color_stop(hsa(accent, 0.10), 0.),
                linear_color_stop(hsa(p.panel, 0.98), 1.),
            ))
            .border_1()
            .border_color(hxa(accent, 0.26))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.5))
                            .text_color(hx(p.text))
                            .truncate()
                            .flex_1()
                            .child(one_line(&title, 52)),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .truncate()
                            .max_w(px(150.))
                            .child(project),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p(px(9.))
                    .rounded(px(10.))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(hsa(p.bg_deep, 0.92), 0.),
                        linear_color_stop(hsa(p.panel, 0.92), 1.),
                    ))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(if prompt.trim().is_empty() {
                                p.faint
                            } else {
                                p.text
                            }))
                            .truncate()
                            .child(if prompt.trim().is_empty() {
                                "no prompt".to_string()
                            } else {
                                one_line(&prompt, 130)
                            }),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(if answer.trim().is_empty() {
                                p.faint
                            } else {
                                p.text_soft
                            }))
                            .truncate()
                            .child(if answer.trim().is_empty() {
                                "no answer yet".to_string()
                            } else {
                                one_line(&answer, 160)
                            }),
                    ),
            )
            .child(meta)
            .child(actions)
            .into_any_element()
    }
}
