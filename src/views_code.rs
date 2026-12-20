//! CODE workspace screen: project files, git changes and diffs, a command
//! runner, parallel git worktrees, MCP servers, and embedded shell terminals.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::app::AppView;
use crate::code::{
    self, CODE_CMD_TIMEOUT_MS, CommandResult, FilePreview, GitDiff, GitFile, GitStatus, TreeEntry,
    Worktree,
};
use crate::log::bd_log;
use crate::theme::{Palette, hx, hxa, pal};
use crate::util::one_line;
use crate::views_common::{CARD_RADIUS, PAGE_PAD_X, PAGE_PAD_Y, page_header};
use crate::widgets::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CodeTab {
    #[default]
    Files,
    Changes,
    Run,
    Worktrees,
    Mcp,
    Terminal,
    Preview,
}

impl CodeTab {
    fn id(self) -> &'static str {
        match self {
            CodeTab::Files => "files",
            CodeTab::Changes => "changes",
            CodeTab::Run => "run",
            CodeTab::Worktrees => "worktrees",
            CodeTab::Mcp => "mcp",
            CodeTab::Terminal => "terminal",
            CodeTab::Preview => "preview",
        }
    }
}

pub struct CodeUi {
    pub tab: CodeTab,
    pub folder: String,
    pub loaded_folder: String,
    pub initialized: bool,
    pub files: Vec<TreeEntry>,
    pub files_error: String,
    pub selected_file: Option<String>,
    pub preview: Option<FilePreview>,
    pub git: GitStatus,
    pub selected_diff: Option<String>,
    pub diff: Option<GitDiff>,
    pub worktrees: Vec<Worktree>,
    pub worktrees_error: String,
    pub wt_note: String,
    pub wt_action_error: String,
    pub cmd_running: bool,
    pub cmd_active: String,
    pub cmd_result: Option<CommandResult>,
    pub cmd_done: Arc<Mutex<Option<CommandResult>>>,
    pub wt_remove_armed: Option<String>,
    /// MCP servers from the project `.agents/mcp.json` and user-level
    /// `mcp.json` (env names only; never values).
    pub mcp_servers: Vec<crate::mcp::McpServer>,
    /// Project folder the MCP list was last loaded for.
    pub mcp_loaded_folder: String,
    pub mcp_error: String,
    pub mcp_note: String,
    /// Pending (name, command) waiting for a second confirming click.
    pub mcp_add_armed: Option<(String, String)>,
    /// Project server name waiting for a second confirming click on REMOVE.
    pub mcp_remove_armed: Option<String>,
    /// Shell tabs for the TERMINAL tab (max 4 live, least recently used
    /// unattached one closes first).
    pub shells: crate::views_terminal::ShellTabs,
    /// TERMINAL tab view state (scrollback offset, painted grid).
    pub term_view: crate::views_terminal::TermView,
    /// Project-wide text search results for the FILES tab (`None` shows the
    /// file tree instead).
    pub search_result: Option<code::SearchResult>,
    /// Snapshot of the text file open in the FILES editor (`None` = preview).
    pub edit: Option<code::EditSnapshot>,
    /// Last save/load error shown in the editor (external-change refusal etc.).
    pub edit_error: String,
    /// Short status line after save or reload.
    pub edit_note: String,
    /// Short status/error line for the new-file row.
    pub new_file_note: String,
    /// Last requested PREVIEW target (local file or loopback URL).
    pub preview_target: String,
    /// Last PREVIEW result (None until RELOAD or a candidate click).
    pub preview_page: Option<crate::preview::PreviewPage>,
    /// Short note after OPEN IN BROWSER (opened URL or a clear error).
    pub preview_browser_note: String,
    /// Candidate preview targets for the loaded project folder.
    pub preview_candidates: Vec<crate::preview::Candidate>,
    /// Project folder the preview candidate list was built for.
    pub preview_folder: String,
    /// True after the debug goal-template hook ran once (e2e only).
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    pub dev_goal_template_done: bool,
}

impl Default for CodeUi {
    fn default() -> Self {
        Self {
            tab: CodeTab::default(),
            folder: String::new(),
            loaded_folder: String::new(),
            initialized: false,
            files: Vec::new(),
            files_error: String::new(),
            selected_file: None,
            preview: None,
            git: Default::default(),
            selected_diff: None,
            diff: None,
            worktrees: Vec::new(),
            worktrees_error: String::new(),
            wt_note: String::new(),
            wt_action_error: String::new(),
            cmd_running: false,
            cmd_active: String::new(),
            cmd_result: None,
            cmd_done: Arc::new(Mutex::new(None)),
            wt_remove_armed: None,
            mcp_servers: Vec::new(),
            mcp_loaded_folder: String::new(),
            mcp_error: String::new(),
            mcp_note: String::new(),
            mcp_add_armed: None,
            mcp_remove_armed: None,
            shells: crate::views_terminal::ShellTabs::default(),
            term_view: crate::views_terminal::TermView::default(),
            search_result: None,
            edit: None,
            edit_error: String::new(),
            edit_note: String::new(),
            new_file_note: String::new(),
            preview_target: String::new(),
            preview_page: None,
            preview_browser_note: String::new(),
            preview_candidates: Vec::new(),
            preview_folder: String::new(),
            dev_goal_template_done: false,
        }
    }
}

fn mono(text: impl Into<SharedString>, size: f32, color: u32) -> Div {
    div()
        .font_family(FONT_MONO)
        .text_size(px(size))
        .text_color(hx(color))
        .child(text.into())
}

/// Preserve leading indentation in wrapped code lines by turning leading
/// spaces and tabs into non-breaking spaces; the rest of the line still wraps.
fn wrap_leading(line: &str) -> String {
    let mut out = String::new();
    let mut leading = true;
    for ch in line.chars() {
        if leading {
            match ch {
                ' ' => {
                    out.push('\u{00A0}');
                    continue;
                }
                '\t' => {
                    out.push_str("\u{00A0}\u{00A0}\u{00A0}\u{00A0}");
                    continue;
                }
                _ => leading = false,
            }
        }
        out.push(ch);
    }
    if out.is_empty() {
        out.push('\u{00A0}');
    }
    out
}

fn path_within(folder: &str, top: &str) -> bool {
    let folder = folder.trim();
    let top = top.trim();
    if folder.is_empty() || top.is_empty() {
        return false;
    }
    match (
        Path::new(folder).canonicalize(),
        Path::new(top).canonicalize(),
    ) {
        (Ok(f), Ok(t)) => f == t || f.starts_with(&t),
        _ => Path::new(folder) == Path::new(top),
    }
}

fn wrap_diff_line(line: &str) -> String {
    if (line.starts_with('+') && !line.starts_with("+++"))
        || (line.starts_with('-') && !line.starts_with("---"))
    {
        let mut out = String::new();
        let mut chars = line.chars();
        if let Some(sign) = chars.next() {
            out.push(sign);
        }
        out.push_str(&wrap_leading(chars.as_str()));
        out
    } else {
        wrap_leading(line)
    }
}

fn git_badge(gf: &GitFile, p: &Palette) -> Div {
    let code = gf.code.as_str();
    let label = if code.trim().is_empty() {
        "?".to_string()
    } else if code == "??" {
        "??".to_string()
    } else {
        code.trim().to_string()
    };
    let color = if code.contains('U') {
        p.rose
    } else if code == "??" {
        p.cyan
    } else if code.starts_with(' ') {
        p.amber
    } else {
        p.lime
    };
    pill(label, color, 0.12, color)
}

pub(crate) fn pane_shell(p: &Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .min_h_0()
        .min_w_0()
        .rounded(px(CARD_RADIUS))
        .bg(hx(p.card))
        .border_1()
        .border_color(hx(p.border))
        .overflow_hidden()
}

pub(crate) fn pane_title(title: &str, accent: u32, right: Option<AnyElement>) -> Div {
    let p = pal();
    let mut row = div()
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .flex_none()
        .px(px(10.))
        .py(px(7.))
        .border_b_1()
        .border_color(hx(p.border))
        .child(dot(accent, false))
        .child(section_label(title, p.text_soft));
    if let Some(r) = right {
        row = row.child(div().flex_1()).child(r);
    }
    row
}

pub(crate) fn no_folder(p: &Palette) -> AnyElement {
    div()
        .flex()
        .flex_1()
        .min_h_0()
        .items_center()
        .justify_center()
        .child(empty_state(
            "NO PROJECT OPEN",
            "Type a project folder path above and press OPEN. The screen opens your last saved folder first when one exists.",
            p.cyan,
        ))
        .into_any_element()
}

