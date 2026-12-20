//! CODE screen: MCP tab (project/user server list, ADD and REMOVE).

use super::*;

impl AppView {
    /// Load the MCP server list for the open project folder. Env values are
    /// never read into the UI; only names are shown.
    pub(super) fn code_refresh_mcp(&mut self) {
        let folder = self.code_ui.folder.trim().to_string();
        self.code_ui.mcp_loaded_folder = folder.clone();
        if folder.is_empty() || !Path::new(&folder).is_dir() {
            self.code_ui.mcp_servers.clear();
            self.code_ui.mcp_error = if self.code_ui.loaded_folder.trim().is_empty() {
                String::new()
            } else {
                "Project folder not found.".to_string()
            };
            return;
        }
        match crate::mcp::list_servers(&folder) {
            Ok(list) => {
                self.code_ui.mcp_servers = list;
                self.code_ui.mcp_error.clear();
            }
            Err(e) => {
                self.code_ui.mcp_servers.clear();
                self.code_ui.mcp_error = e;
            }
        }
    }

    pub(super) fn code_mcp_error(&mut self, msg: &str) {
        self.code_ui.mcp_error = msg.to_string();
        self.code_ui.mcp_note.clear();
        self.toast(format!("MCP: {}", one_line(msg, 90)), pal().rose);
    }

    /// ADD SERVER: first click validates and arms, second confirming click with
    /// the same inputs writes one project server to `.agents/mcp.json`.
    pub fn code_mcp_add(&mut self, cx: &mut Context<Self>) {
        let folder = self.code_ui.folder.trim().to_string();
        if folder.is_empty() || !Path::new(&folder).is_dir() {
            self.code_mcp_error("Open a project folder first.");
            cx.notify();
            return;
        }
        let raw_name = self.input_text("mcpname").trim().to_string();
        let raw_cmd = self.input_text("mcpcmd").trim().to_string();
        let name = match crate::mcp::validate_name(&raw_name) {
            Ok(n) => n,
            Err(e) => {
                self.code_mcp_error(&e);
                cx.notify();
                return;
            }
        };
        if let Err(e) = crate::mcp::validate_command(&raw_cmd) {
            self.code_mcp_error(&e);
            cx.notify();
            return;
        }
        let pending = (raw_name, raw_cmd.clone());
        if self.code_ui.mcp_add_armed.as_ref() != Some(&pending) {
            self.code_ui.mcp_add_armed = Some(pending);
            self.code_ui.mcp_error.clear();
            self.code_ui.mcp_note.clear();
            self.toast(
                format!(
                    "Click CONFIRM ADD to add {} to .agents/mcp.json.",
                    one_line(&name, 60)
                ),
                pal().amber,
            );
            cx.notify();
            return;
        }
        self.code_ui.mcp_add_armed = None;
        self.code_ui.mcp_error.clear();
        self.code_ui.mcp_note.clear();
        match crate::mcp::add_project_server(&folder, &name, &raw_cmd) {
            Ok(s) => {
                self.set_input_text("mcpname", String::new());
                self.set_input_text("mcpcmd", String::new());
                self.code_refresh_mcp();
                self.code_ui.mcp_note = format!(
                    "Added server {} to .agents/mcp.json. BuffDeck does not start it.",
                    one_line(&s.name, 60)
                );
                self.toast("MCP server added.", pal().lime);
            }
            Err(e) => {
                self.code_refresh_mcp();
                self.code_ui.mcp_error = e;
            }
        }
        cx.notify();
    }

    /// REMOVE: first click arms, second confirming click removes one project
    /// server. User-level servers are never touched.
    pub fn code_mcp_remove(&mut self, name: &str, cx: &mut Context<Self>) {
        let folder = self.code_ui.folder.trim().to_string();
        if folder.is_empty() || !Path::new(&folder).is_dir() {
            self.code_mcp_error("Open a project folder first.");
            cx.notify();
            return;
        }
        if self.code_ui.mcp_remove_armed.as_deref() != Some(name) {
            self.code_ui.mcp_remove_armed = Some(name.to_string());
            self.code_ui.mcp_error.clear();
            self.code_ui.mcp_note.clear();
            self.toast(
                format!(
                    "Click CONFIRM REMOVE to remove {} from this project.",
                    one_line(name, 60)
                ),
                pal().amber,
            );
            cx.notify();
            return;
        }
        self.code_ui.mcp_remove_armed = None;
        self.code_ui.mcp_error.clear();
        self.code_ui.mcp_note.clear();
        match crate::mcp::remove_project_server(&folder, name) {
            Ok(true) => {
                self.code_refresh_mcp();
                self.code_ui.mcp_note = format!(
                    "Removed server {} from .agents/mcp.json.",
                    one_line(name, 60)
                );
                self.toast("MCP server removed.", pal().lime);
            }
            Ok(false) => {
                self.code_refresh_mcp();
                self.code_ui.mcp_error = format!(
                    "Server {} is no longer in this project.",
                    one_line(name, 60)
                );
            }
            Err(e) => {
                self.code_refresh_mcp();
                self.code_ui.mcp_error = e;
            }
        }
        cx.notify();
    }

