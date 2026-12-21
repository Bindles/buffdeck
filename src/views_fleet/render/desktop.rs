use super::super::*;

impl AppView {
    /// Strip under the account cards: the Freebuff desktop app on that PC.
    pub(super) fn desktop_strip(d: &crate::fleet::DesktopSnapshot, ok: bool) -> AnyElement {
        let p = pal();
        let accent = p.blue;
        let status = d.status.as_str();
        let working = ok && d.working && status == "working";
        let status_col = if !ok {
            p.muted
        } else {
            match status {
                "working" => p.lime,
                "failed" => p.rose,
                "finished" => p.cyan,
                _ => p.muted,
            }
        };
        let status_txt = if !ok {
            "UNKNOWN".to_string()
        } else if working {
            "WORKING".to_string()
        } else if status == "failed" {
            "LAST FAILED".to_string()
        } else if status == "finished" {
            "LAST FINISHED".to_string()
        } else if status.is_empty() || status == "idle" {
            "IDLE".to_string()
        } else {
            status.to_uppercase()
        };
        let mut meta: Vec<String> = Vec::new();
        if !d.active_project.is_empty() {
            meta.push(d.active_project.clone());
        }
        if !d.active_model.is_empty() {
            meta.push(crate::desktop::short_model(&d.active_model));
        }
        if !d.active_effort.is_empty() {
            meta.push(format!("effort {}", d.active_effort));
        }
        div()
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .p(px(11.))
            .rounded(px(10.))
            .bg(hx(p.bg_deep))
            .border_1()
            .border_color(if working {
                hxa(p.lime, 0.45)
            } else {
                hxa(accent, 0.28)
            })
            .when(!ok, |el| el.opacity(0.82))
            .child(
                div()
                    .size(px(28.))
                    .flex_none()
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(hxa(accent, 0.12))
                    .child(icon(IconName::MessageSquare, accent, 14.)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(10.5))
                                    .text_color(hx(accent))
                                    .child("FREEBUFF DESKTOP"),
                            )
                            .when(!d.email.is_empty(), |el| {
                                el.child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.))
                                        .text_color(hx(p.muted))
                                        .truncate()
                                        .child(d.email.clone()),
                                )
                            }),
                    )
                    .when(!d.active_title.is_empty(), |el| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .min_w_0()
                                .w_full()
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(11.5))
                                        .text_color(hx(p.text))
                                        .truncate()
                                        .child(one_line(&d.active_title, 56)),
                                )
                                .when(!meta.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(10.))
                                            .text_color(hx(p.muted))
                                            .truncate()
                                            .child(format!("· {}", meta.join(" · "))),
                                    )
                                }),
                        )
                    })
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.faint))
                            .child(format!(
                                "{} project{} · {} chat{} · {} today · updated {}",
                                d.projects,
                                if d.projects == 1 { "" } else { "s" },
                                d.threads,
                                if d.threads == 1 { "" } else { "s" },
                                d.today_threads,
                                fmt_ago(d.updated_at)
                            )),
                    ),
            )
            .child(pill(status_txt, status_col, 0.1, status_col))
            .into_any_element()
    }
}