impl AppView {
    /// Default project folder for the CODE screen: the last used folder, then
    /// the active live tab's folder.
    fn code_default_folder(&self) -> String {
        let last = self.settings.last_cwd.trim();
        if !last.is_empty() {
            return last.to_string();
        }
        if let Some(live) = self
            .live
            .get(self.active_tab_idx())
            .and_then(|l| l.as_ref())
            && !live.cwd.trim().is_empty()
        {
            return live.cwd.clone();
        }
        String::new()
    }

    /// Keep the workspace in step with the path input. The initial render loads
    /// the default folder; OPEN and REFRESH load a new folder. Clearing the
    /// input clears the workspace. Typing a path never scans the folder until
    /// the user asks to open it.
    fn code_sync_folder(&mut self, cx: &mut Context<Self>) {
        let raw = self.input_text("codepath").trim().to_string();
        if !self.code_ui.initialized {
            self.code_ui.initialized = true;
            let init = if raw.is_empty() {
                self.code_default_folder()
            } else {
                raw
            };
            if !init.is_empty() {
                self.set_input_text("codepath", init.clone());
                self.code_load_folder(&init, false);
            }
            // Debug/e2e hook: prefill and start one command in the RUN tab.
            // Compiled out of release builds.
            #[cfg(not(debug_assertions))]
            let _ = cx;
            #[cfg(debug_assertions)]
            if let Ok(cmd) = std::env::var("BUFFDECK_DEV_CODE_CMD")
                && !cmd.trim().is_empty()
                && !self.code_ui.loaded_folder.is_empty()
            {
                self.set_input_text("codecmd", cmd);
                self.code_ui.tab = CodeTab::Run;
                self.code_run_start(cx);
            }
            // Debug/e2e hook: prefill the MCP add row; the e2e clicks the
            // buttons. Compiled out of release builds.
            #[cfg(debug_assertions)]
            if let Ok(v) = std::env::var("BUFFDECK_DEV_CODE_MCP")
                && let Some((name, cmd)) = v.split_once('|')
            {
                self.set_input_text("mcpname", name.trim().to_string());
                self.set_input_text("mcpcmd", cmd.trim().to_string());
            }
            // Debug/e2e hook: prefill and run one project-wide search in the
            // FILES tab. BUFFDECK_DEV_CODE_SEARCH_OPEN=1 also opens the first
            // result file. Compiled out of release builds.
            #[cfg(debug_assertions)]
            if let Ok(q) = std::env::var("BUFFDECK_DEV_CODE_SEARCH") {
                let q = q.trim().to_string();
                if !q.is_empty() && !self.code_ui.loaded_folder.is_empty() {
                    self.set_input_text("codesearch", q.clone());
                    self.code_search_run(cx);
                    let evidence = self.code_ui.search_result.as_ref().map(|r| {
                        (
                            r.total_hits,
                            r.files.len(),
                            r.truncated,
                            r.files.first().map(|f| f.path.clone()),
                        )
                    });
                    if let Some((hits, files, capped, first)) = evidence {
                        bd_log!(
                            info,
                            "code",
                            "dev search evidence: query={} hits={} files={} capped={}",
                            q,
                            hits,
                            files,
                            capped
                        );
                        let open = std::env::var("BUFFDECK_DEV_CODE_SEARCH_OPEN")
                            .ok()
                            .as_deref()
                            == Some("1");
                        if open && let Some(first) = first {
                            bd_log!(info, "code", "dev search open evidence: file={}", first);
                            self.code_select_file(&first, cx);
                        }
                    }
                }
            }
            // Debug/e2e hook: open one file in the editor, optionally replace
            // its buffer and save through the real path. Compiled out of
            // release builds.
            #[cfg(debug_assertions)]
            if let Ok(rel) = std::env::var("BUFFDECK_DEV_CODE_EDIT") {
                let rel = rel.trim().to_string();
                if !rel.is_empty() && !self.code_ui.loaded_folder.is_empty() {
                    self.code_select_file(&rel, cx);
                    let opened = self.code_edit_begin(&rel);
                    if opened && let Ok(txt) = std::env::var("BUFFDECK_DEV_CODE_EDIT_TEXT") {
                        self.set_input_text("codeedit", txt);
                    }
                    let original = self.code_ui.edit.as_ref().map(|s| s.bytes.clone());
                    let save =
                        std::env::var("BUFFDECK_DEV_CODE_EDIT_SAVE").ok().as_deref() == Some("1");
                    let mut saved = false;
                    if opened && save {
                        self.code_edit_save(cx);
                        saved = self.code_ui.edit_error.is_empty();
                    }
                    let changed = saved
                        && self
                            .code_ui
                            .edit
                            .as_ref()
                            .zip(original.as_ref())
                            .map(|(s, o)| &s.bytes != o)
                            .unwrap_or(false);
                    let err = one_line(&self.code_ui.edit_error, 90);
                    bd_log!(
                        info,
                        "code",
                        "dev edit evidence: file={} opened={} saved={} changed={} err={}",
                        rel,
                        opened,
                        saved,
                        changed,
                        err
                    );
                }
            }
            // Debug/e2e hook: load one local HTML file or loopback URL in the
            // PREVIEW tab and log evidence. Compiled out of release builds.
            #[cfg(debug_assertions)]
            if let Ok(target) = std::env::var("BUFFDECK_DEV_CODE_PREVIEW") {
                let target = target.trim().to_string();
                if !target.is_empty() && !self.code_ui.loaded_folder.is_empty() {
                    self.code_ui.tab = CodeTab::Preview;
                    self.set_input_text("codepreview", target.clone());
                    self.code_preview_refresh_candidates();
                    let ok = self.code_preview_load(cx);
                    let (kind, status, title, bytes, err) = match self.code_ui.preview_page.as_ref()
                    {
                        Some(pg) => (
                            pg.kind.as_str().to_string(),
                            pg.status.map(|s| s.to_string()).unwrap_or_default(),
                            one_line(&pg.title, 80),
                            pg.bytes,
                            one_line(&pg.error, 120),
                        ),
                        None => (
                            "none".into(),
                            String::new(),
                            String::new(),
                            0,
                            String::new(),
                        ),
                    };
                    bd_log!(
                        info,
                        "code",
                        "dev preview evidence: target={} kind={} ok={} status={} title={} bytes={} err={}",
                        target,
                        kind,
                        ok,
                        status,
                        title,
                        bytes,
                        err
                    );
                }
            }
            // Debug/e2e hook: apply one saved goal template from CODE in the
            // loaded folder. The real row click calls the same handler.
            // Compiled out of release builds.
            #[cfg(debug_assertions)]
            if !self.code_ui.dev_goal_template_done
                && let Ok(id) = std::env::var("BUFFDECK_DEV_CODE_GOAL_TEMPLATE")
            {
                let id = id.trim().to_string();
                if !id.is_empty() && !self.code_ui.loaded_folder.is_empty() {
                    self.code_ui.dev_goal_template_done = true;
                    self.code_goal_template_use(&id, cx);
                }
            }
            return;
        }
        if raw.is_empty()
            && (!self.code_ui.loaded_folder.is_empty()
                || !self.code_ui.folder.is_empty()
                || !self.code_ui.files.is_empty())
        {
            if self.code_edit_dirty() {
                self.code_edit_leave_blocked("closing the folder", cx);
                return;
            }
            self.code_clear_workspace();
        }
    }

    fn code_clear_workspace(&mut self) {
        if !self.input_text("codesearch").is_empty() {
            self.set_input_text("codesearch", String::new());
        }
        if !self.input_text("codeedit").is_empty() {
            self.set_input_text("codeedit", String::new());
        }
        if !self.input_text("codefile").is_empty() {
            self.set_input_text("codefile", String::new());
        }
        self.code_ui.search_result = None;
        self.code_preview_reset();
        let ui = &mut self.code_ui;
        ui.edit = None;
        ui.edit_error.clear();
        ui.edit_note.clear();
        ui.new_file_note.clear();
        ui.folder.clear();
        ui.loaded_folder.clear();
        ui.files.clear();
        ui.files_error.clear();
        ui.selected_file = None;
        ui.preview = None;
        ui.git = GitStatus::default();
        ui.selected_diff = None;
        ui.diff = None;
        ui.worktrees.clear();
        ui.worktrees_error.clear();
        ui.wt_note.clear();
        ui.wt_action_error.clear();
        ui.wt_remove_armed = None;
        ui.mcp_servers.clear();
        ui.mcp_loaded_folder.clear();
        ui.mcp_error.clear();
        ui.mcp_note.clear();
        ui.mcp_add_armed = None;
        ui.mcp_remove_armed = None;
        ui.shells.terminate_all();
        ui.term_view.scroll = 0;
    }

