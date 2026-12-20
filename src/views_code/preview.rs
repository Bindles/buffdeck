//! CODE screen: PREVIEW tab (local readable preview and OPEN IN BROWSER).

use super::*;

impl AppView {
    /// Drop PREVIEW state and target input (does not touch the project).
    pub(super) fn code_preview_reset(&mut self) {
        if !self.input_text("codepreview").is_empty() {
            self.set_input_text("codepreview", String::new());
        }
        self.code_ui.preview_target.clear();
        self.code_ui.preview_page = None;
        self.code_ui.preview_browser_note.clear();
        self.code_ui.preview_candidates.clear();
        self.code_ui.preview_folder.clear();
    }

    /// Rebuild the PREVIEW candidate list from the current project folder.
    pub fn code_preview_refresh_candidates(&mut self) {
        let folder = self.code_ui.folder.trim().to_string();
        self.code_ui.preview_folder = folder.clone();
        let root = Path::new(&folder);
        if folder.is_empty() || !root.is_dir() {
            self.code_ui.preview_candidates.clear();
            return;
        }
        self.code_ui.preview_candidates = crate::preview::candidates(root);
    }

    /// Load the target in the PREVIEW input (local HTML file or loopback URL).
    /// Returns true when the page loaded without an error.
    pub fn code_preview_load(&mut self, cx: &mut Context<Self>) -> bool {
        let target = self.input_text("codepreview").trim().to_string();
        let folder = self.code_ui.loaded_folder.trim().to_string();
        let root = (!folder.is_empty()).then(|| PathBuf::from(&folder));
        let page = crate::preview::load_target(root.as_deref(), &target);
        let ok = page.ok();
        self.code_ui.preview_target = page.target.clone();
        self.code_ui.preview_page = Some(page);
        self.code_ui.preview_browser_note.clear();
        cx.notify();
        ok
    }

    /// Hand the target in the PREVIEW input to the system default browser.
    /// Accepts loopback HTTP or HTTPS URLs only; local HTML files stay in the
    /// readable in-app preview. Never fetches the URL in-app. Returns true
    /// when the browser opener process was spawned; its later exit status is
    /// not checked.
    pub fn code_preview_open_browser(&mut self, cx: &mut Context<Self>) -> bool {
        let target = self.input_text("codepreview").trim().to_string();
        let (ok, note, _err_for_log) = match crate::preview::open_in_browser(&target) {
            Ok(url) => (
                true,
                format!("Sent to your browser: {}", one_line(&url, 120)),
                String::new(),
            ),
            Err(e) => {
                let shown = one_line(&e, 180);
                (false, format!("Browser open failed: {}", shown), shown)
            }
        };
        self.code_ui.preview_browser_note = note;
        cx.notify();
        #[cfg(debug_assertions)]
        bd_log!(
            info,
            "code",
            "preview open in browser ok={} url={} err={}",
            ok,
            one_line(&target, 120),
            _err_for_log
        );
        ok
    }