    pub(super) fn render_code_mcp(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        if self.code_ui.mcp_loaded_folder != self.code_ui.folder.trim() {
            self.code_refresh_mcp();
        }
        if self.code_ui.loaded_folder.is_empty() {
            return no_folder(&p);
        }
        let folder = self.code_ui.folder.trim().to_string();
        let has_folder = !folder.is_empty() && Path::new(&folder).is_dir();
        let name_now = self.input_text("mcpname").trim().to_string();
        let cmd_now = self.input_text("mcpcmd").trim().to_string();
        let add_armed = !name_now.is_empty()
            && self.code_ui.mcp_add_armed.as_ref() == Some(&(name_now, cmd_now));
        let ui = &self.code_ui;

        let trust = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .p(px(8.))
            .rounded(px(10.))
            .bg(hxa(p.amber, 0.07))
            .border_1()
            .border_color(hxa(p.amber, 0.30))
            .child(pill("TRUST", p.amber, 0.12, p.amber))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.text_soft))
                    .whitespace_normal()
                    .child(crate::mcp::TRUST_NOTE),
            );

        let add_row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_wrap()
            .flex_none()
            .child(div().flex_1().min_w(px(130.)).child(self.input_box(
                "mcpname",
                "server-name",
                window,
                cx,
            )))
            .child(div().flex_1().min_w(px(180.)).child(self.input_box(
                "mcpcmd",
                "command and args",
                window,
                cx,
            )))
            .child(
                button_base(
                    "mcp-add",
                    if add_armed {
                        "CONFIRM ADD"
                    } else {
                        "ADD SERVER"
                    },
                    p.cyan,
                    add_armed,
                )
                .on_click(cx.listener(|this, _, _, cx| this.code_mcp_add(cx))),
            );

        let mut notes = div().flex().flex_col().gap_1().w_full().flex_none();
        if !ui.mcp_error.is_empty() {
            notes = notes.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.rose))
                    .whitespace_normal()
                    .child(format!("MCP ERROR: {}", ui.mcp_error)),
            );
        }
        if !ui.mcp_note.is_empty() {
            notes = notes.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.lime))
                    .whitespace_normal()
                    .child(ui.mcp_note.clone()),
            );
        }

        let mut list = div()
            .id("code-mcp-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(8.));
        if ui.mcp_servers.is_empty() {
            list = list.child(empty_state(
                "NO MCP SERVERS",
                if ui.mcp_error.is_empty() {
                    "No .agents/mcp.json in this project and no user-level mcp.json yet. Add one project server above. BuffDeck never starts a server or prints env values."
                } else {
                    "Fix the MCP config or open another project folder."
                },
                if ui.mcp_error.is_empty() {
                    p.violet
                } else {
                    p.amber
                },
            ));
        } else {
            for (i, s) in ui.mcp_servers.iter().enumerate() {
                let is_project = s.scope == "project";
                let armed = ui.mcp_remove_armed.as_deref() == Some(s.name.as_str());
                let scope_color = if is_project { p.cyan } else { p.violet };
                let badges = div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_wrap()
                    .child(pill(
                        if is_project { "PROJECT" } else { "USER" },
                        scope_color,
                        0.12,
                        scope_color,
                    ))
                    .child(if s.enabled {
                        pill("ENABLED", p.lime, 0.10, p.lime)
                    } else {
                        pill("DISABLED", p.muted, 0.10, p.muted)
                    });
                let mut card = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .min_w_0()
                    .p(px(10.))
                    .rounded(px(10.))
                    .bg(hxa(p.bg_deep, 0.55))
                    .border_1()
                    .border_color(if armed {
                        hxa(p.rose, 0.55)
                    } else {
                        hxa(p.border, 0.8)
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .flex_wrap()
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(11.))
                                    .text_color(hx(p.text))
                                    .truncate()
                                    .child(s.name.clone()),
                            )
                            .child(badges),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .child(format!("$ {}", s.command)),
                    );
                if !s.env_names.is_empty() {
                    card = card.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.muted))
                            .whitespace_normal()
                            .child(format!(
                                "env: {} (names only; values are never shown)",
                                s.env_names.join(", ")
                            )),
                    );
                }
                if is_project {
                    if armed {
                        card = card.child(hint_line(
                            "Press CONFIRM REMOVE to remove this server from .agents/mcp.json. The user-level file is never changed.",
                        ));
                    }
                    let name_rm = s.name.clone();
                    card =
                        card.child(
                            div().flex().items_center().gap_2().flex_wrap().child(
                                button_base(
                                    format!("mcp-remove-{}", i),
                                    if armed { "CONFIRM REMOVE" } else { "REMOVE" },
                                    p.rose,
                                    armed,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| this.code_mcp_remove(&name_rm, cx),
                                )),
                            ),
                        );
                } else {
                    card = card.child(hint_line(
                        "User-level server from mcp.json in the BuffDeck home folder. Read-only here.",
                    ));
                }
                list = list.child(card);
            }
        }

        let list_pane = pane_shell(&p)
            .flex_1()
            .w_full()
            .child(pane_title(
                "MCP SERVERS",
                p.violet,
                Some(
                    pill(
                        format!("{} SERVERS", ui.mcp_servers.len()),
                        p.violet,
                        0.10,
                        p.violet,
                    )
                    .into_any_element(),
                ),
            ))
            .child(list);
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(trust)
            .child(add_row)
            .child(hint_line(&format!(
                "Adds one server to {}/.agents/mcp.json after a second confirming click. Args split on spaces. BuffDeck never starts a server, approves a tool call, or shows env values.{}",
                if has_folder {
                    one_line(&folder, 70)
                } else {
                    "(open a project folder first)".to_string()
                },
                if has_folder {
                    ""
                } else {
                    " Open a project folder on the FILES tab first."
                }
            )))
            .child(notes)
            .child(list_pane)
            .into_any_element()
    }
}