    fn code_load_folder(&mut self, folder: &str, keep_selection: bool) -> bool {
        let folder = folder.trim().to_string();
        let root = PathBuf::from(&folder);
        if self.code_ui.loaded_folder != folder {
            self.code_ui.search_result = None;
            if !self.input_text("codesearch").is_empty() {
                self.set_input_text("codesearch", String::new());
            }
            // A different project drops any open edit buffer and notes.
            self.code_edit_reset();
            self.code_preview_reset();
            self.code_ui.new_file_note.clear();
        }
        self.code_ui.folder = folder.clone();
        self.code_ui.loaded_folder = folder.clone();
        self.code_ui.wt_remove_armed = None;
        self.code_ui.mcp_remove_armed = None;
        self.code_ui.mcp_add_armed = None;
        self.code_ui.mcp_note.clear();
        if !keep_selection && !self.code_ui.cmd_running {
            self.code_ui.cmd_result = None;
        }
        if !root.is_dir() {
            self.code_edit_reset();
            let ui = &mut self.code_ui;
            ui.files.clear();
            ui.files_error = format!("Folder not found: {}", folder);
            ui.selected_file = None;
            ui.preview = None;
            ui.git = GitStatus::default();
            ui.selected_diff = None;
            ui.diff = None;
            ui.worktrees.clear();
            ui.worktrees_error = "No project folder open.".to_string();
            ui.mcp_servers.clear();
            ui.mcp_loaded_folder = folder.clone();
            ui.mcp_error = "Project folder not found.".to_string();
            return false;
        }
        let (files, files_error) = code::scan_tree(&root);
        self.code_ui.files = files;
        self.code_ui.files_error = files_error;
        if keep_selection {
            if let Some(sel) = self.code_ui.selected_file.clone() {
                self.code_ui.preview = Some(code::read_preview(&root, &sel));
            }
        } else {
            self.code_ui.selected_file = None;
            self.code_ui.preview = None;
        }
        let prev_diff = if keep_selection {
            self.code_ui.selected_diff.clone()
        } else {
            None
        };
        self.code_ui.git = code::git_status(&root);
        if keep_selection {
            self.code_ui.diff = prev_diff.as_deref().map(|rel| code::git_diff(&root, rel));
        } else {
            self.code_ui.selected_diff = None;
            self.code_ui.diff = None;
        }
        self.code_refresh_worktrees();
        self.code_refresh_mcp();
        true
    }

    fn code_refresh_worktrees(&mut self) {
        let folder = self.code_ui.folder.clone();
        let root = PathBuf::from(&folder);
        if !root.is_dir() {
            self.code_ui.worktrees.clear();
            self.code_ui.worktrees_error = "No project folder open.".to_string();
            return;
        }
        match code::worktree_list(&root) {
            Ok(list) => {
                self.code_ui.worktrees = list;
                self.code_ui.worktrees_error.clear();
            }
            Err(e) => {
                self.code_ui.worktrees.clear();
                self.code_ui.worktrees_error = e;
            }
        }
    }

    pub fn code_open_clicked(&mut self, cx: &mut Context<Self>) {
        let input = self.input_text("codepath").trim().to_string();
        if input.is_empty() {
            self.toast("Enter a project folder first.", pal().amber);
            cx.notify();
            return;
        }
        if input != self.code_ui.loaded_folder
            && self.code_edit_leave_blocked("opening another folder", cx)
        {
            return;
        }
        if self.code_load_folder(&input, false) {
            self.code_ui.wt_note.clear();
            self.code_ui.wt_action_error.clear();
            self.toast(format!("Opened {}", one_line(&input, 70)), pal().lime);
        } else {
            self.toast(
                format!("Folder not found: {}", one_line(&input, 70)),
                pal().rose,
            );
        }
        cx.notify();
    }

    pub fn code_refresh_clicked(&mut self, cx: &mut Context<Self>) {
        let input = self.input_text("codepath").trim().to_string();
        let folder = if input.is_empty() {
            self.code_ui.folder.clone()
        } else {
            input
        };
        if folder.is_empty() {
            self.toast("Enter a project folder first.", pal().amber);
            cx.notify();
            return;
        }
        let ok = self.code_load_folder(&folder, true);
        self.code_ui.wt_action_error.clear();
        if ok {
            self.toast("Code workspace refreshed.", pal().lime);
        } else {
            self.toast(
                format!("Folder not found: {}", one_line(&folder, 70)),
                pal().rose,
            );
        }
        cx.notify();
    }

    /// True while the editor buffer differs from the open snapshot.
    fn code_edit_dirty(&self) -> bool {
        self.code_ui
            .edit
            .as_ref()
            .is_some_and(|snap| self.input_text("codeedit") != snap.text)
    }

    /// Block an action that would discard unsaved editor text. Shows a note and
    /// toast and returns true when the action must stop.
    fn code_edit_leave_blocked(&mut self, what: &str, cx: &mut Context<Self>) -> bool {
        if !self.code_edit_dirty() {
            return false;
        }
        let msg = format!("Unsaved edits — SAVE or CANCEL before {}.", what);
        self.code_ui.edit_note = msg.clone();
        self.toast(msg, pal().amber);
        cx.notify();
        true
    }

    /// Drop the edit buffer, error, and status line (does not touch disk).
    fn code_edit_reset(&mut self) {
        self.code_ui.edit = None;
        self.code_ui.edit_error.clear();
        self.code_ui.edit_note.clear();
        if !self.input_text("codeedit").is_empty() {
            self.set_input_text("codeedit", String::new());
        }
    }

    /// Start a build in the open project folder from a saved goal template:
    /// a plan task plus the template tasks land on the task board for this
    /// folder. Uses the loaded folder only; never writes outside it.
    pub fn code_goal_template_use(&mut self, template_id: &str, cx: &mut Context<Self>) {
        let folder = self.code_ui.loaded_folder.trim().to_string();
        if folder.is_empty() {
            self.toast("Open a project folder first.", pal().amber);
            cx.notify();
            return;
        }
        let tpl = match crate::goal_templates::get(template_id) {
            Ok(t) => t,
            Err(e) => {
                self.toast(format!("Goal template: {}", one_line(&e, 120)), pal().rose);
                cx.notify();
                return;
            }
        };
        let project = Path::new(&folder)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let out = self
            .control
            .handle_build_from_template(&tpl.id, &folder, "", &project, "", "", 0, true, None);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            let bid = out
                .get("build")
                .and_then(|b| b.get("id"))
                .and_then(|x| x.as_str())
                .unwrap_or("?");
            let n = out
                .get("template_tasks")
                .and_then(|x| x.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            self.toast(
                format!("Started build {} from {}.", bid, one_line(&tpl.name, 32)),
                pal().lime,
            );
            bd_log!(
                info,
                "code",
                "code goal template: started build={} folder={} template={} template_tasks={}",
                bid,
                folder,
                tpl.id,
                n
            );
        } else {
            let err = out
                .get("error")
                .and_then(|x| x.as_str())
                .unwrap_or("could not start build");
            bd_log!(
                info,
                "code",
                "code goal template failed: template={} error={}",
                tpl.id,
                one_line(err, 140)
            );
            self.toast(format!("Goal template: {}", one_line(err, 120)), pal().rose);
        }
        cx.notify();
    }

    pub fn code_select_file(&mut self, rel: &str, cx: &mut Context<Self>) {
        let root = PathBuf::from(&self.code_ui.folder);
        if !root.is_dir() {
            return;
        }
        // Choosing a file cancels a clean open edit so two files are never
        // mixed; unsaved edits block the switch until SAVE or CANCEL.
        if self.code_edit_leave_blocked("opening another file", cx) {
            return;
        }
        if self.code_ui.edit.is_some() {
            self.code_edit_reset();
        }
        self.code_ui.selected_file = Some(rel.to_string());
        self.code_ui.preview = Some(code::read_preview(&root, rel));
        cx.notify();
    }

    /// Load `rel` into the editor buffer without a toast (EDIT and dev hook).
    fn code_edit_begin(&mut self, rel: &str) -> bool {
        let root = PathBuf::from(self.code_ui.folder.trim());
        match code::load_edit(&root, rel) {
            Ok(snap) => {
                self.code_ui.selected_file = Some(snap.path.clone());
                self.code_ui.preview = Some(code::read_preview(&root, &snap.path));
                self.set_input_text("codeedit", snap.text.clone());
                self.code_ui.edit = Some(snap);
                self.code_ui.edit_error.clear();
                self.code_ui.edit_note.clear();
                true
            }
            Err(e) => {
                self.code_ui.edit = None;
                self.code_ui.edit_error = e;
                false
            }
        }
    }

