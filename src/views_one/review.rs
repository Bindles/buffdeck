use super::*;
use crate::finish::{
    events::redact_summary,
    evidence::Side,
    review::{self, Review},
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// Revisions are identifiers, not prose. Show a short safe prefix.
fn short_revision(value: &str) -> String {
    let clean: String = value
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(12)
        .collect();
    if clean.is_empty() {
        "unknown".into()
    } else {
        clean
    }
}

pub(super) struct Inspection {
    project: PathBuf,
    ticket: String,
    result: Result<Review, String>,
    index: usize,
    mode: usize,
    previews: [Option<(Arc<Image>, u32, u32)>; 2],
}

impl Inspection {
    fn select(&mut self, index: usize) {
        self.index = index;
        self.previews = [Side::Before, Side::After].map(|side| {
            let report = self.result.as_ref().ok()?;
            let (bytes, w, h) = report.png(report.scenarios.get(index)?, side)?;
            Some((Arc::new(Image::from_bytes(ImageFormat::Png, bytes)), w, h))
        });
    }
}

impl AppView {
    fn open_evidence(&mut self, project: &Path, ticket: &str) {
        let mut view = Inspection {
            project: project.to_path_buf(),
            ticket: ticket.to_owned(),
            result: review::inspect(project, ticket),
            index: 0,
            mode: 0,
            previews: [None, None],
        };
        view.select(0);
        self.one.proof = Some(view);
    }

    /// Debug-build hook: open the review panel for the selected Board ticket.
    #[cfg(debug_assertions)]
    pub(crate) fn one_dev_open_evidence(&mut self) {
        if let Some(root) = self.one_dir()
            && let Some(ticket) = self.one.selected_ticket.clone()
        {
            self.open_evidence(&root, &ticket);
        }
    }

    pub(super) fn evidence_panel(
        &self,
        project: &Path,
        ticket: &str,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pal();
        let opened = self
            .one
            .proof
            .as_ref()
            .filter(|s| s.project == project && s.ticket == ticket);
        let root = project.to_path_buf();
        let id = ticket.to_owned();
        let mut controls = div().flex().flex_wrap().gap(px(SM)).child(
            one_btn(
                "proof-load",
                if opened.is_some() {
                    "Recheck evidence"
                } else {
                    "Review evidence"
                },
                p.highlight,
                false,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_evidence(&root, &id);
                cx.notify();
            })),
        );
        let body = div().flex().flex_col().gap(px(SM)).w_full().pt(px(SM));
        let Some(view) = opened else {
            return body.child(controls);
        };
        controls = controls.child(
            one_btn("proof-close", "Close review", p.secondary, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.one.proof = None;
                    cx.notify();
                },
            )),
        );
        let mut body = body.child(controls);
        let r = match &view.result {
            Ok(r) => r,
            Err(e) => return body.child(help_line(e)),
        };
        let m = &r.manifest;
        body = body.child(help_line(&format!(
            "{} · {} → {} · {} files changed",
            redact_summary(&m.owner),
            short_revision(&m.source_revision),
            short_revision(&m.candidate_revision),
            m.changed_files.len()
        )));
        if r.issues.is_empty() {
            body = body.child(help_line(
                "Integrity checks passed at inspection. No approval recorded.",
            ));
        }
        for issue in r.issues.iter().take(6) {
            body = body.child(
                div()
                    .text_size(px(BODY))
                    .text_color(hx(p.warn))
                    .whitespace_normal()
                    .child(issue.clone()),
            );
        }
        for check in m.commands.iter().take(6) {
            let status = match check.exit_status {
                Some(0) => "Passed",
                Some(_) => "Failed",
                None => "Unknown",
            };
            body = body.child(help_line(&format!(
                "{status} · {}",
                redact_summary(&check.label)
            )));
        }
        if let Some(name) = r.scenarios.get(view.index) {
            let mut nav = div()
                .flex()
                .flex_wrap()
                .gap(px(SM))
                .items_center()
                .child(help_line(&format!(
                    "{} / {} · {}",
                    view.index + 1,
                    r.scenarios.len(),
                    redact_summary(name)
                )));
            for (id, label, target) in [
                ("proof-prev", "Previous", view.index.checked_sub(1)),
                ("proof-next", "Next", Some(view.index + 1)),
            ] {
                if let Some(idx) = target.filter(|&n| n < r.scenarios.len()) {
                    nav = nav.child(one_btn(id, label, p.accent, false).on_click(cx.listener(
                        move |this, _, _, cx| {
                            if let Some(s) = &mut this.one.proof {
                                s.select(idx);
                            }
                            cx.notify();
                        },
                    )));
                }
            }
            for (mode, label) in ["Pair", "Before", "After"].into_iter().enumerate() {
                nav = nav.child(
                    one_btn(("proof-mode", mode), label, p.highlight, view.mode == mode).on_click(
                        cx.listener(move |this, _, _, cx| {
                            if let Some(s) = &mut this.one.proof {
                                s.mode = mode;
                            }
                            cx.notify();
                        }),
                    ),
                );
            }
            body = body.child(nav);
            if let [Some((_, w, h)), Some((_, x, y))] = &view.previews
                && (w, h) != (x, y)
            {
                body = body.child(help_line("Different dimensions. Compare content only."));
            }
            let mut pair = div()
                .flex()
                .w_full()
                .gap(px(SM))
                .when(width < 820., |d| d.flex_col());
            for (i, (label, preview)) in ["Before", "After"]
                .into_iter()
                .zip(&view.previews)
                .enumerate()
            {
                if view.mode != 0 && view.mode != i + 1 {
                    continue;
                }
                let mut pane = div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .when(width >= 820., |d| d.flex_1())
                    .gap(px(XS));
                if let Some((image, w, h)) = preview {
                    pane = pane
                        .child(help_line(&format!("{label} · {w} × {h}")))
                        .child(img(image.clone()).w_full().h(px(if view.mode == 0 {
                            245.
                        } else {
                            460.
                        })));
                } else {
                    pane = pane.child(help_line(&format!("{label} · No verified PNG preview")));
                }
                pair = pair.child(pane);
            }
            body = body.child(pair);
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::short_revision;

    #[test]
    fn revisions_show_a_short_safe_prefix() {
        assert_eq!(
            short_revision("7932a2ac52653f6d9d5bc424ae771fbbfba655b7"),
            "7932a2ac5265"
        );
        assert_eq!(short_revision("../../../etc/passwd"), "etcpasswd");
        assert_eq!(short_revision("***"), "unknown");
    }
}
