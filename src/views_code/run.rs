//! CODE screen: RUN tab command runner (state actions and rendering).

use super::*;

impl AppView {
    pub fn code_run_start(&mut self, cx: &mut Context<Self>) {
        if self.code_ui.cmd_running {
            self.toast("A command is already running.", pal().amber);
            cx.notify();
            return;
        }
        let command = self.input_text("codecmd").trim().to_string();
        if command.is_empty() {
            self.toast("Type a command to run.", pal().amber);
            cx.notify();
            return;
        }
        let folder = self.code_ui.folder.trim().to_string();
        if folder.is_empty() || !Path::new(&folder).is_dir() {
            self.toast(
                "Open a project folder before running a command.",
                pal().rose,
            );
            cx.notify();
            return;
        }
        let done = Arc::new(Mutex::new(None));
        self.code_ui.cmd_done = done.clone();
        self.code_ui.cmd_running = true;
        self.code_ui.cmd_active = command.clone();
        self.code_ui.cmd_result = None;
        let root = PathBuf::from(folder);
        std::thread::spawn(move || {
            let res = code::run_command(&root, &command, CODE_CMD_TIMEOUT_MS);
            if let Ok(mut slot) = done.lock() {
                *slot = Some(res);
            }
        });
        cx.notify();
    }

    pub(super) fn render_code_run(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let ui = &self.code_ui;
        let has_folder = !ui.folder.trim().is_empty() && Path::new(ui.folder.trim()).is_dir();
        let running = ui.cmd_running;

        let row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_wrap()
            .flex_none()
            .child(div().flex_1().min_w(px(140.)).child(self.input_box(
                "codecmd",
                if has_folder {
                    "Command to run in the project folder…"
                } else {
                    "Open a project folder first…"
                },
                window,
                cx,
            )))
            .child(
                button_base(
                    "code-run",
                    if running { "RUNNING…" } else { "RUN" },
                    if running { p.muted } else { p.cyan },
                    !running,
                )
                .on_click(cx.listener(|this, _, _, cx| this.code_run_start(cx))),
            );

        let mut result_pane = div()
            .id("code-run-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .p(px(10.))
            .rounded(px(CARD_RADIUS))
            .bg(hx(p.card))
            .border_1()
            .border_color(hx(p.border));
        if running {
            result_pane = result_pane
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .flex_wrap()
                        .child(pill("RUNNING", p.amber, 0.12, p.amber))
                        .child(mono("background thread · 60 s limit", 10., p.muted)),
                )
                .child(
                    div()
                        .pt(px(8.))
                        .font_family(FONT_MONO)
                        .text_size(px(10.5))
                        .text_color(hx(p.text))
                        .whitespace_normal()
                        .child(format!("$ {}", ui.cmd_active)),
                )
                .child(div().pt(px(8.)).child(hint_line(
                    "The command runs in the project folder on a background thread with a 60 s timeout. Output is capped at 64 KB. The command and output are not logged.",
                )));
        } else if let Some(res) = &ui.cmd_result {
            let ok = res.exit_code == Some(0) && !res.timed_out && res.error.is_empty();
            let mut head = div().flex().items_center().gap_2().flex_wrap();
            if res.timed_out {
                head = head.child(pill("TIMED OUT", p.amber, 0.12, p.amber));
            } else if let Some(code) = res.exit_code {
                head = head.child(pill(
                    format!("EXIT {}", code),
                    if ok { p.lime } else { p.rose },
                    0.12,
                    if ok { p.lime } else { p.rose },
                ));
            } else {
                head = head.child(pill("NO EXIT CODE", p.rose, 0.12, p.rose));
            }
            if res.truncated {
                head = head.child(pill("TRUNCATED", p.amber, 0.12, p.amber));
            }
            head = head
                .child(pill(
                    format!("{:.2} s", res.duration_ms as f64 / 1000.0),
                    p.cyan,
                    0.10,
                    p.cyan,
                ))
                .child(mono(format!("$ {}", res.command), 10.5, p.text));
            result_pane = result_pane.child(head);
            if !res.cwd.trim().is_empty() {
                result_pane = result_pane.child(
                    div()
                        .pt(px(4.))
                        .child(hint_line(&format!("in {}", res.cwd))),
                );
            }
            if !res.error.is_empty() {
                result_pane = result_pane.child(
                    div()
                        .pt(px(8.))
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.rose))
                        .whitespace_normal()
                        .child(res.error.clone()),
                );
            }
            let mut output = div().pt(px(8.)).flex().flex_col().w_full().min_w_0();
            if res.output.trim().is_empty() {
                output = output.child(hint_line("(no output)"));
            } else {
                const MAX_OUT_LINES: usize = 500;
                let lines: Vec<&str> = res.output.lines().collect();
                for line in lines.iter().take(MAX_OUT_LINES) {
                    output = output.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .line_height(px(14.))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .child(wrap_leading(line)),
                    );
                }
                if lines.len() > MAX_OUT_LINES || res.truncated {
                    output = output.child(div().pt(px(6.)).child(hint_line(&format!(
                        "Showing {} of {} output lines.{}",
                        lines.len().min(MAX_OUT_LINES),
                        lines.len(),
                        if res.truncated {
                            " Output was capped at 64 KB."
                        } else {
                            ""
                        }
                    ))));
                }
            }
            result_pane = result_pane.child(output);
        } else {
            result_pane = result_pane.child(empty_state(
                "COMMAND OUTPUT",
                "Type a command above and press RUN. It runs in the open project folder. Reads, tests, and builds stay local; BuffDeck never logs the command or output.",
                p.cyan,
            ));
        }

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(row)
            .child(hint_line(if has_folder {
                "Runs with your user permissions in the project folder. Use the normal chat tabs for the coding agent."
            } else {
                "Open a project folder on the FILES tab before running a command."
            }))
            .child(result_pane)
            .into_any_element()
    }
}