    /// Enter edit mode for the selected text file and focus the editor.
    pub fn code_edit_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rel) = self.code_ui.selected_file.clone() else {
            self.toast("Select a text file to edit.", pal().amber);
            cx.notify();
            return;
        };
        if self.code_edit_begin(&rel) {
            self.focus_input("codeedit", window, cx);
        } else {
            let msg = self.code_ui.edit_error.clone();
            self.toast(format!("Cannot edit: {}", one_line(&msg, 90)), pal().rose);
        }
        cx.notify();
    }

    /// Leave edit mode and discard the unsaved buffer.
    pub fn code_edit_cancel(&mut self, cx: &mut Context<Self>) {
        self.code_edit_reset();
        cx.notify();
    }

    /// Replace the edit buffer with the current file on disk after an external
    /// change (or when the user wants a fresh copy).
    pub fn code_edit_reload(&mut self, cx: &mut Context<Self>) {
        let rel = self
            .code_ui
            .edit
            .as_ref()
            .map(|s| s.path.clone())
            .or_else(|| self.code_ui.selected_file.clone());
        let Some(rel) = rel else {
            cx.notify();
            return;
        };
        if self.code_edit_begin(&rel) {
            self.code_ui.edit_note = "Reloaded from disk. The unsaved buffer was replaced.".into();
            self.toast("Reloaded file from disk.", pal().cyan);
        } else {
            let msg = self.code_ui.edit_error.clone();
            self.toast(format!("Reload failed: {}", one_line(&msg, 90)), pal().rose);
        }
        cx.notify();
    }

    /// Save the editor buffer only when the file on disk still matches the
    /// loaded snapshot. Refresh preview, file tree, git status, and diff.
    pub fn code_edit_save(&mut self, cx: &mut Context<Self>) {
        let Some(snap) = self.code_ui.edit.clone() else {
            return;
        };
        let folder = self.code_ui.folder.trim().to_string();
        let root = PathBuf::from(&folder);
        let text = self.input_text("codeedit").to_string();
        match code::save_edit(&root, &snap, &text) {
            Ok(next) => {
                let changed = next.bytes != snap.bytes;
                let rel = next.path.clone();
                self.code_ui.edit = Some(next);
                self.code_ui.edit_error.clear();
                // Reload with keep_selection so preview, CHANGES, and DIFF refresh.
                self.code_load_folder(&folder, true);
                self.code_ui.edit_note = if changed {
                    format!("Saved {}. Preview and diff refreshed.", rel)
                } else {
                    format!("Saved {} (no text change).", rel)
                };
                self.toast(format!("Saved {}.", one_line(&rel, 60)), pal().lime);
            }
            Err(e) => {
                self.code_ui.edit_error = e.clone();
                self.toast(format!("Save refused: {}", one_line(&e, 90)), pal().rose);
            }
        }
        cx.notify();
    }

    /// Create a new empty text file inside the loaded project, refresh, and
    /// select it. Refuses bad paths and existing files (see `code::create_file`).
    pub fn code_new_file_submit(&mut self, cx: &mut Context<Self>) {
        if self.code_edit_leave_blocked("creating a new file", cx) {
            return;
        }
        let folder = self.code_ui.folder.trim().to_string();
        let root = PathBuf::from(&folder);
        if folder.is_empty() || !root.is_dir() {
            self.code_ui.new_file_note = "Open a project folder first.".into();
            self.toast("Open a project folder first.", pal().rose);
            cx.notify();
            return;
        }
        let raw = self.input_text("codefile").trim().to_string();
        self.code_ui.new_file_note.clear();
        match code::create_file(&root, &raw, "") {
            Ok(snap) => {
                self.set_input_text("codefile", String::new());
                self.code_load_folder(&folder, true);
                self.code_select_file(&snap.path, cx);
                self.code_ui.new_file_note =
                    format!("Created {}. Use EDIT to add text.", snap.path);
                self.toast(format!("Created {}.", one_line(&snap.path, 60)), pal().lime);
            }
            Err(e) => {
                self.code_ui.new_file_note = e.clone();
                self.toast(format!("New file: {}", one_line(&e, 90)), pal().rose);
            }
        }
        cx.notify();
    }

    /// Run a project-wide text search in the loaded folder (FILES tab).
    pub fn code_search_run(&mut self, cx: &mut Context<Self>) {
        let query = self.input_text("codesearch").trim().to_string();
        if query.is_empty() {
            self.code_ui.search_result = None;
            self.toast("Type text to search for.", pal().amber);
            cx.notify();
            return;
        }
        let folder = self.code_ui.loaded_folder.trim().to_string();
        let root = PathBuf::from(&folder);
        if folder.is_empty() || !root.is_dir() {
            self.code_ui.search_result = None;
            self.toast("Open a project folder before searching.", pal().rose);
            cx.notify();
            return;
        }
        self.code_ui.search_result = Some(code::search_tree(
            &root,
            &query,
            code::CODE_MAX_SEARCH_FILES,
            code::CODE_MAX_SEARCH_HITS,
        ));
        cx.notify();
    }

    /// Clear the search text and results, and show the file tree again.
    pub fn code_search_clear(&mut self, cx: &mut Context<Self>) {
        self.set_input_text("codesearch", String::new());
        self.code_ui.search_result = None;
        cx.notify();
    }

    pub fn code_select_diff(&mut self, rel: &str, cx: &mut Context<Self>) {
        let root = PathBuf::from(&self.code_ui.folder);
        if !root.is_dir() {
            return;
        }
        self.code_ui.selected_diff = Some(rel.to_string());
        self.code_ui.diff = Some(code::git_diff(&root, rel));
        cx.notify();
    }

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

    fn code_wt_error(&mut self, msg: &str) {
        self.code_ui.wt_action_error = msg.to_string();
        self.toast(format!("Worktree: {}", one_line(msg, 90)), pal().rose);
    }

    pub fn code_wt_create(&mut self, cx: &mut Context<Self>) {
        self.code_ui.wt_action_error.clear();
        self.code_ui.wt_note.clear();
        self.code_ui.wt_remove_armed = None;
        let folder = self.code_ui.folder.trim().to_string();
        if folder.is_empty() || !Path::new(&folder).is_dir() {
            self.code_wt_error("Open a project folder first.");
            cx.notify();
            return;
        }
        let name = self.input_text("codewt").trim().to_string();
        if !code::valid_worktree_name(&name) {
            self.code_wt_error("Use 1-32 lowercase letters, digits, _ or - in the worktree name.");
            cx.notify();
            return;
        }
        let base = crate::config::buffdeck_home().join("worktrees");
        match code::worktree_create(Path::new(&folder), &name, &base) {
            Ok(wt) => {
                self.set_input_text("codewt", String::new());
                self.code_refresh_worktrees();
                self.code_ui.wt_note = format!(
                    "Created worktree {} on branch {}.",
                    one_line(&wt.path, 100),
                    wt.branch
                );
                self.toast("Worktree created.", pal().lime);
            }
            Err(e) => self.code_wt_error(&e),
        }
        cx.notify();
    }

    pub fn code_wt_remove(&mut self, path: &str, cx: &mut Context<Self>) {
        if self.code_ui.wt_remove_armed.as_deref() != Some(path) {
            self.code_ui.wt_remove_armed = Some(path.to_string());
            self.code_ui.wt_action_error.clear();
            self.code_ui.wt_note.clear();
            self.toast(
                "Click CONFIRM REMOVE to remove this worktree. Dirty worktrees are refused.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        self.code_ui.wt_remove_armed = None;
        self.code_ui.wt_action_error.clear();
        self.code_ui.wt_note.clear();
        let folder = self.code_ui.folder.trim().to_string();
        match code::worktree_remove(Path::new(&folder), path) {
            Ok(()) => {
                self.code_ui.wt_note = format!("Removed worktree {}.", one_line(path, 100));
                self.toast("Worktree removed.", pal().lime);
                self.code_refresh_worktrees();
            }
            Err(e) => self.code_wt_error(&e),
        }
        cx.notify();
    }

    pub fn code_wt_use(&mut self, path: &str, cx: &mut Context<Self>) {
        if path != self.code_ui.loaded_folder
            && self.code_edit_leave_blocked("switching worktree", cx)
        {
            return;
        }
        self.set_input_text("codepath", path.to_string());
        self.code_ui.wt_remove_armed = None;
        if self.code_load_folder(path, false) {
            self.code_ui.wt_action_error.clear();
            self.toast("Switched workspace to worktree.", pal().lime);
        } else {
            self.toast(
                format!("Worktree folder not found: {}", one_line(path, 70)),
                pal().rose,
            );
        }
        cx.notify();
    }

    /// Load the MCP server list for the open project folder. Env values are
    /// never read into the UI; only names are shown.
    fn code_refresh_mcp(&mut self) {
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

    fn code_mcp_error(&mut self, msg: &str) {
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

    /// Poll the background command runner and the CODE shell tabs. Returns
    /// true when state changed so the tick loop redraws.
    pub fn code_poll(&mut self, cx: &mut Context<Self>) -> bool {
        let mut dirty = self.code_terminal_tick(cx);
        if self.code_ui.cmd_running {
            let got = match self.code_ui.cmd_done.lock() {
                Ok(mut slot) => slot.take(),
                Err(poisoned) => poisoned.into_inner().take(),
            };
            if let Some(res) = got {
                self.code_ui.cmd_result = Some(res);
                self.code_ui.cmd_running = false;
                dirty = true;
            }
        }
        dirty
    }

    /// Render the CODE workspace screen.
    pub fn render_code(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.code_sync_folder(cx);
        let p = pal();
        let vw = f32::from(window.viewport_size().width);
        let narrow = vw < 900.0;

        let header_right = if narrow {
            None
        } else {
            Some(
                pill(
                    if self.code_ui.git.is_git && !self.code_ui.git.branch.is_empty() {
                        format!("GIT · {}", one_line(&self.code_ui.git.branch, 28))
                    } else {
                        "READ-ONLY FILES + DIFFS".to_string()
                    },
                    p.cyan,
                    0.10,
                    p.cyan,
                )
                .into_any_element(),
            )
        };
        let header = page_header(
            "CODE",
            "Project files, git changes, commands, and parallel worktrees",
            p.cyan,
            header_right,
        );

        let path_bar = if narrow {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .flex_none()
                .px(px(10.))
                .py(px(7.))
                .rounded(px(12.))
                .bg(hx(p.panel))
                .border_1()
                .border_color(hx(p.border))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(icon(IconName::FolderOpen, p.blue, 15.))
                        .child(div().flex_1().min_w(px(0.)).child(self.input_box(
                            "codepath",
                            "/path/to/project",
                            window,
                            cx,
                        ))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(
                            button_base("code-open", "OPEN", p.cyan, true)
                                .on_click(cx.listener(|this, _, _, cx| this.code_open_clicked(cx))),
                        )
                        .child(
                            button_base("code-refresh", "REFRESH", p.cyan, false).on_click(
                                cx.listener(|this, _, _, cx| this.code_refresh_clicked(cx)),
                            ),
                        ),
                )
        } else {
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_none()
                .px(px(10.))
                .py(px(7.))
                .rounded(px(12.))
                .bg(hx(p.panel))
                .border_1()
                .border_color(hx(p.border))
                .child(icon(IconName::FolderOpen, p.blue, 15.))
                .child(div().flex_1().min_w(px(110.)).child(self.input_box(
                    "codepath",
                    "/path/to/project",
                    window,
                    cx,
                )))
                .child(
                    button_base("code-open", "OPEN", p.cyan, true)
                        .on_click(cx.listener(|this, _, _, cx| this.code_open_clicked(cx))),
                )
                .child(
                    button_base("code-refresh", "REFRESH", p.cyan, false)
                        .on_click(cx.listener(|this, _, _, cx| this.code_refresh_clicked(cx))),
                )
        };

        let mut tabs = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .flex_wrap();
        for tab in [
            CodeTab::Files,
            CodeTab::Changes,
            CodeTab::Run,
            CodeTab::Worktrees,
            CodeTab::Mcp,
            CodeTab::Terminal,
            CodeTab::Preview,
        ] {
            let active = self.code_ui.tab == tab;
            let label = match tab {
                CodeTab::Files => {
                    if self.code_ui.files.is_empty() {
                        "FILES".to_string()
                    } else {
                        format!("FILES {}", self.code_ui.files.len())
                    }
                }
                CodeTab::Changes => {
                    if self.code_ui.git.files.is_empty() {
                        "CHANGES".to_string()
                    } else {
                        format!("CHANGES {}", self.code_ui.git.files.len())
                    }
                }
                CodeTab::Run => "RUN".to_string(),
                CodeTab::Worktrees => {
                    if self.code_ui.worktrees.is_empty() {
                        "WORKTREES".to_string()
                    } else {
                        format!("WORKTREES {}", self.code_ui.worktrees.len())
                    }
                }
                CodeTab::Mcp => {
                    if self.code_ui.mcp_servers.is_empty() {
                        "MCP".to_string()
                    } else {
                        format!("MCP {}", self.code_ui.mcp_servers.len())
                    }
                }
                CodeTab::Terminal => "TERMINAL".to_string(),
                CodeTab::Preview => "PREVIEW".to_string(),
            };
            tabs = tabs.child(
                button_base(
                    format!("code-tab-{}", tab.id()),
                    label,
                    if active { p.cyan } else { p.muted },
                    active,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.code_ui.tab = tab;
                    this.code_ui.wt_remove_armed = None;
                    this.code_ui.mcp_remove_armed = None;
                    this.code_ui.mcp_add_armed = None;
                    if tab == CodeTab::Mcp {
                        this.code_refresh_mcp();
                    }
                    if tab == CodeTab::Terminal {
                        this.code_term_open(window, cx);
                    } else if this.code_term_focus.is_focused(window) {
                        window.focus(&this.focus_root, cx);
                    }
                    if tab == CodeTab::Preview {
                        this.code_preview_refresh_candidates();
                    }
                    cx.notify();
                })),
            );
        }
        if self.code_ui.git.is_git && !self.code_ui.git.branch.is_empty() {
            tabs = tabs.child(div().flex_1().min_w(px(8.)).when(!narrow, |el| {
                el.child(
                    pill(
                        format!("BRANCH {}", one_line(&self.code_ui.git.branch, 36)),
                        p.violet,
                        0.10,
                        p.violet,
                    )
                    .into_any_element(),
                )
            }));
        }

        let body = match self.code_ui.tab {
            CodeTab::Files => self.render_code_files(window, cx, narrow),
            CodeTab::Changes => self.render_code_changes(cx, narrow),
            CodeTab::Run => self.render_code_run(window, cx),
            CodeTab::Worktrees => self.render_code_worktrees(window, cx),
            CodeTab::Mcp => self.render_code_mcp(window, cx),
            CodeTab::Terminal => self.render_code_terminal(window, cx),
            CodeTab::Preview => self.render_code_preview(window, cx, narrow),
        };

        div()
            .id("code-screen")
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .px(px(PAGE_PAD_X))
            .py(px(PAGE_PAD_Y))
            .child(header)
            .child(path_bar)
            .child(tabs)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(body),
            )
            .into_any_element()
    }

    fn render_code_files(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        narrow: bool,
    ) -> AnyElement {
        let p = pal();
        let ui = &self.code_ui;
        if ui.loaded_folder.is_empty() {
            return no_folder(&p);
        }

        let has_clear =
            ui.search_result.is_some() || !self.input_text("codesearch").trim().is_empty();
        let mut search_row = div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .flex_none()
            .px(px(8.))
            .py(px(6.))
            .border_b_1()
            .border_color(hx(p.border))
            .child(div().flex_1().min_w(px(60.)).child(self.input_box(
                "codesearch",
                "Search text…",
                window,
                cx,
            )))
            .child(
                button_base("code-search-go", "SEARCH", p.cyan, true)
                    .on_click(cx.listener(|this, _, _, cx| this.code_search_run(cx))),
            );
        if has_clear {
            search_row = search_row.child(
                button_base("code-search-clear", "CLEAR", p.muted, false)
                    .on_click(cx.listener(|this, _, _, cx| this.code_search_clear(cx))),
            );
        }

        let mut list = div()
            .id("code-file-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_0p5()
            .p(px(6.));
        if let Some(res) = &ui.search_result {
            let mut head = div()
                .flex()
                .items_center()
                .gap_1()
                .flex_wrap()
                .w_full()
                .px(px(2.))
                .pb(px(2.))
                .child(mono(
                    format!("{} hits in {} files", res.total_hits, res.files.len()),
                    10.5,
                    p.text_soft,
                ));
            if res.truncated {
                head = head.child(pill("CAPPED", p.amber, 0.12, p.amber));
            }
            list = list.child(head);
            if !res.error.is_empty() {
                list = list.child(empty_state("SEARCH FAILED", &res.error, p.rose));
            } else if res.files.is_empty() {
                list = list.child(empty_state(
                    "NO MATCHES",
                    &format!("No matches for “{}”.", one_line(&res.query, 60)),
                    p.amber,
                ));
            } else {
                for (i, file) in res.files.iter().enumerate() {
                    let path = file.path.clone();
                    let selected = ui.selected_file.as_deref() == Some(file.path.as_str());
                    let mut block = div()
                        .id(format!("code-search-file-{}", i))
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .w_full()
                        .min_w_0()
                        .px(px(6.))
                        .py(px(5.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .when(selected, |el| {
                            el.bg(hxa(p.cyan, 0.14))
                                .border_1()
                                .border_color(hxa(p.cyan, 0.35))
                        })
                        .when(!selected, |el| el.hover(|s| s.bg(hxa(p.text, 0.06))))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.code_select_file(&path, cx)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .w_full()
                                .min_w(px(0.))
                                .child(icon(
                                    IconName::FileText,
                                    if selected { p.cyan } else { p.muted },
                                    12.,
                                ))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.5))
                                        .text_color(hx(if selected { p.text } else { p.text_soft }))
                                        .truncate()
                                        .child(file.path.clone()),
                                )
                                .child(pill(
                                    format!(
                                        "{} HIT{}",
                                        file.hit_count,
                                        if file.hit_count == 1 { "" } else { "S" }
                                    ),
                                    p.cyan,
                                    0.10,
                                    p.cyan,
                                )),
                        );
                    const SHOWN_HITS: usize = 6;
                    for hit in file.hits.iter().take(SHOWN_HITS) {
                        block = block.child(
                            div()
                                .flex()
                                .items_start()
                                .gap_2()
                                .w_full()
                                .min_w(px(0.))
                                .child(
                                    div()
                                        .w(px(26.))
                                        .flex_none()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .text_color(hx(p.faint))
                                        .child(format!("{}", hit.line)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .text_color(hx(p.text_soft))
                                        .truncate()
                                        .child(hit.text.clone()),
                                ),
                        );
                    }
                    let more = file.more_hits() + file.hits.len().saturating_sub(SHOWN_HITS);
                    if more > 0 {
                        block = block.child(div().pl(px(34.)).child(hint_line(&format!(
                            "+{} more matching line{}",
                            more,
                            if more == 1 { "" } else { "s" }
                        ))));
                    }
                    list = list.child(block);
                }
                if res.truncated {
                    list = list.child(
                        div()
                            .pt(px(4.))
                            .child(hint_line("Results are capped. Use a narrower search text.")),
                    );
                }
            }
        } else if !ui.files_error.is_empty() && ui.files.is_empty() {
            list = list.child(empty_state("CANNOT READ FOLDER", &ui.files_error, p.rose));
        } else if ui.files.is_empty() {
            list = list.child(empty_state(
                "EMPTY FOLDER",
                "No files found. Build and cache folders are skipped.",
                p.cyan,
            ));
        } else {
            for (i, entry) in ui.files.iter().enumerate() {
                let indent = f32::from(entry.depth) * 12.0;
                if entry.is_dir {
                    list = list.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .w_full()
                            .min_w_0()
                            .pl(px(indent))
                            .pr(px(6.))
                            .py(px(3.))
                            .child(icon(IconName::FolderOpen, p.amber, 12.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(10.5))
                                    .text_color(hx(p.text_soft))
                                    .truncate()
                                    .child(entry.name.clone()),
                            ),
                    );
                } else {
                    let selected = ui.selected_file.as_deref() == Some(entry.path.as_str());
                    let path = entry.path.clone();
                    let mut row = div()
                        .id(format!("code-file-{}", i))
                        .flex()
                        .items_center()
                        .gap_1()
                        .w_full()
                        .min_w_0()
                        .pl(px(indent))
                        .pr(px(6.))
                        .py(px(3.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .when(selected, |el| {
                            el.bg(hxa(p.cyan, 0.14))
                                .border_1()
                                .border_color(hxa(p.cyan, 0.35))
                        })
                        .when(!selected, |el| el.hover(|s| s.bg(hxa(p.text, 0.06))))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.code_select_file(&path, cx)),
                        )
                        .child(icon(
                            IconName::FileText,
                            if selected { p.cyan } else { p.muted },
                            12.,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .text_size(px(10.5))
                                .text_color(hx(if selected { p.text } else { p.text_soft }))
                                .truncate()
                                .child(entry.name.clone()),
                        );
                    if selected {
                        row =
                            row.child(div().w(px(2.)).h(px(10.)).rounded(px(999.)).bg(hx(p.cyan)));
                    }
                    list = list.child(row);
                }
            }
        }

        let list_header_right = Some(
            if let Some(res) = &ui.search_result {
                pill(format!("{} HITS", res.total_hits), p.cyan, 0.10, p.cyan)
            } else {
                pill(format!("{} ITEMS", ui.files.len()), p.muted, 0.08, p.muted)
            }
            .into_any_element(),
        );
        let mut new_file_row = div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .flex_none()
            .px(px(8.))
            .py(px(4.))
            .border_b_1()
            .border_color(hx(p.border))
            .child(div().flex_1().min_w(px(60.)).child(self.input_box(
                "codefile",
                "New file, e.g. notes/todo.md",
                window,
                cx,
            )))
            .child(
                button_base("code-new-file", "NEW FILE", p.cyan, false)
                    .on_click(cx.listener(|this, _, _, cx| this.code_new_file_submit(cx))),
            );
        if !ui.new_file_note.is_empty() {
            new_file_row =
                new_file_row.child(pill(one_line(&ui.new_file_note, 28), p.rose, 0.10, p.rose));
        }
        let list_pane = pane_shell(&p)
            .child(pane_title("PROJECT FILES", p.cyan, list_header_right))
            .child(search_row)
            .child(new_file_row)
            .child(list)
            .when(narrow, |el| el.w_full().flex_none().h(px(185.)))
            .when(!narrow, |el| el.w(px(300.)).flex_none().h_full());

        let mut preview_header = div()
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .child(dot(p.cyan, false))
            .child(section_label("FILE PREVIEW", p.text_soft));
        if let Some(sel) = &ui.selected_file {
            preview_header = preview_header
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .truncate()
                        .child(sel.clone()),
                )
                .when_some(ui.preview.as_ref(), |el, pv| {
                    let mut el = el;
                    if ui.edit.is_none()
                        && !pv.binary
                        && !pv.truncated
                        && pv.error.is_empty()
                        && pv.lines > 0
                    {
                        el = el.child(
                            button_base("code-edit-start", "EDIT", p.cyan, true).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.code_edit_start(window, cx);
                                }),
                            ),
                        );
                    }
                    if !pv.binary
                        && !pv.truncated
                        && pv.error.is_empty()
                        && !pv.text.is_empty()
                        && pv.text.chars().count() < 11000
                    {
                        el = el.child(
                            button_base("studio-attach", "Add to draft", p.cyan, false).on_click(
                                cx.listener(|this, _, window, cx| {
                                    if let Some(pv) = &this.code_ui.preview {
                                        let text = format!(
                                            "{}\nFile: {}\n{}",
                                            this.input_text("studio"),
                                            pv.path,
                                            pv.text
                                        );
                                        this.set_input_text("studio", text);
                                        this.nav = crate::app::Nav::Workbench;
                                        this.wb_ui.active_slot = None;
                                        this.wb_set_view(
                                            crate::workbench::WbView::Chat,
                                            window,
                                            cx,
                                        );
                                        this.focus_input("studio", window, cx);
                                        this.toast(
                                            "Added to draft. Check for secrets before sending.",
                                            pal().amber,
                                        );
                                        cx.notify();
                                    }
                                }),
                            ),
                        );
                    }
                    if pv.lines > 0 {
                        el = el.child(pill(format!("{} LINES", pv.lines), p.muted, 0.08, p.muted));
                    }
                    if pv.truncated {
                        el = el.child(pill("TRUNCATED", p.amber, 0.12, p.amber));
                    }
                    if pv.binary {
                        el = el.child(pill("BINARY", p.amber, 0.12, p.amber));
                    }
                    el
                });
        }

        let mut preview_body = div()
            .id("code-preview-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(px(8.));
        if let Some(snap) = &ui.edit {
            let dirty = self.input_text("codeedit") != snap.text;
            let mut head = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_wrap()
                .pb(px(4.))
                .child(section_label("EDITING FILE", p.cyan))
                .child(mono(snap.path.clone(), 10., p.muted))
                .child(pill(
                    format!("{} CHARS", self.input_text("codeedit").chars().count()),
                    p.muted,
                    0.08,
                    p.muted,
                ));
            if dirty {
                head = head.child(pill("UNSAVED", p.amber, 0.14, p.amber));
            }
            preview_body = preview_body.child(head);
            preview_body = preview_body.child(self.multi_input_box(
                "codeedit",
                "Type the file text here…",
                window,
                cx,
            ));
            preview_body = preview_body.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .flex_wrap()
                    .pt(px(6.))
                    .child(
                        button_base("code-edit-save", "SAVE", p.lime, true)
                            .on_click(cx.listener(|this, _, _, cx| this.code_edit_save(cx))),
                    )
                    .child(
                        button_base("code-edit-cancel", "CANCEL", p.muted, false)
                            .on_click(cx.listener(|this, _, _, cx| this.code_edit_cancel(cx))),
                    )
                    .child(
                        button_base("code-edit-reload", "RELOAD DISK", p.cyan, false)
                            .on_click(cx.listener(|this, _, _, cx| this.code_edit_reload(cx))),
                    ),
            );
            if !ui.edit_error.is_empty() {
                preview_body = preview_body.child(
                    div()
                        .w_full()
                        .pt(px(4.))
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.rose))
                        .whitespace_normal()
                        .child(format!("SAVE REFUSED: {}", one_line(&ui.edit_error, 180))),
                );
            }
            if !ui.edit_note.is_empty() {
                preview_body = preview_body.child(
                    div()
                        .w_full()
                        .pt(px(2.))
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.lime))
                        .whitespace_normal()
                        .child(ui.edit_note.clone()),
                );
            }
            preview_body = preview_body.child(div().w_full().pt(px(4.)).child(hint_line(
                "Enter adds a line break. SAVE writes only when the file on disk still matches what you opened; if it changed outside BuffDeck, use RELOAD DISK first. Binary and files over 200 KB stay read-only.",
            )));
        } else if let Some(pv) = &ui.preview {
            if !pv.error.is_empty() && pv.text.is_empty() {
                preview_body =
                    preview_body.child(empty_state("CANNOT READ FILE", &pv.error, p.rose));
            } else if pv.binary {
                preview_body = preview_body.child(empty_state(
                    "BINARY FILE",
                    "This file is not text, so BuffDeck does not show a preview.",
                    p.amber,
                ));
            } else {
                let lines: Vec<&str> = pv.text.lines().collect();
                if lines.is_empty() {
                    preview_body = preview_body.child(hint_line("(empty file)"));
                }
                const MAX_PREVIEW_LINES: usize = 600;
                for (idx, line) in lines.iter().take(MAX_PREVIEW_LINES).enumerate() {
                    preview_body = preview_body.child(
                        div()
                            .flex()
                            .items_start()
                            .gap_2()
                            .w_full()
                            .min_w_0()
                            .child(
                                div()
                                    .w(px(38.))
                                    .flex_none()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.faint))
                                    .child(format!("{}", idx + 1)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .line_height(px(14.))
                                    .text_color(hx(p.text))
                                    .whitespace_normal()
                                    .child(wrap_leading(line)),
                            ),
                    );
                }
                if lines.len() > MAX_PREVIEW_LINES || pv.truncated {
                    preview_body = preview_body.child(div().pt(px(6.)).child(hint_line(&format!(
                        "Showing {} of {} lines. {}",
                        lines.len().min(MAX_PREVIEW_LINES),
                        pv.lines.max(lines.len()),
                        if pv.truncated {
                            "The file is larger than the 200 KB preview limit."
                        } else {
                            "Open the file in an editor for the full text."
                        }
                    ))));
                }
            }
        } else if ui.selected_file.is_some() {
            preview_body = preview_body.child(empty_state(
                "LOADING PREVIEW…",
                "Reading the selected file.",
                p.cyan,
            ));
        } else {
            preview_body = preview_body.child(empty_state(
                "SELECT A FILE",
                "Choose a file on the left to read or edit it here. Use EDIT for safe save, or NEW FILE to create a text file.",
                p.cyan,
            ));
        }

        let preview_pane = pane_shell(&p)
            .child(
                div()
                    .flex_none()
                    .px(px(10.))
                    .py(px(7.))
                    .border_b_1()
                    .border_color(hx(p.border))
                    .child(preview_header),
            )
            .child(preview_body)
            .when(narrow, |el| el.w_full().flex_1().min_h(px(140.)))
            .when(!narrow, |el| el.flex_1().h_full());

        let panes = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .gap_2()
            .when(narrow, |el| el.flex_col())
            .child(list_pane)
            .child(preview_pane);
        let mut body = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(panes);
        let saved_templates = crate::goal_templates::list();
        if !saved_templates.is_empty() {
            let mut tpl_row = div()
                .flex()
                .items_center()
                .gap_1()
                .w_full()
                .flex_none()
                .flex_wrap()
                .px(px(10.))
                .py(px(6.))
                .rounded(px(10.))
                .bg(hx(p.panel))
                .border_1()
                .border_color(hx(p.border))
                .child(section_label("GOAL TEMPLATES", p.muted));
            for tpl in &saved_templates {
                let id = tpl.id.clone();
                let label = format!(
                    "USE {} ({})",
                    one_line(&tpl.name, 24).to_uppercase(),
                    tpl.tasks.len()
                );
                tpl_row = tpl_row.child(
                    button_base(format!("code-goal-tpl-{}", tpl.id), label, p.cyan, false)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.code_goal_template_use(&id, cx)),
                        ),
                );
            }
            tpl_row = tpl_row.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(
                        "Starts a build in this folder with a plan task and the template tasks.",
                    ),
            );
            body = body.child(tpl_row);
        }
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(body)
            .child(hint_line(
                "EDIT saves safely and refuses if the file changed on disk; NEW FILE creates inside this folder only. Hidden build folders (.git, node_modules, target, dist) are skipped. Binary files and files over 200 KB stay read-only.",
            ))
            .into_any_element()
    }

    fn render_code_changes(&self, cx: &mut Context<Self>, narrow: bool) -> AnyElement {
        let p = pal();
        let ui = &self.code_ui;
        if ui.loaded_folder.is_empty() {
            return no_folder(&p);
        }

        let mut list = div()
            .id("code-change-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .p(px(6.));
        if !ui.git.is_git {
            list = list.child(empty_state(
                "NOT A GIT REPOSITORY",
                if ui.git.error.is_empty() {
                    "Open a folder inside a git repository to see changes and diffs."
                } else {
                    &ui.git.error
                },
                p.amber,
            ));
        } else if ui.git.files.is_empty() {
            list = list.child(empty_state(
                "WORKING TREE CLEAN",
                "No uncommitted changes in this project.",
                p.lime,
            ));
        } else {
            for (i, gf) in ui.git.files.iter().enumerate() {
                let selected = ui.selected_diff.as_deref() == Some(gf.path.as_str());
                let path = gf.path.clone();
                let row = div()
                    .id(format!("code-change-{}", i))
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .min_w_0()
                    .px(px(7.))
                    .py(px(4.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .when(selected, |el| {
                        el.bg(hxa(p.cyan, 0.14))
                            .border_1()
                            .border_color(hxa(p.cyan, 0.35))
                    })
                    .when(!selected, |el| el.hover(|s| s.bg(hxa(p.text, 0.06))))
                    .on_click(cx.listener(move |this, _, _, cx| this.code_select_diff(&path, cx)))
                    .child(git_badge(gf, &p))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(if selected { p.text } else { p.text_soft }))
                            .truncate()
                            .child(gf.path.clone()),
                    );
                list = list.child(row);
            }
        }

        let list_header_right = if ui.git.is_git {
            Some(
                pill(
                    format!(
                        "{}{} CHANGED",
                        ui.git.files.len(),
                        if ui.git.truncated { "+" } else { "" }
                    ),
                    if ui.git.files.is_empty() {
                        p.lime
                    } else {
                        p.amber
                    },
                    0.10,
                    if ui.git.files.is_empty() {
                        p.lime
                    } else {
                        p.amber
                    },
                )
                .into_any_element(),
            )
        } else {
            None
        };
        let list_pane = pane_shell(&p)
            .child(pane_title("CHANGES", p.amber, list_header_right))
            .child(list)
            .when(narrow, |el| el.w_full().flex_none().h(px(165.)))
            .when(!narrow, |el| el.w(px(300.)).flex_none().h_full());

        let mut diff_header = div()
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .flex_wrap()
            .child(dot(p.violet, false))
            .child(section_label("DIFF", p.text_soft));
        if let Some(d) = &ui.diff {
            diff_header = diff_header.child(
                div()
                    .flex_1()
                    .min_w(px(80.))
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .truncate()
                    .child(d.path.clone()),
            );
            if d.error.is_empty() {
                diff_header = diff_header
                    .child(pill(format!("+{}", d.added), p.lime, 0.12, p.lime))
                    .child(pill(format!("-{}", d.removed), p.rose, 0.12, p.rose));
            }
            if d.truncated {
                diff_header = diff_header.child(pill("TRUNCATED", p.amber, 0.12, p.amber));
            }
        } else if let Some(sel) = &ui.selected_diff {
            diff_header = diff_header.child(
                div()
                    .flex_1()
                    .min_w(px(80.))
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .truncate()
                    .child(sel.clone()),
            );
        }

        let mut diff_body = div()
            .id("code-diff-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(px(8.));
        if !ui.git.is_git {
            diff_body = diff_body.child(empty_state(
                "NO DIFF",
                "Changes and diffs appear for folders inside a git repository.",
                p.amber,
            ));
        } else if let Some(d) = &ui.diff {
            if !d.error.is_empty() {
                diff_body = diff_body.child(empty_state("DIFF ERROR", &d.error, p.rose));
            } else if d.text.trim().is_empty() {
                diff_body = diff_body.child(empty_state(
                    "NO DIFF",
                    "This file has no working-tree diff to show.",
                    p.muted,
                ));
            } else {
                let lines: Vec<&str> = d.text.lines().collect();
                const MAX_DIFF_LINES: usize = 800;
                for line in lines.iter().take(MAX_DIFF_LINES) {
                    let (color, bg) = if line.starts_with("+++")
                        || line.starts_with("---")
                        || line.starts_with("diff --git")
                        || line.starts_with("index ")
                        || line.starts_with("new file")
                        || line.starts_with("deleted file")
                    {
                        (p.muted, None)
                    } else if line.starts_with("@@") {
                        (p.cyan, Some(hxa(p.cyan, 0.07)))
                    } else if line.starts_with('+') {
                        (p.lime, Some(hxa(p.lime, 0.08)))
                    } else if line.starts_with('-') {
                        (p.rose, Some(hxa(p.rose, 0.08)))
                    } else {
                        (p.text_soft, None)
                    };
                    let mut row = div()
                        .w_full()
                        .min_w_0()
                        .px(px(4.))
                        .py(px(1.))
                        .rounded(px(4.))
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .line_height(px(14.))
                        .text_color(hx(color))
                        .whitespace_normal()
                        .child(wrap_diff_line(line));
                    if let Some(bg) = bg {
                        row = row.bg(bg);
                    }
                    diff_body = diff_body.child(row);
                }
                if lines.len() > MAX_DIFF_LINES || d.truncated {
                    diff_body = diff_body.child(div().pt(px(6.)).child(hint_line(&format!(
                        "Showing {} of {} diff lines. {}",
                        lines.len().min(MAX_DIFF_LINES),
                        lines.len(),
                        if d.truncated {
                            "The diff is larger than the 120 KB preview limit."
                        } else {
                            "Use git diff in a terminal for the full patch."
                        }
                    ))));
                }
            }
        } else if ui.selected_diff.is_some() {
            diff_body = diff_body.child(empty_state(
                "LOADING DIFF…",
                "Reading the selected file diff.",
                p.violet,
            ));
        } else {
            diff_body = diff_body.child(empty_state(
                "SELECT A CHANGED FILE",
                "Choose a file on the left to see its diff. This view is read-only.",
                p.violet,
            ));
        }

        let diff_pane = pane_shell(&p)
            .child(
                div()
                    .flex_none()
                    .px(px(10.))
                    .py(px(7.))
                    .border_b_1()
                    .border_color(hx(p.border))
                    .child(diff_header),
            )
            .child(diff_body)
            .when(narrow, |el| el.w_full().flex_1().min_h(px(140.)))
            .when(!narrow, |el| el.flex_1().h_full());

        let body = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .gap_2()
            .when(narrow, |el| el.flex_col())
            .child(list_pane)
            .child(diff_pane);
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(body)
            .child(hint_line(
                "Read-only diff view. BuffDeck never commits, pushes, resets, or discards changes from CODE.",
            ))
            .into_any_element()
    }

    fn render_code_run(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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

    fn render_code_worktrees(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let ui = &self.code_ui;
        if ui.loaded_folder.is_empty() {
            return no_folder(&p);
        }
        let base = crate::config::buffdeck_home().join("worktrees");
        let has_folder = !ui.folder.trim().is_empty() && Path::new(ui.folder.trim()).is_dir();
        let create_row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_wrap()
            .flex_none()
            .child(div().flex_1().min_w(px(130.)).child(self.input_box(
                "codewt",
                "new-worktree-name",
                window,
                cx,
            )))
            .child(
                button_base("code-wt-new", "NEW WORKTREE", p.violet, true)
                    .on_click(cx.listener(|this, _, _, cx| this.code_wt_create(cx))),
            );

        let mut notes = div().flex().flex_col().gap_1().w_full().flex_none();
        if !ui.wt_action_error.is_empty() {
            notes = notes.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.rose))
                    .whitespace_normal()
                    .child(format!("WORKTREE ERROR: {}", ui.wt_action_error)),
            );
        }
        if !ui.wt_note.is_empty() {
            notes = notes.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.lime))
                    .whitespace_normal()
                    .child(ui.wt_note.clone()),
            );
        }

        let mut list = div()
            .id("code-worktree-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(8.));
        if ui.worktrees.is_empty() {
            list = list.child(empty_state(
                "NO WORKTREES YET",
                if ui.worktrees_error.is_empty() {
                    "Create a worktree above to give another chat or agent its own folder and branch."
                } else {
                    &ui.worktrees_error
                },
                if ui.worktrees_error.is_empty() {
                    p.violet
                } else {
                    p.amber
                },
            ));
        } else {
            for (i, wt) in ui.worktrees.iter().enumerate() {
                let can_remove = !wt.main && !wt.current;
                let armed = ui.wt_remove_armed.as_deref() == Some(wt.path.as_str());
                let mut badges = div().flex().items_center().gap_1().flex_wrap();
                if wt.main {
                    badges = badges.child(pill("MAIN", p.violet, 0.12, p.violet));
                }
                if wt.current {
                    badges = badges.child(pill("CURRENT", p.cyan, 0.12, p.cyan));
                }
                if wt.detached {
                    badges = badges.child(pill("DETACHED", p.amber, 0.12, p.amber));
                }
                let mut actions = div().flex().items_center().gap_2().flex_wrap();
                if !path_within(&ui.folder, &wt.path) {
                    let path_use = wt.path.clone();
                    actions = actions.child(
                        button_base(format!("code-wt-use-{}", i), "USE", p.cyan, false).on_click(
                            cx.listener(move |this, _, _, cx| this.code_wt_use(&path_use, cx)),
                        ),
                    );
                }
                if can_remove {
                    let path_rm = wt.path.clone();
                    actions = actions.child(
                        button_base(
                            format!("code-wt-rm-{}", i),
                            if armed { "CONFIRM REMOVE" } else { "REMOVE" },
                            p.rose,
                            armed,
                        )
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.code_wt_remove(&path_rm, cx)),
                        ),
                    );
                }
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
                    .border_color(if wt.current {
                        hxa(p.cyan, 0.40)
                    } else if armed {
                        hxa(p.rose, 0.55)
                    } else {
                        hxa(p.border, 0.8)
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .child(icon(
                                IconName::FolderOpen,
                                if wt.current { p.cyan } else { p.violet },
                                13.,
                            ))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(11.))
                                    .text_color(hx(p.text))
                                    .truncate()
                                    .child(one_line(&wt.branch, 48)),
                            )
                            .child(badges),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .child(wt.path.clone()),
                    );
                if wt.head.len() >= 7 && !wt.head.is_empty() {
                    card = card.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.muted))
                            .child(format!("HEAD {}", &wt.head[..wt.head.len().min(10)])),
                    );
                }
                if armed {
                    card = card.child(hint_line(
                        "Press CONFIRM REMOVE to remove this worktree. Dirty worktrees are refused; nothing is forced.",
                    ));
                }
                if wt.current && path_within(&ui.folder, &wt.path) {
                    card = card.child(hint_line("This worktree is the folder open in CODE."));
                }
                list = list.child(card.child(actions));
            }
        }

        let list_pane = pane_shell(&p)
            .flex_1()
            .w_full()
            .child(pane_title(
                "PARALLEL WORKTREES",
                p.violet,
                Some(
                    pill(
                        format!("{} WORKTREES", ui.worktrees.len()),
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
            .child(create_row)
            .child(hint_line(&format!(
                "New worktrees go under {} on a new buffdeck/<name> branch. Removes are never forced. {}",
                base.display(),
                if has_folder {
                    "Use a worktree to run another chat or task in its own folder."
                } else {
                    "Open a project folder first."
                }
            )))
            .child(notes)
            .child(list_pane)
            .into_any_element()
    }

    fn render_code_mcp(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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

    /// Drop PREVIEW state and target input (does not touch the project).
    fn code_preview_reset(&mut self) {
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

    fn render_code_preview(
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
