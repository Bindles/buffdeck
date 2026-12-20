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

mod editor;
mod files;
mod mcp;
mod preview;
mod render;
mod run;
mod worktrees;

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
}