    pub(super) fn render_code_preview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        narrow: bool,
    ) -> AnyElement {
        let p = pal();
        if self.code_ui.loaded_folder.is_empty() {
            return no_folder(&p);
        }
        if self.code_ui.preview_folder != self.code_ui.folder.trim() {
            self.code_preview_refresh_candidates();
        }
        let controls = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .flex_wrap()
            .child(div().flex_1().min_w(px(180.)).child(self.input_box(
                "codepreview",
                "index.html, http://127.0.0.1:3000/ or https://localhost:3000/",
                window,
                cx,
            )))
            .child(
                button_base("code-preview-reload", "RELOAD", p.cyan, true).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.code_preview_load(cx);
                    },
                )),
            )
            .child(
                button_base("code-preview-open", "OPEN IN BROWSER", p.cyan, false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.code_preview_open_browser(cx);
                    }),
                ),
            );

        let cands = self.code_ui.preview_candidates.clone();
        let mut cand_row = div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .flex_none()
            .flex_wrap()
            .child(section_label("CANDIDATES", p.muted));
        if cands.is_empty() {
            cand_row = cand_row.child(hint_line(
                "No local HTML file, package.json dev/serve script, or common port candidate yet. Type a local file path or loopback URL above.",
            ));
        } else {
            for (idx, c) in cands.iter().enumerate() {
                let target = c.target.clone();
                cand_row = cand_row.child(
                    button_base(
                        format!("code-preview-candidate-{}", idx),
                        one_line(&c.label, 44),
                        p.cyan,
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_input_text("codepreview", target.clone());
                        this.code_preview_load(cx);
                    })),
                );
            }
        }

        let page = self.code_ui.preview_page.as_ref();
        let (status_text, status_color, truncated) = match page {
            None => (
                "No preview loaded yet. Pick a candidate or type a target, then press RELOAD."
                    .to_string(),
                p.muted,
                false,
            ),
            Some(pg) if !pg.error.is_empty() => (
                format!("ERROR · {}", one_line(&pg.error, 160)),
                p.rose,
                pg.truncated,
            ),
            Some(pg) => match pg.kind {
                crate::preview::PreviewKind::LoopbackHttp => (
                    format!(
                        "HTTP {} · {} bytes{}",
                        pg.status.unwrap_or(0),
                        pg.bytes,
                        if pg.title.is_empty() {
                            String::new()
                        } else {
                            format!(" · TITLE: {}", one_line(&pg.title, 70))
                        }
                    ),
                    p.lime,
                    pg.truncated,
                ),
                crate::preview::PreviewKind::LocalFile => (
                    format!(
                        "LOCAL FILE · {} bytes{}",
                        pg.bytes,
                        if pg.title.is_empty() {
                            String::new()
                        } else {
                            format!(" · TITLE: {}", one_line(&pg.title, 70))
                        }
                    ),
                    p.lime,
                    pg.truncated,
                ),
                crate::preview::PreviewKind::None => ("Ready.".to_string(), p.muted, false),
            },
        };
        let mut status_row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .flex_wrap()
            .child(
                div()
                    .flex_1()
                    .min_w(px(160.))
                    .font_family(FONT_MONO)
                    .text_size(px(10.5))
                    .text_color(hx(status_color))
                    .whitespace_normal()
                    .child(status_text),
            );
        if truncated {
            status_row = status_row.child(pill("TRUNCATED", p.amber, 0.12, p.amber));
        }
        if let Some(pg) = page
            && !pg.error.is_empty()
        {
            status_row = status_row.child(pill("OFFLINE", p.rose, 0.12, p.rose));
        }
        let mut browser_note_row = div();
        if !self.code_ui.preview_browser_note.is_empty() {
            let failed = self
                .code_ui
                .preview_browser_note
                .starts_with("Browser open failed");
            browser_note_row = div().w_full().flex_none().child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.5))
                    .text_color(hx(if failed { p.rose } else { p.lime }))
                    .whitespace_normal()
                    .child(self.code_ui.preview_browser_note.clone()),
            );
        }

        let mut body = div()
            .id("code-preview-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .p(px(10.));
        if let Some(pg) = page {
            if !pg.error.is_empty() {
                body = body.child(empty_state(
                    "PREVIEW ERROR",
                    &one_line(&pg.error, 240),
                    p.rose,
                ));
            } else if pg.lines.is_empty() {
                body = body.child(empty_state(
                    "EMPTY PAGE",
                    "The page loaded, but it has no readable text. Scripts, styles, images, and JavaScript are not run in this preview.",
                    p.muted,
                ));
            } else {
                for line in &pg.lines {
                    let (size, color, weight) = match line.kind {
                        crate::preview::PreviewLineKind::Heading => {
                            (13.0, p.text, FontWeight::SEMIBOLD)
                        }
                        crate::preview::PreviewLineKind::Link => (10.5, p.cyan, FontWeight::NORMAL),
                        crate::preview::PreviewLineKind::Text => {
                            (11.0, p.text_soft, FontWeight::NORMAL)
                        }
                    };
                    body = body.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(size))
                            .font_weight(weight)
                            .text_color(hx(color))
                            .whitespace_normal()
                            .child(line.text.clone()),
                    );
                }
            }
        } else {
            body = body.child(empty_state(
                "NO PREVIEW YET",
                "Pick a local HTML file, a package.json dev/serve script, or a loopback URL above, then press RELOAD. BuffDeck never sends preview data off this PC.",
                p.cyan,
            ));
        }
        let preview_pane = pane_shell(&p)
            .flex_1()
            .w_full()
            .child(pane_title(
                "LOCAL PREVIEW",
                p.cyan,
                Some(
                    pill(
                        if self.code_ui.loaded_folder.trim().is_empty() {
                            "NO FOLDER"
                        } else if narrow {
                            "LOCAL ONLY"
                        } else {
                            "LOCAL ONLY · READABLE TEXT"
                        },
                        p.cyan,
                        0.10,
                        p.cyan,
                    )
                    .into_any_element(),
                ),
            ))
            .child(body);
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(controls)
            .child(cand_row)
            .child(status_row)
            .child(browser_note_row)
            .child(hint_line(
                "Local-only readable preview: local HTML/text files inside the project folder and http://127.0.0.1, localhost, or [::1] URLs. No webview here: scripts, CSS layout, images, and JavaScript do not run; remote redirects are refused. Limits: 512 KB file, 256 KB response, 1.5 s timeout, 600 lines. OPEN IN BROWSER hands a loopback http:// or https:// URL to your default browser for real rendering and HTTPS; it never fetches the URL in-app.",
            ))
            .child(preview_pane)
            .into_any_element()
    }
}
