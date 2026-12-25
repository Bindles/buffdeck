//! ProjMap - a light GPUI app for the simple project system:
//! one folder = one project = one git repo, with a local map file in the root.
//! Human first: projects are cards with plain words, not a file tree.

mod projects;
mod stats;

use gpui::prelude::*;
use gpui::*;
use gpui_platform::application;
use projects::{
    FreebuffProject, Registry, ensure_structure, freebuff_lock, freebuff_projects,
    freebuff_state_path, make_first_commit, strip_freebuff_lock,
};
use stats::{
    LangSlice, ProjectStats, empty_project_stats, fun_line, human_bytes, human_count, lang_color,
    measure_dirs_many, merge_languages, now_secs, project_stats, project_stats_many, rank_color,
    relative_time,
};
use std::collections::HashMap;
use std::path::Path;
#[cfg(not(windows))]
use std::process::{Command, Stdio};

const BG: u32 = 0x11131a;
const SIDEBAR: u32 = 0x181b24;
const CARD: u32 = 0x1f2330;
const CARD_HI: u32 = 0x252b3c;
const HOVER: u32 = 0x262b3a;
const BORDER: u32 = 0x2c3140;
const TEXT: u32 = 0xe6e6e6;
const DIM: u32 = 0x8b93a7;
const ACCENT: u32 = 0x5cc8c8;
const ACCENT_HOVER: u32 = 0x7fdada;
const SELECTED: u32 = 0x22383d;
const GREEN: u32 = 0x7bd88f;
const YELLOW: u32 = 0xf2c14e;
const ORANGE: u32 = 0xe8833a;
const PURPLE: u32 = 0xb48ef0;
const PINK: u32 = 0xf06292;
const RED: u32 = 0xe06c75;
#[cfg(not(windows))]
const UI_FONT: &str = "Adwaita Sans";
#[cfg(not(windows))]
const MONO_FONT: &str = "Adwaita Mono";
#[cfg(windows)]
const UI_FONT: &str = "Segoe UI";
#[cfg(windows)]
const MONO_FONT: &str = "Cascadia Mono";
const DAY: u64 = 86_400;

#[derive(Clone, Copy, PartialEq)]
enum SortMode {
    Name,
    Health,
    Recent,
}

impl SortMode {
    fn label(self) -> &'static str {
        match self {
            SortMode::Name => "Name",
            SortMode::Health => "Health",
            SortMode::Recent => "Recent",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum ViewKind {
    All,
    NeedsHelp,
    OnRoll,
    Resting,
}

impl ViewKind {
    fn label(self) -> &'static str {
        match self {
            ViewKind::All => "All projects",
            ViewKind::NeedsHelp => "Needs a hand",
            ViewKind::OnRoll => "On a roll",
            ViewKind::Resting => "Resting",
        }
    }
    fn color(self) -> u32 {
        match self {
            ViewKind::All => ACCENT,
            ViewKind::NeedsHelp => YELLOW,
            ViewKind::OnRoll => GREEN,
            ViewKind::Resting => DIM,
        }
    }
    fn empty_line(self) -> &'static str {
        match self {
            ViewKind::All => "No projects yet. Make the first one!",
            ViewKind::NeedsHelp => "Nothing needs a hand. All clear!",
            ViewKind::OnRoll => "Nobody is on a roll yet. One commit lights this up.",
            ViewKind::Resting => "No resting projects. Everything is moving.",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MainTab {
    Projects,
    Freebuff,
}

impl MainTab {
    fn label(self) -> &'static str {
        match self {
            MainTab::Projects => "Projects",
            MainTab::Freebuff => "Freebuff",
        }
    }

    fn shows_projects(self) -> bool {
        self == MainTab::Projects
    }

    fn shows_freebuff(self) -> bool {
        self == MainTab::Freebuff
    }
}

fn freebuff_empty_line() -> &'static str {
    "No Freebuff Desktop projects found. Check the state.json path or press Ctrl+R to refresh this read-only list."
}

const PALETTE_ROWS: usize = 7;

/// Visible row window for the quick jump list; the selected row stays in view.
fn palette_window(len: usize, selected: usize, rows: usize) -> std::ops::Range<usize> {
    if len == 0 || rows == 0 {
        return 0..0;
    }
    let rows = rows.min(len);
    let selected = clamp_palette_index(len, selected);
    let start = if selected >= rows {
        selected + 1 - rows
    } else {
        0
    };
    let start = start.min(len - rows);
    start..start + rows
}

fn clamp_palette_index(len: usize, idx: usize) -> usize {
    if len == 0 { 0 } else { idx.min(len - 1) }
}

fn palette_position_label(len: usize, selected: usize, rows: usize) -> String {
    let window = palette_window(len, selected, rows);
    if window.is_empty() {
        "no matches".to_string()
    } else {
        format!("{}-{} of {}", window.start + 1, window.end, len)
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
struct RemoveConfirm {
    path: Option<String>,
    name: String,
}

impl RemoveConfirm {
    fn arm(&mut self, path: &str, name: &str) -> String {
        self.path = Some(path.to_string());
        self.name = name.to_string();
        self.message()
    }

    fn message(&self) -> String {
        if self.path.is_some() {
            format!(
                "Remove {} from the map? Its folder and files on disk stay untouched.",
                self.name
            )
        } else {
            String::new()
        }
    }

    fn cancel(&mut self) {
        self.path = None;
        self.name.clear();
    }

    #[cfg(test)]
    fn take(&mut self) -> Option<(String, String)> {
        self.path.take().map(|path| {
            let name = std::mem::take(&mut self.name);
            (path, name)
        })
    }
}

#[cfg(windows)]
mod win {
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    /// Run `cmd.exe /C ...` with pre-built args from `cmd_start_args` or
    /// `cmd_terminal_args`. Each token is a separate arg, so Windows quotes
    /// paths with spaces (a hand-built string with quotes breaks inside
    /// `cmd.exe /C`). The helper runs without a console window.
    pub fn cmd(args: &[String], cwd: Option<&str>) -> std::io::Result<Child> {
        let mut c = Command::new("cmd.exe");
        c.args(args);
        if let Some(dir) = cwd {
            c.current_dir(dir);
        }
        c.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        c.creation_flags(CREATE_NO_WINDOW);
        c.spawn()
    }

    /// Open a folder or URL with `explorer.exe`, minimized and without focus.
    pub fn open(target: &str) -> std::io::Result<Child> {
        start_minimized("explorer.exe", &[super::explorer_arg(target)], None)
    }

    /// Start a program minimized (background) through a hidden PowerShell.
    pub fn start_minimized(
        program: &str,
        args: &[String],
        cwd: Option<&str>,
    ) -> std::io::Result<Child> {
        let quote = |s: &str| s.replace('\'', "''");
        let mut script = format!(
            "Start-Process -FilePath '{}' -WindowStyle Minimized",
            quote(program)
        );
        if !args.is_empty() {
            let list: Vec<String> = args.iter().map(|a| format!("'{}'", quote(a))).collect();
            script.push_str(&format!(" -ArgumentList @({})", list.join(",")));
        }
        if let Some(dir) = cwd {
            script.push_str(&format!(" -WorkingDirectory '{}'", quote(dir)));
        }
        let mut c = Command::new("powershell.exe");
        c.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
        c.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        c.creation_flags(CREATE_NO_WINDOW);
        c.spawn()
    }
}

/// Arguments for Windows Terminal (`wt.exe`): `-w new` always makes a real
/// new window, `new-tab` opens a tab in `path`, then the optional command.
#[cfg(any(windows, test))]
fn wt_new_window_args(path: &str, command: &[&str]) -> Vec<String> {
    let mut args = vec![
        "-w".to_string(),
        "new".to_string(),
        "new-tab".to_string(),
        "-d".to_string(),
        path.to_string(),
    ];
    args.extend(command.iter().map(|s| s.to_string()));
    args
}

/// "New Freebuff chat": a new terminal window running the Freebuff CLI in the
/// project folder. `cmd.exe /K` resolves the npm `freebuff.cmd` shim and keeps
/// the window open so errors stay readable.
#[cfg(any(windows, test))]
fn wt_chat_args(path: &str) -> Vec<String> {
    wt_new_window_args(path, &["cmd.exe", "/K", "freebuff"])
}

/// "Terminal here": a new terminal window open in the project folder.
#[cfg(any(windows, test))]
fn wt_terminal_args(path: &str) -> Vec<String> {
    wt_new_window_args(path, &[])
}

/// Arguments for `cmd.exe`: `start "" <program> [args...]`.
#[cfg(any(windows, test))]
fn cmd_start_args(program: &str, args: &[&str]) -> Vec<String> {
    let mut v = vec![
        "/C".to_string(),
        "start".to_string(),
        String::new(),
        program.to_string(),
    ];
    v.extend(args.iter().map(|s| s.to_string()));
    v
}

/// "Terminal here" fallback when `wt.exe` is missing:
/// `cmd.exe /C start "" cmd.exe /K cd /d "<path>"`.
#[cfg(any(windows, test))]
fn cmd_terminal_args(path: &str) -> Vec<String> {
    cmd_start_args("cmd.exe", &["/K", "cd", "/d", path])
}

/// Argument for `explorer.exe`: a folder path or an http(s) URL, always
/// quoted so spaces and `&` stay in one shell item. Explorer opens folders
/// in File Explorer and plain URLs (no query string, like the normalised
/// GitHub link) in the default browser.
#[cfg(any(windows, test))]
fn explorer_arg(target: &str) -> String {
    format!("\"{}\"", target.trim())
}

/// The Freebuff list lives only on its own tab, even when desktop entries exist.
fn freebuff_list_shown(tab: MainTab, _desk_len: usize) -> bool {
    tab.shows_freebuff()
}

/// Printable characters accepted in path and query text inputs.
fn accepts_text_input_char(c: char) -> bool {
    !c.is_control()
}

/// Append printable characters up to `max_len` bytes; true when anything changed.
fn push_query_chars(input: &mut String, chars: &str, max_len: usize) -> bool {
    let mut changed = false;
    for c in chars.chars() {
        if accepts_text_input_char(c) && input.len() < max_len {
            input.push(c);
            changed = true;
        }
    }
    changed
}

fn short_path(p: &str) -> String {
    let home = projects::home_dir().to_string_lossy().to_string();
    if p == home {
        return "~".into();
    }
    let prefix = format!("{home}/");
    if let Some(rest) = p.strip_prefix(&prefix) {
        return format!("~/{rest}");
    }
    let prefix = format!("{home}\\");
    if let Some(rest) = p.strip_prefix(&prefix) {
        return format!("~\\{rest}");
    }
    p.to_string()
}

fn needs_hand(s: &ProjectStats) -> bool {
    !s.all_ok || s.dirty
}

fn matches_view(view: ViewKind, s: &ProjectStats) -> bool {
    match view {
        ViewKind::All => true,
        ViewKind::NeedsHelp => needs_hand(s),
        ViewKind::OnRoll => s.recent_commits > 0,
        ViewKind::Resting => !needs_hand(s) && s.recent_commits == 0,
    }
}

/// zoxide-like frecency score: visits plus how recent the last open was.
fn frecent_score(p: &projects::Project, now: u64) -> f64 {
    let age = now.saturating_sub(p.last_opened_unix);
    let recency = if p.last_opened_unix == 0 {
        0.0
    } else if age < 3600 {
        6.0
    } else if age < DAY {
        4.0
    } else if age < 7 * DAY {
        2.0
    } else if age < 30 * DAY {
        0.5
    } else {
        0.0
    };
    p.visits as f64 * 3.0 + recency
}

/// Visible project list for one view, sort mode and name search.
fn visible_projects_for(
    projects: &[projects::Project],
    stats: &HashMap<String, ProjectStats>,
    view: ViewKind,
    sort: SortMode,
    query: &str,
    now: u64,
) -> Vec<projects::Project> {
    let q: Vec<char> = query.trim().to_lowercase().chars().collect();
    let empty = empty_project_stats();
    let mut list: Vec<(projects::Project, String)> = projects
        .iter()
        .filter_map(|p| {
            let st = stats.get(&p.path).unwrap_or(&empty);
            if !matches_view(view, st) {
                return None;
            }
            let lower = p.name.to_lowercase();
            if !q.is_empty()
                && !fuzzy_match_chars(&q, &lower)
                && !fuzzy_match_chars(&q, &p.path.to_lowercase())
            {
                return None;
            }
            Some((p.clone(), lower))
        })
        .collect();
    match sort {
        SortMode::Name => list.sort_by(|a, b| a.1.cmp(&b.1)),
        SortMode::Health => list.sort_by(|a, b| {
            let ha = stats.get(&a.0.path).map(|s| s.health).unwrap_or(0);
            let hb = stats.get(&b.0.path).map(|s| s.health).unwrap_or(0);
            hb.cmp(&ha).then(a.1.cmp(&b.1))
        }),
        SortMode::Recent => list.sort_by(|a, b| {
            let sa = frecent_score(&a.0, now);
            let sb = frecent_score(&b.0, now);
            sb.partial_cmp(&sa)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.1.cmp(&b.1))
        }),
    }
    list.into_iter().map(|(p, _)| p).collect()
}

/// Quick jump results: fuzzy filter on name or path, then frecency order.
fn palette_results_for(
    projects: &[projects::Project],
    palette_query: &str,
    now: u64,
) -> Vec<projects::Project> {
    let q: Vec<char> = palette_query.trim().to_lowercase().chars().collect();
    let mut list: Vec<(projects::Project, String)> = projects
        .iter()
        .filter_map(|p| {
            let name_lower = p.name.to_lowercase();
            if !q.is_empty() {
                let path_lower = p.path.to_lowercase();
                if !fuzzy_match_chars(&q, &name_lower) && !fuzzy_match_chars(&q, &path_lower) {
                    return None;
                }
            }
            Some((p.clone(), name_lower))
        })
        .collect();
    list.sort_by(|a, b| {
        let sa = frecent_score(&a.0, now);
        let sb = frecent_score(&b.0, now);
        sb.partial_cmp(&sa)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.cmp(&b.1))
    });
    list.into_iter().map(|(p, _)| p).collect()
}

fn fuzzy_match_chars(q: &[char], text_lower: &str) -> bool {
    if q.is_empty() {
        return true;
    }
    let mut qi = 0;
    for c in text_lower.chars() {
        if qi < q.len() && c == q[qi] {
            qi += 1;
        }
    }
    qi == q.len()
}

/// Plain words for a project: (headline, color, next step).
fn status_info(s: &ProjectStats) -> (String, u32, String) {
    if !s.is_repo {
        return (
            "No git repo".into(),
            RED,
            "Fix structure to start one.".into(),
        );
    }
    if !s.all_ok {
        return (
            "Needs setup".into(),
            RED,
            "Fix structure to fill the gaps.".into(),
        );
    }
    if s.dirty {
        return (
            "Uncommitted changes".into(),
            YELLOW,
            "Commit your changes to save progress.".into(),
        );
    }
    if s.commits == 0 {
        return ("Just born".into(), ACCENT, "Make your first commit.".into());
    }
    if s.recent_commits > 0 {
        return (
            "Active this week".into(),
            GREEN,
            if s.has_github {
                "Nothing needs you. Keep shipping!".into()
            } else {
                "Connect GitHub when you are ready.".into()
            },
        );
    }
    (
        "Resting".into(),
        DIM,
        "No commits for 14 days. Say hello!".into(),
    )
}

fn label(text: &'static str) -> Div {
    div()
        .text_xs()
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(DIM))
        .child(text)
}

fn count_word(n: u64, word: &str) -> String {
    format!(
        "{} {}{}",
        human_count(n),
        word,
        if n == 1 { "" } else { "s" }
    )
}

fn label_dot(color: u32, text: &'static str) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .child(div().size(px(6.)).rounded_full().bg(rgb(color)))
        .child(label(text))
}

fn action_primary(id: impl Into<ElementId>, text: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .px_3()
        .py_2()
        .rounded_md()
        .bg(rgb(ACCENT))
        .text_color(rgb(BG))
        .text_sm()
        .font_weight(FontWeight::BOLD)
        .cursor_pointer()
        .hover(|s| s.bg(rgb(ACCENT_HOVER)))
        .active(|s| s.opacity(0.82))
        .child(text)
}

fn action_plain(id: impl Into<ElementId>, text: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .px_3()
        .py_2()
        .rounded_md()
        .bg(rgb(CARD))
        .border_1()
        .border_color(rgb(BORDER))
        .text_color(rgb(TEXT))
        .text_sm()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(HOVER)))
        .active(|s| s.opacity(0.82))
        .child(text)
}

fn action_disabled(id: impl Into<ElementId>, text: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .px_3()
        .py_2()
        .rounded_md()
        .bg(rgb(CARD))
        .border_1()
        .border_color(rgb(BORDER))
        .text_color(rgb(DIM))
        .text_sm()
        .opacity(0.4)
        .child(text)
}

fn side_button(
    id: &'static str,
    text: &'static str,
    hint: &'static str,
    primary: bool,
) -> Stateful<Div> {
    let base = div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .px_3()
        .py_2()
        .rounded_md()
        .text_sm()
        .cursor_pointer();
    let base = if primary {
        base.bg(rgb(ACCENT))
            .text_color(rgb(BG))
            .font_weight(FontWeight::BOLD)
            .hover(|s| s.bg(rgb(ACCENT_HOVER)))
            .active(|s| s.opacity(0.82))
    } else {
        base.bg(rgb(BG))
            .border_1()
            .border_color(rgb(BORDER))
            .text_color(rgb(TEXT))
            .hover(|s| s.border_color(rgb(ACCENT)).bg(rgb(HOVER)))
            .active(|s| s.opacity(0.82))
    };
    base.child(text).child(
        div()
            .font_family(MONO_FONT)
            .text_xs()
            .text_color(if primary {
                rgb(BG).alpha(0.7)
            } else {
                rgb(DIM)
            })
            .child(hint),
    )
}

fn tab_button(id: &'static str, text: &'static str, active: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_1()
        .justify_center()
        .px_2()
        .py_2()
        .rounded_md()
        .text_xs()
        .cursor_pointer()
        .bg(rgb(if active { SELECTED } else { BG }))
        .border_1()
        .border_color(rgb(if active { ACCENT } else { BORDER }))
        .text_color(rgb(if active { ACCENT } else { DIM }))
        .font_weight(if active {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        })
        .hover(|s| s.bg(rgb(HOVER)).text_color(rgb(TEXT)))
        .child(text)
}

/// Full-screen dim layer behind a dialog.
fn modal_backdrop() -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(0x05060a).alpha(0.72))
        .occlude()
}

/// Centered dialog card.
fn modal_panel(width: f32, border: u32) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .w(px(width))
        .p_5()
        .rounded_lg()
        .bg(rgb(CARD))
        .border_1()
        .border_color(rgb(border))
        .shadow_2xl()
}

fn modal_title(title: &'static str, hint: &'static str) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(TEXT))
                .child(title),
        )
        .child(
            div()
                .font_family(MONO_FONT)
                .text_xs()
                .text_color(rgb(DIM))
                .flex_none()
                .child(hint),
        )
}

fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .gap_3()
        .p_4()
        .rounded_lg()
        .bg(rgb(CARD))
        .border_1()
        .border_color(rgb(BORDER))
}

fn stat_tile(
    id: &'static str,
    value: String,
    sub: String,
    label_text: &'static str,
    color: u32,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap_1()
        .flex_1()
        .min_w_0()
        .p_3()
        .rounded_lg()
        .bg(rgb(CARD))
        .border_1()
        .border_color(rgb(BORDER))
        .hover(|s| s.border_color(rgb(color)).bg(rgb(CARD_HI)))
        .child(div().w(px(20.)).h(px(3.)).rounded_full().bg(rgb(color)))
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(TEXT))
                .truncate()
                .child(value),
        )
        .child(div().text_xs().text_color(rgb(DIM)).truncate().child(sub))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(color))
                .child(label_text),
        )
}

fn pill(text: String, ok: bool) -> Div {
    div()
        .px_2()
        .py_1()
        .rounded_full()
        .bg(rgb(if ok { 0x1b2f26 } else { 0x33212a }))
        .border_1()
        .border_color(rgb(if ok { 0x2f5a3f } else { 0x6b3340 }))
        .text_xs()
        .font_family(MONO_FONT)
        .text_color(rgb(if ok { GREEN } else { RED }))
        .child(text)
}

fn status_chip(text: &str, color: u32) -> Div {
    let c = rgb(color);
    div()
        .px_2()
        .py_1()
        .rounded_full()
        .bg(c.alpha(0.14))
        .border_1()
        .border_color(c.alpha(0.45))
        .text_xs()
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(color))
        .flex_none()
        .child(text.to_string())
}

fn rank_badge(rank: &str, health: u32) -> Div {
    let c = rank_color(health);
    div()
        .px_2()
        .py_1()
        .rounded_full()
        .bg(rgb(CARD_HI))
        .border_1()
        .border_color(rgb(c))
        .text_xs()
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(c))
        .flex_none()
        .child(rank.to_string())
}

/// Donut chart drawn with canvas paths. Each part is (color, fraction of full circle).
fn donut(size_px: f32, thickness: f32, parts: Vec<(u32, f32)>) -> impl IntoElement {
    canvas(
        move |_bounds, _window, _cx| {},
        move |bounds, _, window, _cx| {
            let w = bounds.size.width.as_f32();
            let h = bounds.size.height.as_f32();
            let cx = bounds.origin.x.as_f32() + w / 2.0;
            let cy = bounds.origin.y.as_f32() + h / 2.0;
            let r_outer = w.min(h) / 2.0 - 2.0;
            let r_inner = (r_outer - thickness).max(0.0);
            if r_outer <= 0.0 {
                return;
            }
            let mut start = -std::f32::consts::FRAC_PI_2;
            for (color, frac) in parts {
                let frac = frac.clamp(0.0, 1.0);
                if frac <= 0.0001 {
                    continue;
                }
                let end = start + frac * std::f32::consts::TAU;
                let segs = ((frac * 120.0).ceil() as usize).max(2);
                let mut b = PathBuilder::fill();
                for i in 0..=segs {
                    let a = start + (end - start) * (i as f32 / segs as f32);
                    let p = point(px(cx + a.cos() * r_outer), px(cy + a.sin() * r_outer));
                    if i == 0 {
                        b.move_to(p);
                    } else {
                        b.line_to(p);
                    }
                }
                for i in (0..=segs).rev() {
                    let a = start + (end - start) * (i as f32 / segs as f32);
                    b.line_to(point(
                        px(cx + a.cos() * r_inner),
                        px(cy + a.sin() * r_inner),
                    ));
                }
                b.close();
                if let Ok(path) = b.build() {
                    window.paint_path(path, rgb(color));
                }
                start = end;
            }
        },
    )
    .size(px(size_px))
    .flex_none()
}

fn language_card(langs: &[LangSlice], caption: String) -> Div {
    let total: u64 = langs.iter().map(|l| l.lines).sum();
    let parts: Vec<(u32, f32)> = if total == 0 {
        vec![(BORDER, 1.0)]
    } else {
        langs
            .iter()
            .map(|l| (lang_color(&l.name), l.lines as f32 / total as f32))
            .collect()
    };
    let mut legend = div().flex().flex_col().flex_1().min_w_0().gap_2();
    if langs.is_empty() {
        legend = legend.child(
            div()
                .text_sm()
                .text_color(rgb(DIM))
                .child("No code yet. Start writing!"),
        );
    }
    for l in langs {
        let pct = if total > 0 {
            (l.lines as f64 / total as f64 * 100.0).round() as u32
        } else {
            0
        };
        legend = legend.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .size(px(9.))
                        .rounded_sm()
                        .flex_none()
                        .bg(rgb(lang_color(&l.name))),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(TEXT))
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(l.name.clone()),
                )
                .child(
                    div()
                        .font_family(MONO_FONT)
                        .text_xs()
                        .text_color(rgb(DIM))
                        .child(format!("{}%", pct)),
                )
                .child(
                    div()
                        .font_family(MONO_FONT)
                        .text_xs()
                        .text_color(rgb(DIM))
                        .w(px(46.))
                        .child(human_count(l.lines)),
                ),
        );
    }
    card()
        .child(label_dot(ACCENT, "LANGUAGE MIX"))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_4()
                .child(donut(118.0, 28.0, parts))
                .child(legend),
        )
        .child(div().text_xs().text_color(rgb(DIM)).child(caption))
}

fn activity_card(s: &ProjectStats) -> Div {
    let max_day = s.activity.iter().map(|d| d.count).max().unwrap_or(0).max(1);
    let mut bars = div()
        .flex()
        .flex_row()
        .items_end()
        .gap_1()
        .h(px(110.))
        .w_full();
    let last_idx = s.activity.len().saturating_sub(1);
    for (i, day) in s.activity.iter().enumerate() {
        let h = if day.count == 0 {
            4.0
        } else {
            10.0 + 78.0 * (day.count as f32 / max_day as f32)
        };
        let bar_color = if day.count == 0 {
            BORDER
        } else if i == last_idx {
            GREEN
        } else {
            ACCENT
        };
        bars = bars.child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .items_center()
                .justify_end()
                .gap_1()
                .child(div().w_full().h(px(h)).rounded_sm().bg(rgb(bar_color)))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(if day.count > 0 { TEXT } else { DIM }))
                        .child(day.label),
                ),
        );
    }
    card()
        .child(label_dot(GREEN, "ACTIVITY · LAST 14 DAYS"))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(ACCENT))
                        .child(count_word(s.recent_commits, "commit")),
                )
                .child(div().text_xs().text_color(rgb(DIM)).child(format!(
                    "{} total · {} branch{}",
                    s.commits,
                    s.branches,
                    if s.branches == 1 { "" } else { "es" }
                ))),
        )
        .child(bars)
        .child(div().text_xs().text_color(rgb(DIM)).child(format!(
            "Best streak: {} day{} · {}",
            s.best_streak(),
            if s.best_streak() == 1 { "" } else { "s" },
            if s.recent_commits > 0 {
                "Keep the green bars coming!"
            } else {
                "No commits in 2 weeks. Time to code?"
            }
        )))
}

/// Small activity bars for cards.
fn mini_activity(s: &ProjectStats, height: f32) -> Div {
    let max = s.activity.iter().map(|d| d.count).max().unwrap_or(0).max(1);
    let last_idx = s.activity.len().saturating_sub(1);
    let mut row = div()
        .flex()
        .flex_row()
        .items_end()
        .gap(px(2.))
        .h(px(height))
        .w_full();
    if s.activity.is_empty() {
        return row;
    }
    for (i, day) in s.activity.iter().enumerate() {
        let h = if day.count == 0 {
            3.0
        } else {
            5.0 + (height - 5.0) * (day.count as f32 / max as f32)
        };
        let color = if day.count == 0 {
            BORDER
        } else if i == last_idx {
            GREEN
        } else {
            ACCENT
        };
        row = row.child(div().flex_1().h(px(h)).rounded_sm().bg(rgb(color)));
    }
    row
}

fn progress_track(frac: f32, color: u32) -> Div {
    let f = frac.clamp(0.0, 1.0);
    let w = if f > 0.0 { f.max(0.04) } else { 0.0 };
    div()
        .w_full()
        .h(px(8.))
        .rounded_full()
        .bg(rgb(BORDER))
        .child(div().h_full().rounded_full().bg(rgb(color)).w(relative(w)))
}

struct ProjMapApp {
    registry: Registry,
    tab: MainTab,
    selected: Option<String>,
    view: ViewKind,
    stats: HashMap<String, ProjectStats>,
    creating: bool,
    new_name: String,
    searching: bool,
    query: String,
    sort: SortMode,
    palette: bool,
    palette_query: String,
    palette_idx: usize,
    unlock: bool,
    help: bool,
    adding: bool,
    add_path: String,
    desk: Vec<FreebuffProject>,
    desk_sizes: HashMap<String, u64>,
    remove_confirm: RemoveConfirm,
    celebrate: Option<String>,
    focus_handle: FocusHandle,
    status: String,
    status_bad: bool,
}

impl ProjMapApp {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let registry = Registry::load();
        let paths: Vec<String> = registry.projects.iter().map(|p| p.path.clone()).collect();
        let stats = project_stats_many(&paths);
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        Self {
            registry,
            tab: MainTab::Projects,
            selected: None,
            view: ViewKind::All,
            stats,
            creating: false,
            new_name: String::new(),
            searching: false,
            query: String::new(),
            sort: SortMode::Recent,
            palette: false,
            palette_query: String::new(),
            palette_idx: 0,
            unlock: false,
            help: false,
            adding: false,
            add_path: String::new(),
            desk: freebuff_projects(&freebuff_state_path()),
            desk_sizes: HashMap::new(),
            remove_confirm: RemoveConfirm::default(),
            celebrate: None,
            focus_handle,
            status: String::new(),
            status_bad: false,
        }
    }

    fn set_status(&mut self, msg: String, bad: bool, cx: &mut Context<Self>) {
        self.status = msg;
        self.status_bad = bad;
        cx.notify();
    }

    fn refresh_stats(&mut self, path: &str) {
        self.stats
            .insert(path.to_string(), project_stats(Path::new(path)));
    }

    fn recompute_stats(&mut self) {
        let paths: Vec<String> = self
            .registry
            .projects
            .iter()
            .map(|p| p.path.clone())
            .collect();
        self.stats = project_stats_many(&paths);
    }

    fn empty_stats() -> ProjectStats {
        empty_project_stats()
    }

    fn visible_projects(&self) -> Vec<projects::Project> {
        visible_projects_for(
            &self.registry.projects,
            &self.stats,
            self.view,
            self.sort,
            &self.query,
            now_secs(),
        )
    }

    /// Quick jump results: fuzzy filter, then zoxide-like frecency order.
    fn palette_results(&self) -> Vec<projects::Project> {
        palette_results_for(&self.registry.projects, &self.palette_query, now_secs())
    }

    fn open_tab(&mut self, tab: MainTab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.selected = None;
        self.creating = false;
        self.searching = false;
        self.adding = false;
        self.palette = false;
        self.palette_query.clear();
        self.palette_idx = 0;
        self.unlock = false;
        self.help = false;
        self.remove_confirm.cancel();
        self.celebrate = None;
        self.status.clear();
        self.status_bad = false;
        if tab == MainTab::Freebuff {
            self.query.clear();
            self.desk = freebuff_projects(&freebuff_state_path());
            self.desk_sizes.clear();
        }
        cx.notify();
    }

    fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = MainTab::Projects;
        self.remove_confirm.cancel();
        self.palette = true;
        self.palette_query.clear();
        self.palette_idx = 0;
        self.creating = false;
        self.searching = false;
        self.adding = false;
        self.unlock = false;
        self.status.clear();
        self.status_bad = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn close_palette(&mut self, cx: &mut Context<Self>) {
        self.palette = false;
        self.palette_query.clear();
        self.palette_idx = 0;
        cx.notify();
    }

    fn palette_accept(&mut self, cx: &mut Context<Self>) {
        let results = self.palette_results();
        let idx = clamp_palette_index(results.len(), self.palette_idx);
        if let Some(p) = results.get(idx) {
            let path = p.path.clone();
            self.palette = false;
            self.palette_query.clear();
            self.palette_idx = 0;
            self.set_selection(Some(path), cx);
        } else {
            self.close_palette(cx);
        }
    }

    fn start_create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = MainTab::Projects;
        self.creating = true;
        self.searching = false;
        self.palette = false;
        self.adding = false;
        self.unlock = false;
        self.new_name.clear();
        self.celebrate = None;
        self.status.clear();
        self.status_bad = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn cancel_create(&mut self, cx: &mut Context<Self>) {
        self.creating = false;
        self.new_name.clear();
        cx.notify();
    }

    fn start_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = MainTab::Projects;
        self.searching = true;
        self.creating = false;
        self.adding = false;
        self.palette = false;
        self.unlock = false;
        self.celebrate = None;
        self.status.clear();
        self.status_bad = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn set_selection(&mut self, target: Option<String>, cx: &mut Context<Self>) {
        self.tab = MainTab::Projects;
        self.remove_confirm.cancel();
        if let Some(p) = &target {
            self.refresh_stats(p);
            self.registry.touch(p);
        }
        self.selected = target;
        self.creating = false;
        self.searching = false;
        self.adding = false;
        self.palette = false;
        self.palette_query.clear();
        self.unlock = false;
        self.celebrate = None;
        self.status.clear();
        self.status_bad = false;
        cx.notify();
    }

    fn set_view(&mut self, view: ViewKind, cx: &mut Context<Self>) {
        self.tab = MainTab::Projects;
        self.remove_confirm.cancel();
        self.view = view;
        self.selected = None;
        self.creating = false;
        self.searching = false;
        self.adding = false;
        self.palette = false;
        self.unlock = false;
        self.query.clear();
        self.celebrate = None;
        self.status.clear();
        self.status_bad = false;
        cx.notify();
    }

    fn toggle_unlock(&mut self, cx: &mut Context<Self>) {
        if self.selected.is_some() {
            self.unlock = !self.unlock;
            self.palette = false;
            self.creating = false;
            self.searching = false;
            self.celebrate = None;
            self.status.clear();
            self.status_bad = false;
            cx.notify();
        } else {
            self.set_status(
                "Open a project first to use the hidden lock tool.".into(),
                true,
                cx,
            );
        }
    }

    fn strip_lock(&mut self, path: String, name: String, cx: &mut Context<Self>) {
        match strip_freebuff_lock(Path::new(&path)) {
            Ok(true) => {
                self.refresh_stats(&path);
                self.unlock = false;
                self.celebrate = Some(format!("{} is free from the old Freebuff lock.", name));
                self.set_status(
                    format!("Removed .freebuff/project-id from {name}. Nothing else changed."),
                    false,
                    cx,
                );
            }
            Ok(false) => {
                self.unlock = false;
                self.set_status(
                    format!("No .freebuff/project-id found in {name}."),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(e, true, cx),
        }
    }

    fn copy_path(&mut self, path: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(path.clone()));
        self.set_status(format!("Copied path: {}", short_path(&path)), false, cx);
    }

    fn start_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = MainTab::Projects;
        self.adding = true;
        self.add_path.clear();
        self.creating = false;
        self.searching = false;
        self.palette = false;
        self.unlock = false;
        self.celebrate = None;
        self.status.clear();
        self.status_bad = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn cancel_add(&mut self, cx: &mut Context<Self>) {
        self.adding = false;
        self.add_path.clear();
        cx.notify();
    }

    fn submit_add(&mut self, cx: &mut Context<Self>) {
        match self.registry.add_existing(&self.add_path) {
            Ok(p) => {
                let root = self.registry.root.clone();
                self.registry = Registry::load_from(root);
                self.refresh_stats(&p.path);
                self.adding = false;
                self.add_path.clear();
                self.tab = MainTab::Projects;
                self.view = ViewKind::All;
                self.set_status(
                    format!(
                        "Added {} to the map. The folder stayed in place.",
                        short_path(&p.path)
                    ),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(e, true, cx),
        }
    }

    fn toggle_desk_sizes(&mut self, cx: &mut Context<Self>) {
        if !self.desk_sizes.is_empty() {
            self.desk_sizes.clear();
            cx.notify();
            return;
        }
        let paths: Vec<String> = self
            .desk
            .iter()
            .filter(|d| d.location == "local")
            .map(|d| d.path.clone())
            .collect();
        self.desk_sizes = measure_dirs_many(&paths, 250_000);
        let total: u64 = self.desk_sizes.values().sum();
        self.set_status(
            format!(
                "Measured {} Freebuff Desktop folder{} · {} total. Read-only.",
                paths.len(),
                if paths.len() == 1 { "" } else { "s" },
                human_bytes(total)
            ),
            false,
            cx,
        );
    }

    fn submit_create(&mut self, cx: &mut Context<Self>) {
        match self.registry.create_project(&self.new_name) {
            Ok(p) => {
                let root = self.registry.root.clone();
                self.registry = Registry::load_from(root);
                self.refresh_stats(&p.path);
                self.registry.touch(&p.path);
                self.selected = Some(p.path.clone());
                self.creating = false;
                self.searching = false;
                self.palette = false;
                self.unlock = false;
                self.new_name.clear();
                self.query.clear();
                self.tab = MainTab::Projects;
                self.view = ViewKind::All;
                self.celebrate = Some(format!(
                    "{} is born! Fresh repo, README, rules and a map entry.",
                    p.name
                ));
                self.set_status(
                    format!(
                        "Created {} · git repo + README.md + AGENTS.md + TODO.md · added to map",
                        p.name
                    ),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(e, true, cx),
        }
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let mods = ev.keystroke.modifiers;
        if mods.control && mods.shift && !mods.alt && key == "u" {
            self.help = false;
            self.toggle_unlock(cx);
            return;
        }
        if mods.control && !mods.shift && !mods.alt {
            self.help = false;
            match key {
                "n" => {
                    self.start_create(window, cx);
                    return;
                }
                "r" => {
                    self.refresh(cx);
                    return;
                }
                "k" | "p" => {
                    self.open_palette(window, cx);
                    return;
                }
                "o" => {
                    self.start_add(window, cx);
                    return;
                }
                _ => {}
            }
        }
        if self.remove_confirm.path.is_some() {
            if key == "escape" {
                self.cancel_remove(cx);
            }
            return;
        }
        if self.help {
            if key == "escape" || ev.keystroke.key_char.as_deref() == Some("?") {
                self.help = false;
                cx.notify();
            }
            return;
        }
        if self.palette {
            match key {
                "escape" => self.close_palette(cx),
                "enter" => self.palette_accept(cx),
                "up" => {
                    if self.palette_idx > 0 {
                        self.palette_idx -= 1;
                        self.palette_idx =
                            clamp_palette_index(self.palette_results().len(), self.palette_idx);
                        cx.notify();
                    }
                }
                "down" => {
                    let len = self.palette_results().len();
                    let next = clamp_palette_index(len, self.palette_idx + 1);
                    if next != self.palette_idx {
                        self.palette_idx = next;
                        cx.notify();
                    }
                }
                "backspace" => {
                    if self.palette_query.pop().is_some() {
                        self.palette_idx = 0;
                        cx.notify();
                    }
                }
                _ => {
                    if mods.control || mods.alt || mods.platform {
                        return;
                    }
                    let changed = ev
                        .keystroke
                        .key_char
                        .as_deref()
                        .map(|ch| push_query_chars(&mut self.palette_query, ch, 48))
                        .unwrap_or(false);
                    if changed {
                        self.palette_idx = 0;
                        cx.notify();
                    }
                }
            }
            return;
        }
        if self.searching {
            match key {
                "escape" => {
                    self.searching = false;
                    self.query.clear();
                    cx.notify();
                }
                "enter" => {
                    self.searching = false;
                    cx.notify();
                }
                "backspace" => {
                    if self.query.pop().is_some() {
                        cx.notify();
                    }
                }
                _ => {
                    if mods.control || mods.alt || mods.platform {
                        return;
                    }
                    let changed = ev
                        .keystroke
                        .key_char
                        .as_deref()
                        .map(|ch| push_query_chars(&mut self.query, ch, 48))
                        .unwrap_or(false);
                    if changed {
                        cx.notify();
                    }
                }
            }
            return;
        }
        if self.adding {
            match key {
                "escape" => {
                    self.cancel_add(cx);
                }
                "enter" => {
                    self.submit_add(cx);
                }
                "backspace" => {
                    if self.add_path.pop().is_some() {
                        cx.notify();
                    }
                }
                _ => {
                    if mods.control || mods.alt || mods.platform {
                        return;
                    }
                    if let Some(ch) = ev.keystroke.key_char.as_deref() {
                        let mut changed = false;
                        for c in ch.chars() {
                            if accepts_text_input_char(c) && self.add_path.len() < 200 {
                                self.add_path.push(c);
                                changed = true;
                            }
                        }
                        if changed {
                            cx.notify();
                        }
                    }
                }
            }
            return;
        }
        if self.creating {
            match key {
                "escape" => {
                    self.cancel_create(cx);
                }
                "enter" => {
                    self.submit_create(cx);
                }
                "backspace" => {
                    if self.new_name.pop().is_some() {
                        cx.notify();
                    }
                }
                _ => {
                    if mods.control || mods.alt || mods.platform {
                        return;
                    }
                    if let Some(ch) = ev.keystroke.key_char.as_deref() {
                        let mut changed = false;
                        for c in ch.chars() {
                            if (c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                                && self.new_name.len() < 40
                            {
                                self.new_name.push(c);
                                changed = true;
                            }
                        }
                        if changed {
                            cx.notify();
                        }
                    }
                }
            }
            return;
        }
        match key {
            "escape" => {
                if self.unlock {
                    self.unlock = false;
                    cx.notify();
                } else if !self.query.is_empty() {
                    self.query.clear();
                    cx.notify();
                } else if self.selected.is_some() {
                    self.set_selection(None, cx);
                } else if self.tab == MainTab::Freebuff {
                    self.open_tab(MainTab::Projects, cx);
                }
            }
            _ => {
                if !mods.control
                    && !mods.alt
                    && !mods.platform
                    && let Some(ch) = ev.keystroke.key_char.as_deref()
                {
                    if ch == "/" {
                        self.start_search(window, cx);
                    } else if ch == "?" {
                        self.help = true;
                        self.creating = false;
                        self.searching = false;
                        self.adding = false;
                        self.palette = false;
                        self.unlock = false;
                        self.status.clear();
                        self.status_bad = false;
                        cx.notify();
                    }
                }
            }
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let root = self.registry.root.clone();
        self.registry = Registry::load_from(root);
        self.desk = freebuff_projects(&freebuff_state_path());
        self.desk_sizes.clear();
        self.recompute_stats();
        if let Some(sel) = &self.selected
            && !self.registry.projects.iter().any(|p| &p.path == sel)
        {
            self.selected = None;
        }
        self.unlock = false;
        self.celebrate = None;
        let count = self.registry.projects.len();
        self.set_status(
            format!(
                "Map refreshed · {count} project{}",
                if count == 1 { "" } else { "s" }
            ),
            false,
            cx,
        );
    }

    fn repair(&mut self, path: String, name: String, cx: &mut Context<Self>) {
        match ensure_structure(Path::new(&path), &name) {
            Ok(added) if added.is_empty() => {
                self.set_status("Structure is already complete.".into(), false, cx)
            }
            Ok(added) => {
                self.refresh_stats(&path);
                let msg = format!("Structure fixed: {}.", added.join(", "));
                self.celebrate = Some(format!("{} looks sharp now!", name));
                self.set_status(msg, false, cx)
            }
            Err(e) => self.set_status(e, true, cx),
        }
    }

    fn first_commit(&mut self, path: String, name: String, cx: &mut Context<Self>) {
        match make_first_commit(Path::new(&path)) {
            Ok(msg) => {
                self.refresh_stats(&path);
                if msg.starts_with("Initial commit") {
                    self.celebrate = Some(format!("{} has its first commit!", name));
                }
                self.set_status(msg, false, cx);
            }
            Err(e) => self.set_status(e, true, cx),
        }
    }

    fn ask_remove(&mut self, path: String, name: String, cx: &mut Context<Self>) {
        self.remove_confirm.arm(&path, &name);
        self.palette = false;
        self.creating = false;
        self.searching = false;
        self.adding = false;
        self.unlock = false;
        self.help = false;
        self.status.clear();
        self.status_bad = false;
        cx.notify();
    }

    fn cancel_remove(&mut self, cx: &mut Context<Self>) {
        let name = std::mem::take(&mut self.remove_confirm.name);
        self.remove_confirm.cancel();
        self.set_status(format!("Kept {name} in the map."), false, cx);
    }

    fn remove_from_map(&mut self, path: String, name: String, cx: &mut Context<Self>) {
        self.remove_confirm.cancel();
        if self.registry.remove_project(&path) {
            self.stats.remove(&path);
            self.selected = None;
            self.unlock = false;
            self.help = false;
            self.celebrate = None;
            self.set_status(
                format!("Removed {name} from the map. Its folder was not touched."),
                false,
                cx,
            );
        } else {
            self.set_status(format!("{name} is not in the map."), true, cx);
        }
    }

    fn add_desk_to_map(&mut self, path: String, name: String, cx: &mut Context<Self>) {
        let already = self.registry.projects.iter().any(|p| p.path == path);
        if already {
            self.set_status("That folder is already in the map.".into(), false, cx);
            return;
        }
        match self.registry.add_existing_named(&path, Some(&name)) {
            Ok(p) => {
                self.refresh_stats(&p.path);
                self.set_status(
                    format!("Added {} to the map. Nothing moved or changed.", p.name),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(e, true, cx),
        }
    }

    fn launch_chat(&mut self, path: String, cx: &mut Context<Self>) {
        self.registry.touch(&path);
        #[cfg(windows)]
        {
            // A real new Windows Terminal window runs the Freebuff CLI in the
            // project folder. Falls back to `cmd start freebuff` when Windows
            // Terminal is absent.
            let wt = win::start_minimized("wt.exe", &wt_chat_args(&path), None);
            if wt.is_ok() {
                self.set_status("Launched freebuff".into(), false, cx);
            } else {
                self.spawn_detached("freebuff", vec![], Some(&path), cx);
            }
        }
        #[cfg(not(windows))]
        self.spawn_detached(
            "foot",
            vec!["-D".into(), path, "-e".into(), "freebuff".into()],
            None,
            cx,
        );
    }

    fn launch_terminal(&mut self, path: String, cx: &mut Context<Self>) {
        self.registry.touch(&path);
        #[cfg(windows)]
        {
            let wt = win::start_minimized("wt.exe", &wt_terminal_args(&path), None);
            if wt.is_ok() {
                self.set_status("Launched Windows Terminal".into(), false, cx);
            } else {
                // `start "" cmd.exe /K cd /d "<path>"` with the path as its
                // own arg, so Windows quotes paths with spaces. Start minimized.
                let mut args = cmd_terminal_args(&path);
                if args.len() > 3 {
                    args.insert(3, "/MIN".to_string());
                }
                match win::cmd(&args, None) {
                    Ok(_) => self.set_status("Launched cmd".into(), false, cx),
                    Err(e) => self.set_status(format!("Could not launch cmd: {e}"), true, cx),
                }
            }
        }
        #[cfg(not(windows))]
        self.spawn_detached("foot", vec!["-D".into(), path], None, cx);
    }

    /// Open a folder or URL with `explorer.exe` on Windows (`xdg-open` on
    /// Linux): folders open in File Explorer, URLs in the default browser.
    fn open_link(&mut self, target: String, cx: &mut Context<Self>) {
        #[cfg(windows)]
        {
            let res = win::open(&target);
            match res {
                Ok(_) => self.set_status(format!("Opened {target}"), false, cx),
                Err(e) => self.set_status(format!("Could not open {target}: {e}"), true, cx),
            }
        }
        #[cfg(not(windows))]
        self.spawn_detached("xdg-open", vec![target], None, cx);
    }

    fn spawn_detached(
        &mut self,
        program: &str,
        args: Vec<String>,
        cwd: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        #[cfg(windows)]
        {
            // `start "" <program> [args...]` returns at once; the empty
            // title arg keeps a quoted program name from being read as the
            // window title. Separate args make Windows quote paths with spaces.
            let mut start_args = cmd_start_args(
                program,
                &args.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
            );
            if start_args.len() > 3 {
                start_args.insert(3, "/MIN".to_string());
            }
            let res = win::cmd(&start_args, cwd);
            match res {
                Ok(_) => self.set_status(format!("Launched {program}"), false, cx),
                Err(e) => self.set_status(format!("Could not run {program}: {e}"), true, cx),
            }
        }
        #[cfg(not(windows))]
        {
            let _ = cwd;
            let res = Command::new("setsid")
                .arg("-f")
                .arg(program)
                .args(&args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            match res {
                Ok(_) => self.set_status(format!("Launched {program}"), false, cx),
                Err(e) => self.set_status(format!("Could not run {program}: {e}"), true, cx),
            }
        }
    }
}

impl Render for ProjMapApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = if self.tab.shows_projects() {
            self.selected.clone()
        } else {
            None
        };
        let projects = self.registry.projects.clone();
        let root_short = short_path(&self.registry.root.to_string_lossy());
        let map_short = short_path(&self.registry.map_file.to_string_lossy());

        // Make sure stats exist for every project in the map.
        let missing: Vec<String> = projects
            .iter()
            .map(|p| p.path.clone())
            .filter(|p| !self.stats.contains_key(p))
            .collect();
        for p in missing {
            self.refresh_stats(&p);
        }

        let visible = self.visible_projects();
        let avg_health = if projects.is_empty() {
            0
        } else {
            let sum: u32 = projects
                .iter()
                .map(|p| self.stats.get(&p.path).map(|s| s.health).unwrap_or(0))
                .sum();
            (sum as f32 / projects.len() as f32).round() as u32
        };
        let need_count = projects
            .iter()
            .filter(|p| self.stats.get(&p.path).map(needs_hand).unwrap_or(false))
            .count();
        let roll_count = projects
            .iter()
            .filter(|p| {
                self.stats
                    .get(&p.path)
                    .map(|s| s.recent_commits > 0)
                    .unwrap_or(false)
            })
            .count();
        let nav_counts = [
            projects.len(),
            need_count,
            roll_count,
            projects
                .iter()
                .filter(|p| {
                    self.stats
                        .get(&p.path)
                        .map(|s| matches_view(ViewKind::Resting, s))
                        .unwrap_or(false)
                })
                .count(),
        ];

        // ---------- Sidebar ----------
        let mut sidebar = div()
            .flex()
            .flex_col()
            .w(px(280.))
            .h_full()
            .flex_none()
            .bg(rgb(SIDEBAR))
            .border_r_1()
            .border_color(rgb(BORDER))
            .p_4()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_end()
                                    .gap_1()
                                    .h(px(18.))
                                    .child(div().w(px(5.)).h(px(10.)).rounded_sm().bg(rgb(ACCENT)))
                                    .child(div().w(px(5.)).h(px(18.)).rounded_sm().bg(rgb(ORANGE)))
                                    .child(div().w(px(5.)).h(px(13.)).rounded_sm().bg(rgb(PURPLE))),
                            )
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(ACCENT))
                                    .child("PROJMAP"),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(DIM))
                            .truncate()
                            .child(format!("your projects · one map · {root_short}")),
                    ),
            )
            .child({
                let search_text = if self.query.is_empty() && !self.searching {
                    "Search projects…".to_string()
                } else {
                    format!("{}{}", self.query, if self.searching { "|" } else { "" })
                };
                let empty = self.query.is_empty() && !self.searching;
                div()
                    .id("search-box")
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(rgb(BG))
                    .border_1()
                    .border_color(rgb(if self.searching { ACCENT } else { BORDER }))
                    .cursor_pointer()
                    .hover(|s| s.border_color(rgb(ACCENT)))
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.start_search(window, cx)
                        }),
                    )
                    .child(
                        div()
                            .font_family(MONO_FONT)
                            .text_xs()
                            .text_color(rgb(if empty { DIM } else { TEXT }))
                            .truncate()
                            .child(search_text),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(DIM))
                            .flex_none()
                            .child(if self.searching { "Esc" } else { "/" }),
                    )
            })
            .child(
                side_button("new-project-btn", "+ New project", "Ctrl+N", true).on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.start_create(window, cx)),
                ),
            )
            .child(
                side_button("add-folder-btn", "+ Add folder", "Ctrl+O", false).on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.start_add(window, cx)),
                ),
            )
            .child(
                side_button("jump-btn", "Quick jump", "Ctrl+K", false).on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.open_palette(window, cx)),
                ),
            )
            .child(div().pt_1().child(label("TABS")))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(
                        tab_button(
                            "tab-projects",
                            MainTab::Projects.label(),
                            self.tab == MainTab::Projects,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _w, cx| this.open_tab(MainTab::Projects, cx),
                        )),
                    )
                    .child(
                        tab_button(
                            "tab-freebuff",
                            MainTab::Freebuff.label(),
                            self.tab == MainTab::Freebuff,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _w, cx| this.open_tab(MainTab::Freebuff, cx),
                        )),
                    ),
            )
            .child(div().pt_1().child(label("VIEWS")));

        // Human views instead of a folder tree.
        let views = [
            ViewKind::All,
            ViewKind::NeedsHelp,
            ViewKind::OnRoll,
            ViewKind::Resting,
        ];
        let mut nav = div().flex().flex_col().gap_1();
        for (idx, v) in views.iter().enumerate() {
            let v = *v;
            let active = self.view == v && selected.is_none() && self.tab == MainTab::Projects;
            nav = nav.child(
                div()
                    .id(("nav", idx))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(if active { rgb(SELECTED) } else { rgb(SIDEBAR) })
                    .hover(|s| s.bg(rgb(HOVER)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| this.set_view(v, cx)))
                    .child(
                        div()
                            .size(px(7.))
                            .rounded_full()
                            .flex_none()
                            .bg(rgb(v.color())),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(if active {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(rgb(if active { ACCENT } else { TEXT }))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(v.label()),
                    )
                    .child(
                        div()
                            .font_family(MONO_FONT)
                            .text_xs()
                            .text_color(rgb(DIM))
                            .child(format!("{}", nav_counts[idx])),
                    ),
            );
        }
        sidebar = sidebar
            .child(nav)
            .child(
                div()
                    .id("refresh-btn")
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .mt_1()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(HOVER)))
                    .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| this.refresh(cx)))
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(DIM))
                            .child("Refresh from disk"),
                    )
                    .child(
                        div()
                            .font_family(MONO_FONT)
                            .text_xs()
                            .text_color(rgb(DIM))
                            .child("Ctrl+R"),
                    ),
            )
            .child(
                div()
                    .id("help-btn")
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(HOVER)))
                    .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
                        this.help = true;
                        this.creating = false;
                        this.searching = false;
                        this.adding = false;
                        this.palette = false;
                        this.unlock = false;
                        this.status.clear();
                        this.status_bad = false;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(DIM))
                            .child("Keyboard shortcuts"),
                    )
                    .child(
                        div()
                            .font_family(MONO_FONT)
                            .text_xs()
                            .text_color(rgb(DIM))
                            .child("?"),
                    ),
            );

        sidebar = sidebar.child(div().flex_1()).child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .border_t_1()
                .border_color(rgb(BORDER))
                .pt_3()
                .child(div().text_xs().text_color(rgb(DIM)).child(format!(
                    "{} project{} · avg health {}%",
                    projects.len(),
                    if projects.len() == 1 { "" } else { "s" },
                    avg_health
                )))
                .child(
                    div()
                        .font_family(MONO_FONT)
                        .text_xs()
                        .text_color(rgb(DIM))
                        .truncate()
                        .child(format!("map: {map_short}")),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(DIM))
                        .child("Local file. Not tied to an account."),
                ),
        );

        // ---------- Main ----------
        let mut main = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(rgb(BG))
            .p_6()
            .gap_4();
        let mut modal: Option<Div> = None;

        if self.creating {
            let input_line = if self.new_name.is_empty() {
                div()
                    .font_family(MONO_FONT)
                    .text_sm()
                    .text_color(rgb(DIM))
                    .child("type a name…")
            } else {
                div()
                    .font_family(MONO_FONT)
                    .text_sm()
                    .text_color(rgb(TEXT))
                    .child(format!("{}|", self.new_name))
            };
            let panel = modal_panel(520.0, ACCENT)
                .child(modal_title("New project", "Enter create · Esc cancel"))
                .child(div().text_sm().text_color(rgb(DIM)).child(format!(
                    "Creates {root_short}/<name> with git, README.md, AGENTS.md and TODO.md. The map file updates too. Use letters, digits, '-', '_' or '.'; no Windows device names (CON, NUL, COM1...) or trailing dots/spaces."
                )))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(rgb(BG))
                        .border_1()
                        .border_color(rgb(BORDER))
                        .child(
                            div()
                                .font_family(MONO_FONT)
                                .text_sm()
                                .text_color(rgb(DIM))
                                .flex_none()
                                .child(format!("{root_short} /")),
                        )
                        .child(input_line),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(action_primary("create-go", "Create").on_click(
                            cx.listener(|this, _: &ClickEvent, _w, cx| this.submit_create(cx)),
                        ))
                        .child(action_plain("create-cancel", "Cancel").on_click(
                            cx.listener(|this, _: &ClickEvent, _w, cx| {
                                this.cancel_create(cx)
                            }),
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(DIM))
                        .child("Allowed: letters, digits, '-', '_', '.'"),
                );
            modal = Some(modal_backdrop().child(panel));
        }

        if self.adding {
            let input_line = if self.add_path.is_empty() {
                div()
                    .font_family(MONO_FONT)
                    .text_sm()
                    .text_color(rgb(DIM))
                    .child("type a folder path…")
            } else {
                div()
                    .font_family(MONO_FONT)
                    .text_sm()
                    .text_color(rgb(TEXT))
                    .child(format!("{}|", self.add_path))
            };
            let panel = modal_panel(520.0, ACCENT)
                .child(modal_title("Add existing folder", "Enter add · Esc cancel"))
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(DIM))
                        .child("Links a folder that already exists into the map. Nothing is moved, copied or changed."),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(rgb(BG))
                        .border_1()
                        .border_color(rgb(BORDER))
                        .child(input_line),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(action_primary("add-go", "Add to map").on_click(
                            cx.listener(|this, _: &ClickEvent, _w, cx| this.submit_add(cx)),
                        ))
                        .child(action_plain("add-cancel", "Cancel").on_click(
                            cx.listener(|this, _: &ClickEvent, _w, cx| this.cancel_add(cx)),
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(DIM))
                        .child("Use a full path, or ~/… (or ~\\… on Windows) for a folder in your home."),
                );
            modal = Some(modal_backdrop().child(panel));
        }

        if let Some((path, name)) = self
            .remove_confirm
            .path
            .clone()
            .map(|path| (path, self.remove_confirm.name.clone()))
        {
            let message = self.remove_confirm.message();
            let panel = modal_panel(520.0, RED)
                .child(modal_title("Remove from map", "Esc keeps it"))
                .child(div().text_sm().text_color(rgb(TEXT)).child(message))
                .child(div().text_xs().text_color(rgb(DIM)).child(
                    "Only the map entry is removed. The folder and every file stay where they are.",
                ))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            action_primary("confirm-remove", "Remove from map").on_click(
                                cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                    this.remove_from_map(path.clone(), name.clone(), cx)
                                }),
                            ),
                        )
                        .child(action_plain("cancel-remove", "Keep in map").on_click(
                            cx.listener(|this, _: &ClickEvent, _w, cx| this.cancel_remove(cx)),
                        )),
                );
            modal = Some(modal_backdrop().child(panel));
        }

        if self.palette {
            let results = self.palette_results();
            let input_display = if self.palette_query.is_empty() {
                "jump to a project…".to_string()
            } else {
                format!("{}|", self.palette_query)
            };
            let mut rows = div().flex().flex_col().gap_1();
            if results.is_empty() {
                rows = rows.child(
                    div()
                        .text_sm()
                        .text_color(rgb(DIM))
                        .p_2()
                        .child("No project matches that jump."),
                );
            }
            let window = palette_window(results.len(), self.palette_idx, PALETTE_ROWS);
            let position = palette_position_label(results.len(), self.palette_idx, PALETTE_ROWS);
            let selected = clamp_palette_index(results.len(), self.palette_idx);
            for (offset, p) in results[window.clone()].iter().enumerate() {
                let idx = window.start + offset;
                let active = idx == selected;
                let sub = match self.stats.get(&p.path) {
                    Some(s) => format!(
                        "{} · {}% health · {}",
                        short_path(&p.path),
                        s.health,
                        status_info(s).0
                    ),
                    None => short_path(&p.path),
                };
                rows = rows.child(
                    div()
                        .id(("pal", idx))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .cursor_pointer()
                        .bg(if active { rgb(SELECTED) } else { rgb(SIDEBAR) })
                        .hover(|s| s.bg(rgb(HOVER)))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                            this.palette_idx = idx;
                            this.palette_accept(cx);
                        }))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(if active {
                                    FontWeight::BOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(rgb(if active { ACCENT } else { TEXT }))
                                .flex_none()
                                .child(p.name.clone()),
                        )
                        .child(
                            div()
                                .font_family(MONO_FONT)
                                .text_xs()
                                .text_color(rgb(DIM))
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(sub),
                        )
                        .when(p.visits > 0, |this| {
                            this.child(div().text_xs().text_color(rgb(DIM)).flex_none().child(
                                format!(
                                    "{} open{}",
                                    p.visits,
                                    if p.visits == 1 { "" } else { "s" }
                                ),
                            ))
                        }),
                );
            }
            let panel =
                modal_panel(640.0, ACCENT)
                    .child(modal_title(
                        "Quick jump",
                        "Enter open · ↑↓ pick · Esc close",
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .bg(rgb(BG))
                            .border_1()
                            .border_color(rgb(BORDER))
                            .child(
                                div()
                                    .font_family(MONO_FONT)
                                    .text_sm()
                                    .text_color(rgb(if self.palette_query.is_empty() {
                                        DIM
                                    } else {
                                        TEXT
                                    }))
                                    .child(input_display),
                            ),
                    )
                    .child(rows)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(div().text_xs().text_color(rgb(DIM)).child(
                                "Sorted by how often and how recently you open each project.",
                            ))
                            .child(
                                div()
                                    .font_family(MONO_FONT)
                                    .text_xs()
                                    .text_color(rgb(DIM))
                                    .flex_none()
                                    .child(position),
                            ),
                    );
            modal = Some(modal_backdrop().child(panel));
        }

        if self.unlock
            && let Some(sel) = selected.as_deref()
            && let Some(p) = projects.iter().find(|p| p.path == sel)
        {
            let lock = freebuff_lock(Path::new(&p.path));
            let path_str = p.path.clone();
            let name_str = p.name.clone();
            let body = match &lock {
                Some(id) => format!(
                    "This folder has .freebuff/project-id = {id}. That id ties the folder to a Freebuff Desktop project and account. Strip removes only .freebuff/project-id (and the .freebuff folder if it is empty). Desktop app data outside this folder is not changed."
                ),
                None => "No .freebuff/project-id found in this project. Nothing to strip.".into(),
            };
            let mut panel = modal_panel(600.0, YELLOW)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(label_dot(YELLOW, "HIDDEN · FREEBUFF ACCOUNT LOCK"))
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(DIM))
                                .child("Ctrl+Shift+U closes"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(TEXT))
                                .child(format!("Project: {name_str}")),
                        )
                        .child(
                            div()
                                .font_family(MONO_FONT)
                                .text_xs()
                                .text_color(rgb(DIM))
                                .child(path_str.clone()),
                        ),
                )
                .child(div().text_sm().text_color(rgb(TEXT)).child(body));
            if lock.is_some() {
                let p_strip = path_str.clone();
                let n_strip = name_str.clone();
                panel = panel.child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            action_primary("strip-lock", "Strip .freebuff lock").on_click(
                                cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                    this.strip_lock(p_strip.clone(), n_strip.clone(), cx)
                                }),
                            ),
                        )
                        .child(action_plain("cancel-lock", "Cancel").on_click(cx.listener(
                            |this, _: &ClickEvent, _w, cx| {
                                this.unlock = false;
                                cx.notify();
                            },
                        ))),
                );
            }
            modal = Some(modal_backdrop().child(panel));
        }

        if self.help {
            let rows = [
                ("/", "Search cards (spaces work)"),
                ("Ctrl+K / Ctrl+P", "Quick jump palette"),
                ("Ctrl+N", "New project"),
                ("Ctrl+O", "Add existing folder"),
                ("Ctrl+R", "Refresh from disk and the Freebuff Desktop list"),
                ("Ctrl+Shift+U", "Freebuff lock tool (on a project page)"),
                ("Up / Down", "Move in quick jump"),
                ("Enter", "Open, create or add"),
                ("Esc", "Close, clear search or go back"),
                ("?", "Show this help"),
            ];
            let mut list = div().flex().flex_col().gap_1();
            for (keys, text) in rows {
                list = list.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .py_1()
                        .child(
                            div()
                                .w(px(120.))
                                .flex_none()
                                .font_family(MONO_FONT)
                                .text_xs()
                                .text_color(rgb(ACCENT))
                                .child(keys),
                        )
                        .child(div().text_sm().text_color(rgb(TEXT)).child(text)),
                );
            }
            let panel = modal_panel(580.0, ACCENT)
                .child(modal_title("Keyboard shortcuts", "Esc or ? closes"))
                .child(list);
            modal = Some(modal_backdrop().child(panel));
        }

        if let Some(msg) = self.celebrate.clone() {
            main = main.child(
                div()
                    .flex()
                    .flex_none()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .rounded_lg()
                    .bg(rgb(0x1b2a36))
                    .border_1()
                    .border_color(rgb(ACCENT))
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap_1()
                            .h(px(16.))
                            .flex_none()
                            .child(div().w(px(4.)).h(px(8.)).rounded_sm().bg(rgb(ACCENT)))
                            .child(div().w(px(4.)).h(px(16.)).rounded_sm().bg(rgb(ORANGE)))
                            .child(div().w(px(4.)).h(px(12.)).rounded_sm().bg(rgb(YELLOW)))
                            .child(div().w(px(4.)).h(px(16.)).rounded_sm().bg(rgb(GREEN)))
                            .child(div().w(px(4.)).h(px(10.)).rounded_sm().bg(rgb(PURPLE))),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(TEXT))
                            .child(msg),
                    ),
            );
        }

        let mut detail = div()
            .id("detail-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_4()
            .overflow_y_scroll();
        let mut detail_top: Option<Div> = None;

        if let Some(sel) = selected.as_deref() {
            if let Some(p) = projects.iter().find(|p| p.path == sel) {
                let path_str = p.path.clone();
                let name_str = p.name.clone();
                let s = self
                    .stats
                    .get(&path_str)
                    .cloned()
                    .unwrap_or_else(Self::empty_stats);

                let health_color = rank_color(s.health);
                let health_parts = vec![
                    (health_color, s.health as f32 / 100.0),
                    (BORDER, 1.0 - s.health as f32 / 100.0),
                ];
                let born_line = if s.born_ts > 0 {
                    format!("born {}", relative_time(s.born_ts))
                } else {
                    "no commits yet".to_string()
                };

                // Back link.
                let back =
                    div().flex().flex_row().items_center().gap_2().child(
                        div()
                            .id("back-btn")
                            .text_xs()
                            .text_color(rgb(DIM))
                            .cursor_pointer()
                            .hover(|s| s.text_color(rgb(ACCENT)))
                            .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
                                this.set_selection(None, cx)
                            }))
                            .child(format!("← {}", self.view.label())),
                    );

                // Header row: name, rank, health ring.
                let header =
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap_3()
                                        .child(
                                            div()
                                                .text_2xl()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(rgb(TEXT))
                                                .truncate()
                                                .child(name_str.clone()),
                                        )
                                        .child(rank_badge(s.rank, s.health)),
                                )
                                .child(
                                    div()
                                        .font_family(MONO_FONT)
                                        .text_sm()
                                        .text_color(rgb(DIM))
                                        .truncate()
                                        .child(path_str.clone()),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_3()
                                .flex_none()
                                .child(donut(84.0, 10.0, health_parts))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_2xl()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(rgb(health_color))
                                                .child(format!("{}%", s.health)),
                                        )
                                        .child(label("HEALTH"))
                                        .child(div().text_xs().text_color(rgb(DIM)).child(
                                            format!("{} · {}d streak", born_line, s.best_streak()),
                                        )),
                                ),
                        );

                // Stat tiles.
                let tiles = div()
                    .flex()
                    .flex_row()
                    .gap_3()
                    .child(stat_tile(
                        "tile-files",
                        human_count(s.files),
                        format!("{} folder{}", s.dirs, if s.dirs == 1 { "" } else { "s" }),
                        "FILES",
                        ACCENT,
                    ))
                    .child(stat_tile(
                        "tile-lines",
                        human_count(s.lines),
                        format!(
                            "{} language{}",
                            s.languages.len(),
                            if s.languages.len() == 1 { "" } else { "s" }
                        ),
                        "LINES",
                        GREEN,
                    ))
                    .child(stat_tile(
                        "tile-commits",
                        human_count(s.commits),
                        format!("{} in last 14 days", s.recent_commits),
                        "COMMITS",
                        ORANGE,
                    ))
                    .child(stat_tile(
                        "tile-size",
                        human_bytes(s.bytes),
                        if s.dirty {
                            "uncommitted changes".into()
                        } else if s.is_repo {
                            "all changes saved".into()
                        } else {
                            "no git repo yet".into()
                        },
                        "DISK SIZE",
                        PURPLE,
                    ));

                // Language + activity charts.
                let total_lang = s.language_total();
                let charts_row = div()
                    .flex()
                    .flex_row()
                    .gap_4()
                    .child(div().flex().flex_1().min_w_0().child(language_card(
                        &s.languages,
                        format!(
                            "{} counted (skips .git, target, node_modules, binaries)",
                            count_word(total_lang, "line")
                        ),
                    )))
                    .child(div().flex().flex_1().min_w_0().child(activity_card(&s)));

                // Structure + TODO card.
                let tasks = s.todo_done + s.todo_open;
                let todo_frac = if tasks > 0 {
                    s.todo_done as f32 / tasks as f32
                } else {
                    0.0
                };
                let mut structure_card = card()
                    .child(label_dot(ORANGE, "SETUP FILES"))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(pill(
                                format!("{} README.md", if s.setup.readme { "✓" } else { "✕" }),
                                s.setup.readme,
                            ))
                            .child(pill(
                                format!("{} AGENTS.md", if s.setup.agents { "✓" } else { "✕" }),
                                s.setup.agents,
                            ))
                            .child(pill(
                                format!("{} TODO.md", if s.setup.todo { "✓" } else { "✕" }),
                                s.setup.todo,
                            ))
                            .child(pill(
                                format!("{} .git", if s.setup.git { "✓" } else { "✕" }),
                                s.setup.git,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(label("TODO PROGRESS"))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_family(MONO_FONT)
                                            .text_color(rgb(if tasks > 0 && s.todo_open == 0 {
                                                GREEN
                                            } else {
                                                DIM
                                            }))
                                            .child(if tasks > 0 {
                                                format!("{} / {} done", s.todo_done, tasks)
                                            } else {
                                                "no tasks".into()
                                            }),
                                    ),
                            )
                            .child(progress_track(
                                todo_frac,
                                if todo_frac >= 1.0 { GREEN } else { ACCENT },
                            )),
                    );
                if !s.all_ok && !p.missing {
                    let p_repair = path_str.clone();
                    let n_repair = name_str.clone();
                    structure_card = structure_card.child(
                        action_plain("fix-structure", "Fix structure").on_click(cx.listener(
                            move |this, _: &ClickEvent, _w, cx| {
                                this.repair(p_repair.clone(), n_repair.clone(), cx)
                            },
                        )),
                    );
                }

                // Git + GitHub card.
                let is_repo = s.is_repo;
                let git_line = if s.is_repo {
                    format!(
                        "saved on branch {}",
                        if s.branch.is_empty() {
                            "(detached)".to_string()
                        } else {
                            s.branch.clone()
                        }
                    )
                } else {
                    "not a git repo yet".to_string()
                };
                let gh_line = if s.github.is_empty() {
                    "no web remote yet".to_string()
                } else {
                    s.github.clone()
                };
                let dirty_badge = if !s.is_repo {
                    pill("no repo".into(), false)
                } else if s.dirty {
                    pill("uncommitted changes".into(), false)
                } else {
                    pill("clean".into(), true)
                };
                let git_card = card()
                    .child(label_dot(PURPLE, "HISTORY"))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(div().text_sm().text_color(rgb(TEXT)).child(git_line))
                            .child(dirty_badge),
                    )
                    .when(!s.last_commit.is_empty(), |this| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(rgb(DIM))
                                .truncate()
                                .child(format!("last commit: {}", s.last_commit)),
                        )
                    })
                    .child(label_dot(ACCENT, "GITHUB"))
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(if s.github.is_empty() { DIM } else { ACCENT }))
                            .child(gh_line),
                    )
                    .when(s.github.is_empty() && !p.missing, |this| {
                        this.child(
                            div()
                                .font_family(MONO_FONT)
                                .text_size(px(10.))
                                .text_color(rgb(DIM))
                                .child(format!(
                                    "gh repo create {} --private --source=. --push",
                                    name_str
                                )),
                        )
                    })
                    .when(!is_repo && !p.missing, |this| {
                        let p_git = path_str.clone();
                        let n_git = name_str.clone();
                        this.child(action_plain("init-git", "Make a git repo").on_click(
                            cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                this.repair(p_git.clone(), n_git.clone(), cx)
                            }),
                        ))
                    })
                    .when(is_repo && s.commits == 0 && !p.missing, |this| {
                        let p_fc = path_str.clone();
                        let n_fc = name_str.clone();
                        this.child(action_plain("first-commit", "Make first commit").on_click(
                            cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                this.first_commit(p_fc.clone(), n_fc.clone(), cx)
                            }),
                        ))
                    });

                let info_row = div()
                    .flex()
                    .flex_row()
                    .gap_4()
                    .child(div().flex().flex_1().min_w_0().child(structure_card))
                    .child(div().flex().flex_1().min_w_0().child(git_card));

                // Recent commits card.
                let mut commits_card = card().child(label_dot(YELLOW, "RECENT COMMITS"));
                if s.recent_log.is_empty() {
                    commits_card = commits_card.child(
                        div()
                            .text_sm()
                            .text_color(rgb(DIM))
                            .child("No commits yet. Make the first one!"),
                    );
                } else {
                    for c in &s.recent_log {
                        commits_card = commits_card.child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .font_family(MONO_FONT)
                                        .text_xs()
                                        .text_color(rgb(ACCENT))
                                        .flex_none()
                                        .child(c.short.clone()),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(rgb(TEXT))
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .child(c.subject.clone()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(DIM))
                                        .flex_none()
                                        .child(relative_time(c.ts)),
                                ),
                        );
                    }
                }

                // Largest files card.
                let mut files_card = card().child(label_dot(PINK, "LARGEST FILES"));
                if s.largest_files.is_empty() {
                    files_card = files_card
                        .child(div().text_sm().text_color(rgb(DIM)).child("No files yet."));
                } else {
                    let max_size = s
                        .largest_files
                        .iter()
                        .map(|f| f.1)
                        .max()
                        .unwrap_or(1)
                        .max(1);
                    for (f_path, f_size) in &s.largest_files {
                        let frac = *f_size as f32 / max_size as f32;
                        files_card = files_card.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .font_family(MONO_FONT)
                                                .text_xs()
                                                .text_color(rgb(TEXT))
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .child(f_path.clone()),
                                        )
                                        .child(
                                            div()
                                                .font_family(MONO_FONT)
                                                .text_xs()
                                                .text_color(rgb(DIM))
                                                .flex_none()
                                                .child(human_bytes(*f_size)),
                                        ),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(4.))
                                        .rounded_full()
                                        .bg(rgb(BORDER))
                                        .child(
                                            div()
                                                .h_full()
                                                .rounded_full()
                                                .bg(rgb(PINK))
                                                .w(relative(frac.clamp(0.04, 1.0))),
                                        ),
                                ),
                        );
                    }
                }

                let extra_row = div()
                    .flex()
                    .flex_row()
                    .gap_4()
                    .child(div().flex().flex_1().min_w_0().child(commits_card))
                    .child(div().flex().flex_1().min_w_0().child(files_card));

                // Actions.
                let actions =
                    if p.missing {
                        let rp = path_str.clone();
                        let rn = name_str.clone();
                        div().flex().flex_wrap().gap_2().child(
                            action_plain("missing-remove-top", "Remove from map").on_click(
                                cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                    this.ask_remove(rp.clone(), rn.clone(), cx)
                                }),
                            ),
                        )
                    } else {
                        let p_chat = path_str.clone();
                        let p_term = path_str.clone();
                        let p_open = path_str.clone();
                        let p_copy = path_str.clone();
                        let p_remove = path_str.clone();
                        let n_remove = name_str.clone();
                        let gh_url = s.github.clone();
                        let gh_btn = if gh_url.is_empty() {
                            action_disabled("open-github", "Open GitHub")
                        } else {
                            action_plain("open-github", "Open GitHub").on_click(cx.listener(
                                move |this, _: &ClickEvent, _w, cx| {
                                    this.open_link(gh_url.clone(), cx)
                                },
                            ))
                        };
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(action_primary("new-chat", "New Freebuff chat").on_click(
                                cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                    this.launch_chat(p_chat.clone(), cx)
                                }),
                            ))
                            .child(action_plain("open-term", "Terminal here").on_click(
                                cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                    this.launch_terminal(p_term.clone(), cx)
                                }),
                            ))
                            .child(action_plain("open-folder", "Open folder").on_click(
                                cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                    this.open_link(p_open.clone(), cx)
                                }),
                            ))
                            .child(action_plain("copy-path", "Copy path").on_click(cx.listener(
                                move |this, _: &ClickEvent, _w, cx| {
                                    this.copy_path(p_copy.clone(), cx)
                                },
                            )))
                            .child(gh_btn)
                            .child(action_plain("remove-map", "Remove from map").on_click(
                                cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                    this.ask_remove(p_remove.clone(), n_remove.clone(), cx)
                                }),
                            ))
                    };

                // Fun line.
                let fun = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(rgb(CARD))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(YELLOW))
                            .flex_none()
                            .child("★"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(TEXT))
                            .child(fun_line(&name_str, &s)),
                    );

                // Fixed top area: back link + actions on one line, then the
                // title and health ring. The rest of the page scrolls below.
                detail_top = Some(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .gap_3()
                        .pb_3()
                        .border_b_1()
                        .border_color(rgb(BORDER))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .child(div().flex_none().child(back))
                                .child(actions),
                        )
                        .child(header),
                );
                if p.missing {
                    detail = detail.child(
                        card()
                            .flex_none()
                            .border_color(rgb(RED))
                            .child(label_dot(RED, "FOLDER MISSING"))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(TEXT))
                                    .child("This folder is not on disk right now. The map keeps its entry. Bring the folder back and press Ctrl+R, or use Remove from map above."),
                            ),
                    );
                }
                detail =
                    detail
                        .child(tiles.flex_none())
                        .child(charts_row.flex_none())
                        .child(info_row.flex_none())
                        .child(extra_row.flex_none())
                        .child(fun.flex_none())
                        .child(
                            div().flex_none().text_xs().text_color(rgb(DIM)).child(
                                "Stats are cached. Open a project or press Ctrl+R to refresh.",
                            ),
                        );
            }
        } else {
            // ---------- Card view (human home) ----------
            if self.tab.shows_projects() {
                let title = if self.query.trim().is_empty() {
                    self.view.label().to_string()
                } else {
                    format!("Search: \"{}\"", self.query.trim())
                };
                let need_word = if need_count == 1 { "needs" } else { "need" };
                let summary = if self.query.trim().is_empty() {
                    format!(
                        "{} project{} under {root_short}. {} {need_word} a hand · {} on a roll.",
                        projects.len(),
                        if projects.len() == 1 { "" } else { "s" },
                        need_count,
                        roll_count
                    )
                } else {
                    format!(
                        "{} of {} project{} match \"{}\".",
                        visible.len(),
                        projects.len(),
                        if projects.len() == 1 { "" } else { "s" },
                        self.query.trim()
                    )
                };

                let all_stats: Vec<&ProjectStats> = projects
                    .iter()
                    .filter_map(|p| self.stats.get(&p.path))
                    .collect();
                let total_files: u64 = all_stats.iter().map(|s| s.files).sum();
                let total_lines: u64 = all_stats.iter().map(|s| s.lines).sum();
                let total_commits: u64 = all_stats.iter().map(|s| s.commits).sum();
                let total_bytes: u64 = all_stats.iter().map(|s| s.bytes).sum();
                let merged = merge_languages(all_stats.iter().copied());
                let avg_color = rank_color(avg_health);
                let avg_parts = vec![
                    (avg_color, avg_health as f32 / 100.0),
                    (BORDER, 1.0 - avg_health as f32 / 100.0),
                ];

                let header = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                div()
                                    .text_2xl()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(TEXT))
                                    .child(title),
                            )
                            .child(div().text_sm().text_color(rgb(DIM)).child(summary)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_3()
                            .flex_none()
                            .child(donut(76.0, 9.0, avg_parts))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_2xl()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(rgb(avg_color))
                                            .child(format!("{}%", avg_health)),
                                    )
                                    .child(label("AVG HEALTH"))
                                    .child(div().text_xs().text_color(rgb(DIM)).child(format!(
                                        "{} · {}",
                                        count_word(total_files, "file"),
                                        count_word(total_commits, "commit")
                                    ))),
                            ),
                    );

                let tiles = div()
                    .flex()
                    .flex_row()
                    .gap_3()
                    .child(stat_tile(
                        "ov-projects",
                        projects.len().to_string(),
                        "in the map".into(),
                        "PROJECTS",
                        ACCENT,
                    ))
                    .child(stat_tile(
                        "ov-lines",
                        human_count(total_lines),
                        format!(
                            "{} language{}",
                            merged.len(),
                            if merged.len() == 1 { "" } else { "s" }
                        ),
                        "LINES",
                        GREEN,
                    ))
                    .child(stat_tile(
                        "ov-commits",
                        human_count(total_commits),
                        "across all repos".into(),
                        "COMMITS",
                        ORANGE,
                    ))
                    .child(stat_tile(
                        "ov-size",
                        human_bytes(total_bytes),
                        count_word(total_files, "file"),
                        "TOTAL SIZE",
                        PURPLE,
                    ));

                // Sort row.
                let mut sort_row = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(label("SORT"));
                for (id, mode) in [
                    ("sort-name", SortMode::Name),
                    ("sort-health", SortMode::Health),
                    ("sort-recent", SortMode::Recent),
                ] {
                    let active = self.sort == mode;
                    sort_row = sort_row.child(
                        div()
                            .id(id)
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(if active { rgb(SELECTED) } else { rgb(SIDEBAR) })
                            .text_xs()
                            .font_weight(if active {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(rgb(if active { ACCENT } else { DIM }))
                            .cursor_pointer()
                            .hover(|s| s.text_color(rgb(TEXT)))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                this.sort = mode;
                                cx.notify();
                            }))
                            .child(mode.label()),
                    );
                }
                sort_row = sort_row.child(div().flex_1()).child(
                    div()
                        .text_xs()
                        .text_color(rgb(DIM))
                        .child(format!("{} shown", visible.len())),
                );

                // Card grid.
                let mut grid = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_start()
                    .gap_4()
                    .w_full();

                if visible.is_empty() {
                    let empty_text = if projects.is_empty() {
                        "No projects yet. Make the first one and watch the cards light up."
                    } else if !self.query.trim().is_empty() {
                        "No project matches that name. Press Esc to clear the search."
                    } else {
                        self.view.empty_line()
                    };
                    grid = grid.child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap_3()
                            .w_full()
                            .py_8()
                            .rounded_lg()
                            .bg(rgb(CARD))
                            .border_1()
                            .border_color(rgb(BORDER))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_end()
                                    .gap_2()
                                    .h(px(28.))
                                    .child(div().w(px(8.)).h(px(14.)).rounded_md().bg(rgb(ACCENT)))
                                    .child(div().w(px(8.)).h(px(28.)).rounded_md().bg(rgb(ORANGE)))
                                    .child(div().w(px(8.)).h(px(20.)).rounded_md().bg(rgb(PURPLE)))
                                    .child(div().w(px(8.)).h(px(10.)).rounded_md().bg(rgb(GREEN))),
                            )
                            .child(div().text_sm().text_color(rgb(DIM)).child(empty_text))
                            .when(projects.is_empty(), |this| {
                                this.child(action_primary("empty-new", "+ New Project").on_click(
                                    cx.listener(|this, _: &ClickEvent, window, cx| {
                                        this.start_create(window, cx)
                                    }),
                                ))
                            }),
                    );
                }

                for (idx, p) in visible.iter().enumerate() {
                    let st = self
                        .stats
                        .get(&p.path)
                        .cloned()
                        .unwrap_or_else(Self::empty_stats);
                    let (headline, scolor, next_step) = if p.missing {
                        (
                            "Folder missing".to_string(),
                            RED,
                            "The folder is not on disk right now. The map keeps it safe."
                                .to_string(),
                        )
                    } else {
                        status_info(&st)
                    };
                    let hc = rank_color(st.health);
                    let parts = vec![
                        (hc, st.health as f32 / 100.0),
                        (BORDER, 1.0 - st.health as f32 / 100.0),
                    ];
                    let click_path = p.path.clone();
                    let name = p.name.clone();
                    let short = short_path(&p.path);
                    grid = grid.child(
                        div()
                            .id(("card", idx))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .w(px(280.))
                            .p_4()
                            .rounded_lg()
                            .bg(rgb(CARD))
                            .border_1()
                            .border_color(rgb(BORDER))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(CARD_HI)).border_color(rgb(ACCENT)))
                            .shadow_sm()
                            .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                this.set_selection(Some(click_path.clone()), cx)
                            }))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .flex_1()
                                            .min_w_0()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .text_lg()
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(rgb(TEXT))
                                                    .truncate()
                                                    .child(name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .font_family(MONO_FONT)
                                                    .text_xs()
                                                    .text_color(rgb(DIM))
                                                    .truncate()
                                                    .child(short),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .items_center()
                                            .gap_1()
                                            .flex_none()
                                            .child(donut(46.0, 7.0, parts))
                                            .child(
                                                div()
                                                    .font_family(MONO_FONT)
                                                    .text_xs()
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(rgb(hc))
                                                    .child(format!("{}%", st.health)),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .flex_wrap()
                                    .gap_2()
                                    .child(status_chip(&headline, scolor))
                                    .when(st.is_repo && !st.has_github, |this| {
                                        this.child(status_chip("no remote", DIM))
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .size(px(5.))
                                            .rounded_full()
                                            .flex_none()
                                            .bg(rgb(scolor)),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(scolor))
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .child(next_step),
                                    ),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(TEXT))
                                    .truncate()
                                    .child(fun_line(&name, &st)),
                            )
                            .child(mini_activity(&st, 26.))
                            .child(
                                div()
                                    .font_family(MONO_FONT)
                                    .text_xs()
                                    .text_color(rgb(DIM))
                                    .w_full()
                                    .min_w_0()
                                    .truncate()
                                    .child(format!(
                                        "{} · {} · {}",
                                        count_word(st.files, "file"),
                                        count_word(st.lines, "line"),
                                        count_word(st.commits, "commit")
                                    )),
                            ),
                    );
                }

                detail = detail
                    .child(header.flex_none())
                    .child(tiles.flex_none())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_none()
                            .gap_3()
                            .child(sort_row)
                            .child(grid),
                    )
                    .child(div().flex_none().text_xs().text_color(rgb(DIM)).child(
                        "Cards tell you what needs you first. Click a card to open its full page.",
                    ));
            }

            // Read-only list of all Freebuff Desktop projects (local folders and cloud projects).
            if freebuff_list_shown(self.tab, self.desk.len()) {
                let local_count = self.desk.iter().filter(|d| d.location == "local").count();
                let cloud_count = self.desk.len() - local_count;
                let show_sizes = !self.desk_sizes.is_empty();
                let total_desk: u64 = self.desk_sizes.values().sum();
                let mut head = div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(label_dot(PURPLE, "FROM FREEBUFF DESKTOP · READ-ONLY"))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .when(show_sizes, |this| {
                                        this.child(
                                            div()
                                                .font_family(MONO_FONT)
                                                .text_xs()
                                                .text_color(rgb(DIM))
                                                .child(format!(
                                                    "{} local total",
                                                    human_bytes(total_desk)
                                                )),
                                        )
                                    })
                                    .child(
                                        action_plain(
                                            "desk-sizes",
                                            if show_sizes {
                                                "Hide sizes"
                                            } else {
                                                "Show sizes"
                                            },
                                        )
                                        .on_click(
                                            cx.listener(|this, _: &ClickEvent, _w, cx| {
                                                this.toggle_desk_sizes(cx)
                                            }),
                                        ),
                                    ),
                            ),
                    )
                    .child(div().text_xs().text_color(rgb(DIM)).child(format!(
                        "{} project{} · {} local folder{} · {} cloud",
                        self.desk.len(),
                        if self.desk.len() == 1 { "" } else { "s" },
                        local_count,
                        if local_count == 1 { "" } else { "s" },
                        cloud_count
                    )));
                let mut rows = div().flex().flex_col().flex_none().gap_1();
                if self.desk.is_empty() {
                    rows = rows.child(
                        div()
                            .p_4()
                            .rounded_md()
                            .bg(rgb(SIDEBAR))
                            .text_sm()
                            .text_color(rgb(DIM))
                            .child(freebuff_empty_line()),
                    );
                }
                if local_count > 0 {
                    rows = rows.child(
                        div()
                            .text_xs()
                            .text_color(rgb(DIM))
                            .pt_2()
                            .child(format!("LOCAL FOLDERS · {local_count}")),
                    );
                }
                for (idx, d) in self
                    .desk
                    .iter()
                    .filter(|d| d.location == "local")
                    .enumerate()
                {
                    let size_text = match self.desk_sizes.get(&d.path) {
                        Some(b) => human_bytes(*b),
                        None => String::new(),
                    };
                    let open_path = d.path.clone();
                    let chat_path = d.path.clone();
                    let copy_path = d.path.clone();
                    let add_map_path = d.path.clone();
                    let add_map_name = d.name.clone();
                    rows = rows.child(
                        div()
                            .id(("desk-row", idx))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .bg(rgb(SIDEBAR))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        div()
                                            .w(px(170.))
                                            .flex_none()
                                            .truncate()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(rgb(TEXT))
                                            .child(d.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .font_family(MONO_FONT)
                                            .text_xs()
                                            .text_color(rgb(DIM))
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .child(short_path(&d.path)),
                                    )
                                    .when(!size_text.is_empty(), |this| {
                                        this.child(
                                            div()
                                                .font_family(MONO_FONT)
                                                .text_xs()
                                                .text_color(rgb(PURPLE))
                                                .flex_none()
                                                .child(size_text),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        action_plain(("desk-open", idx), "Open folder").on_click(
                                            cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                                this.open_link(open_path.clone(), cx)
                                            }),
                                        ),
                                    )
                                    .child(action_plain(("desk-copy", idx), "Copy path").on_click(
                                        cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                            this.copy_path(copy_path.clone(), cx)
                                        }),
                                    ))
                                    .child(action_plain(("desk-chat", idx), "New chat").on_click(
                                        cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                            this.launch_chat(chat_path.clone(), cx)
                                        }),
                                    ))
                                    .child(action_plain(("desk-add", idx), "Add to map").on_click(
                                        cx.listener(move |this, _: &ClickEvent, _w, cx| {
                                            this.add_desk_to_map(
                                                add_map_path.clone(),
                                                add_map_name.clone(),
                                                cx,
                                            )
                                        }),
                                    )),
                            ),
                    );
                }
                if cloud_count > 0 {
                    rows = rows.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .pt_2()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(DIM))
                                    .child(format!("CLOUD PROJECTS · {cloud_count}")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(DIM))
                                    .child("Code lives on codebuff.com, not on this disk."),
                            ),
                    );
                    let mut cloud_grid = div().flex().flex_row().flex_wrap().gap_2().w_full();
                    for (idx, d) in self
                        .desk
                        .iter()
                        .filter(|d| d.location != "local")
                        .enumerate()
                    {
                        cloud_grid = cloud_grid.child(
                            div()
                                .id(("desk-cloud", idx))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .w(px(250.))
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .bg(rgb(SIDEBAR))
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(rgb(TEXT))
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .child(d.name.clone()),
                                )
                                .child(div().flex_none().child(status_chip("cloud", PURPLE))),
                        );
                    }
                    rows = rows.child(cloud_grid);
                }
                head = head.child(rows).child(
                    div()
                        .pt_1()
                        .text_xs()
                        .text_color(rgb(DIM))
                        .child("Read from the Freebuff Desktop state file: %USERPROFILE%\\.config\\freebuff-desktop\\state.json, or the AppData folder (%APPDATA%\\Freebuff or %APPDATA%\\freebuff-desktop) when that is where the state lives; state.json.bak is the fallback. ProjMap never moves these folders and never adds them to your map unless you press Add to map. Show sizes walks local folders without opening files."),
                );
                detail = detail.child(card().flex_none().border_color(rgb(PURPLE)).child(head));
            }
        }

        if let Some(top) = detail_top {
            main = main.child(top);
        }
        main = main.child(detail);

        // Fixed-height status line so the page does not jump when it changes.
        let (status_text, status_color) = if self.status.is_empty() {
            (
                "Ready · local map, nothing leaves this machine".to_string(),
                DIM,
            )
        } else {
            (
                self.status.clone(),
                if self.status_bad { RED } else { GREEN },
            )
        };
        main = main.child(
            div()
                .flex_none()
                .h(px(28.))
                .flex()
                .items_center()
                .border_t_1()
                .border_color(rgb(BORDER))
                .text_sm()
                .text_color(rgb(status_color))
                .truncate()
                .child(status_text),
        );

        let mut root = div()
            .id("root")
            .relative()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .flex()
            .flex_row()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .font_family(UI_FONT)
            .child(sidebar)
            .child(main);
        if let Some(m) = modal {
            root = root.child(m);
        }
        root
    }
}

fn main() {
    application().run(|cx: &mut App| {
        cx.on_window_closed(|cx, _window_id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1240.), px(860.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(1040.), px(680.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("ProjMap".into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| ProjMapApp::new(window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::{
        ACCENT, DAY, DIM, GREEN, MainTab, PALETTE_ROWS, RED, RemoveConfirm, SortMode, ViewKind,
        YELLOW, accepts_text_input_char, clamp_palette_index, cmd_start_args, cmd_terminal_args,
        explorer_arg, frecent_score, freebuff_empty_line, freebuff_list_shown, fuzzy_match_chars,
        matches_view, needs_hand, palette_position_label, palette_results_for, palette_window,
        push_query_chars, status_info, visible_projects_for, wt_chat_args, wt_terminal_args,
    };

    /// Show args as the Windows command line: empty args become `""` and
    /// args with spaces are wrapped in quotes (no test path has quotes or a
    /// trailing backslash, so this matches `std::process::Command`).
    fn win_line(args: &[String]) -> String {
        args.iter()
            .map(|a| {
                if a.is_empty() {
                    "\"\"".to_string()
                } else if a.contains(' ') {
                    format!("\"{a}\"")
                } else {
                    a.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn text_input_accepts_full_paths_and_home_shortcuts() {
        for c in "C:\\Users\\José\\My Projects (2026) & more\\c++".chars() {
            assert!(accepts_text_input_char(c), "must accept {c:?}");
        }
        for c in "~/\\-_. ".chars() {
            assert!(accepts_text_input_char(c), "must accept {c:?}");
        }
        for c in ['\n', '\r', '\t', '\0', '\u{7f}'] {
            assert!(!accepts_text_input_char(c), "must reject {c:?}");
        }
    }

    #[test]
    fn query_input_accepts_full_names_and_windows_paths() {
        let mut q = String::new();
        assert!(push_query_chars(&mut q, "C:\\work\\café (app) & co", 48));
        assert_eq!(q, "C:\\work\\café (app) & co");
        let mut ctl = String::from("ok");
        assert!(!push_query_chars(&mut ctl, "\n\t\u{7f}", 48));
        assert_eq!(ctl, "ok");
        let mut limited = String::new();
        push_query_chars(&mut limited, "abcdef", 4);
        assert_eq!(limited, "abcd");
    }

    #[test]
    fn palette_matches_windows_path_with_accent_and_punctuation() {
        let projects = vec![project("café app", "C:\\work\\café (app) & co", 0, 0)];
        let hits = palette_results_for(&projects, "c:\\work\\café (app)", 10_000);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "café app");
    }

    #[test]
    fn freebuff_list_only_shows_on_freebuff_tab() {
        assert!(!freebuff_list_shown(MainTab::Projects, 0));
        assert!(!freebuff_list_shown(MainTab::Projects, 3));
        assert!(freebuff_list_shown(MainTab::Freebuff, 0));
        assert!(freebuff_list_shown(MainTab::Freebuff, 3));
    }

    #[test]
    fn freebuff_tab_is_a_real_view_with_its_own_empty_line() {
        assert!(MainTab::Projects.shows_projects());
        assert!(!MainTab::Projects.shows_freebuff());
        assert!(!MainTab::Freebuff.shows_projects());
        assert!(MainTab::Freebuff.shows_freebuff());
        assert_eq!(MainTab::Projects.label(), "Projects");
        assert_eq!(MainTab::Freebuff.label(), "Freebuff");
        assert!(freebuff_empty_line().contains("state.json"));
        assert!(freebuff_empty_line().contains("Freebuff Desktop"));
    }

    #[test]
    fn palette_window_keeps_selected_row_visible() {
        assert_eq!(PALETTE_ROWS, 7);
        assert_eq!(palette_window(10, 0, 7), 0..7);
        assert_eq!(palette_window(10, 6, 7), 0..7);
        assert_eq!(palette_window(10, 7, 7), 1..8);
        assert_eq!(palette_window(10, 9, 7), 3..10);
        assert_eq!(palette_window(3, 2, 7), 0..3);
        assert_eq!(palette_window(0, 0, 7), 0..0);
        assert_eq!(palette_window(10, 99, 7), 3..10);
        assert_eq!(clamp_palette_index(0, 99), 0);
        assert_eq!(clamp_palette_index(3, 99), 2);
        assert_eq!(palette_position_label(10, 9, 7), "4-10 of 10");
        assert_eq!(palette_position_label(3, 2, 7), "1-3 of 3");
        assert_eq!(palette_position_label(0, 0, 7), "no matches");
    }

    #[test]
    fn remove_confirm_arms_cancels_and_takes_plain_message() {
        let mut confirm = RemoveConfirm::default();
        assert!(confirm.message().is_empty());
        assert!(confirm.take().is_none());
        let msg = confirm.arm("C:/work/demo", "demo");
        assert_eq!(
            msg,
            "Remove demo from the map? Its folder and files on disk stay untouched."
        );
        assert_eq!(confirm.message(), msg);
        confirm.cancel();
        assert!(confirm.message().is_empty());
        assert!(confirm.take().is_none());
        confirm.arm("C:/work/demo", "demo");
        assert_eq!(
            confirm.take(),
            Some(("C:/work/demo".to_string(), "demo".to_string()))
        );
        assert!(confirm.take().is_none());
    }

    #[test]
    fn wt_calls_real_new_windows_for_chat_and_terminal() {
        let path = r"C:\Users\Me\My Projects\app";

        let raw = wt_chat_args(path);
        let chat: Vec<&str> = raw.iter().map(String::as_str).collect();
        assert_eq!(&chat[..5], &["-w", "new", "new-tab", "-d", path][..]);
        assert_eq!(&chat[5..], &["cmd.exe", "/K", "freebuff"][..]);
        assert_eq!(
            win_line(&raw),
            r#"-w new new-tab -d "C:\Users\Me\My Projects\app" cmd.exe /K freebuff"#
        );

        let raw = wt_terminal_args(path);
        let term: Vec<&str> = raw.iter().map(String::as_str).collect();
        assert_eq!(&term[..5], &["-w", "new", "new-tab", "-d", path][..]);
        assert_eq!(term.len(), 5);
    }

    #[test]
    fn cmd_start_fallback_quotes_paths_with_spaces() {
        let path = r"C:\Users\Me\My Projects\app";
        let raw = cmd_terminal_args(path);
        let args: Vec<&str> = raw.iter().map(String::as_str).collect();
        assert_eq!(
            &args[..7],
            &["/C", "start", "", "cmd.exe", "/K", "cd", "/d"][..]
        );
        assert_eq!(args[7], path);
        assert_eq!(
            win_line(&raw),
            r#"/C start "" cmd.exe /K cd /d "C:\Users\Me\My Projects\app""#
        );

        let plain = cmd_start_args("freebuff", &[]);
        assert_eq!(win_line(&plain), r#"/C start "" freebuff"#);
    }

    #[test]
    fn explorer_gets_one_quoted_arg_for_folders_and_urls() {
        assert_eq!(
            explorer_arg(r"C:\Users\Me\My Projects\app"),
            r#""C:\Users\Me\My Projects\app""#
        );
        assert_eq!(
            explorer_arg("https://github.com/me/demo"),
            r#""https://github.com/me/demo""#
        );
        assert_eq!(
            explorer_arg("  https://github.com/me/demo?a=1&b=2  "),
            r#""https://github.com/me/demo?a=1&b=2""#
        );
    }

    fn project(name: &str, path: &str, visits: u64, last: u64) -> crate::projects::Project {
        crate::projects::Project {
            name: name.into(),
            path: path.into(),
            created_unix: 0,
            visits,
            last_opened_unix: last,
            missing: false,
        }
    }

    fn healthy(health: u32, recent: u64) -> crate::stats::ProjectStats {
        let mut s = crate::stats::empty_project_stats();
        s.is_repo = true;
        s.all_ok = true;
        s.commits = 3;
        s.recent_commits = recent;
        s.health = health;
        s
    }

    #[test]
    fn views_filter_by_needs_help_roll_and_rest() {
        use crate::stats::ProjectStats;
        use std::collections::HashMap;
        let projects = vec![
            project("alpha", "C:/work/alpha", 0, 0),
            project("beta", "C:/work/beta", 0, 0),
            project("gamma", "C:/work/gamma", 0, 0),
            project("delta", "C:/work/delta", 0, 0),
        ];
        let mut stats: HashMap<String, ProjectStats> = HashMap::new();
        stats.insert("C:/work/alpha".into(), healthy(80, 2));
        let mut beta = healthy(70, 0);
        beta.dirty = true;
        stats.insert("C:/work/beta".into(), beta);
        let mut gamma = healthy(20, 0);
        gamma.all_ok = false;
        stats.insert("C:/work/gamma".into(), gamma);
        stats.insert("C:/work/delta".into(), healthy(60, 0));

        assert!(needs_hand(&stats["C:/work/beta"]));
        assert!(needs_hand(&stats["C:/work/gamma"]));
        assert!(!needs_hand(&stats["C:/work/alpha"]));
        assert!(!needs_hand(&stats["C:/work/delta"]));
        assert!(matches_view(ViewKind::All, &stats["C:/work/beta"]));
        assert!(matches_view(ViewKind::NeedsHelp, &stats["C:/work/gamma"]));
        assert!(!matches_view(ViewKind::OnRoll, &stats["C:/work/beta"]));
        assert!(matches_view(ViewKind::OnRoll, &stats["C:/work/alpha"]));
        assert!(matches_view(ViewKind::Resting, &stats["C:/work/delta"]));
        assert!(!matches_view(ViewKind::Resting, &stats["C:/work/beta"]));

        let names = |view: ViewKind| -> Vec<String> {
            visible_projects_for(&projects, &stats, view, SortMode::Name, "", 10_000)
                .into_iter()
                .map(|p| p.name)
                .collect()
        };
        assert_eq!(names(ViewKind::All), ["alpha", "beta", "delta", "gamma"]);
        assert_eq!(names(ViewKind::NeedsHelp), ["beta", "gamma"]);
        assert_eq!(names(ViewKind::OnRoll), ["alpha"]);
        assert_eq!(names(ViewKind::Resting), ["delta"]);
    }

    #[test]
    fn visible_projects_search_sort_and_palette_use_frecency() {
        use crate::stats::ProjectStats;
        use std::collections::HashMap;
        let projects = vec![
            project("beta app", "C:/work/beta", 1, 0),
            project("alpha", "C:/work/alpha", 0, 9_500),
            project("zeta", "C:/work/zeta", 2, 1_000),
        ];
        let mut stats: HashMap<String, ProjectStats> = HashMap::new();
        stats.insert("C:/work/alpha".into(), healthy(50, 1));
        stats.insert("C:/work/beta".into(), healthy(70, 1));
        stats.insert("C:/work/zeta".into(), healthy(90, 1));
        let names = |sort: SortMode| -> Vec<String> {
            visible_projects_for(&projects, &stats, ViewKind::All, sort, "", 10_000)
                .into_iter()
                .map(|p| p.name)
                .collect()
        };
        assert_eq!(names(SortMode::Name), ["alpha", "beta app", "zeta"]);
        assert_eq!(names(SortMode::Health), ["zeta", "beta app", "alpha"]);
        assert_eq!(names(SortMode::Recent), ["zeta", "alpha", "beta app"]);

        let searched = visible_projects_for(
            &projects,
            &stats,
            ViewKind::All,
            SortMode::Name,
            "alp",
            10_000,
        );
        assert_eq!(searched.len(), 1);
        assert_eq!(searched[0].name, "alpha");
        assert!(fuzzy_match_chars(&[], "anything"));
        assert!(fuzzy_match_chars(&['a', 'p'], "alpha"));
        assert!(!fuzzy_match_chars(&['x', 'p'], "alpha"));

        let palette: Vec<String> = palette_results_for(&projects, "", 10_000)
            .into_iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(palette, ["zeta", "alpha", "beta app"]);
        let by_path = palette_results_for(&projects, "work/beta", 10_000);
        assert_eq!(by_path.len(), 1);
        assert_eq!(by_path[0].name, "beta app");
    }

    #[test]
    fn list_search_matches_windows_path_and_accented_folder() {
        use crate::stats::ProjectStats;
        use std::collections::HashMap;
        let projects = vec![
            project("demo", r"C:\work\My Projects\demo", 0, 0),
            project("café app", r"C:\work\café (app) & co", 0, 0),
        ];
        let mut stats: HashMap<String, ProjectStats> = HashMap::new();
        stats.insert(r"C:\work\My Projects\demo".into(), healthy(50, 1));
        stats.insert(r"C:\work\café (app) & co".into(), healthy(60, 1));
        let find = |q: &str| -> Vec<String> {
            visible_projects_for(&projects, &stats, ViewKind::All, SortMode::Name, q, 10_000)
                .into_iter()
                .map(|p| p.name)
                .collect()
        };
        assert_eq!(find(r"c:\work\my projects"), ["demo"]);
        assert_eq!(find(r"café (app) &"), ["café app"]);
        assert_eq!(find(r"work\demo"), ["demo"]);
        assert_eq!(find("nomatch"), Vec::<String>::new());
        assert_eq!(find("dem"), ["demo"]);
    }

    #[test]
    fn frecency_bands_and_status_lines_are_plain() {
        let now = 10_000_000;
        let p = |visits, last| project("p", "p", visits, last);
        assert_eq!(frecent_score(&p(0, 0), now), 0.0);
        assert_eq!(frecent_score(&p(1, 0), now), 3.0);
        assert_eq!(frecent_score(&p(0, now - 100), now), 6.0);
        assert_eq!(frecent_score(&p(0, now - 7200), now), 4.0);
        assert_eq!(frecent_score(&p(0, now - 2 * DAY), now), 2.0);
        assert_eq!(frecent_score(&p(0, now - 10 * DAY), now), 0.5);
        assert_eq!(frecent_score(&p(0, now - 40 * DAY), now), 0.0);

        let mut s = crate::stats::empty_project_stats();
        assert_eq!(
            status_info(&s),
            (
                "No git repo".into(),
                RED,
                "Fix structure to start one.".into()
            )
        );
        s.is_repo = true;
        assert_eq!(status_info(&s).0, "Needs setup");
        assert_eq!(status_info(&s).1, RED);
        s.all_ok = true;
        s.dirty = true;
        assert_eq!(status_info(&s).0, "Uncommitted changes");
        assert_eq!(status_info(&s).1, YELLOW);
        s.dirty = false;
        assert_eq!(
            status_info(&s),
            ("Just born".into(), ACCENT, "Make your first commit.".into())
        );
        s.commits = 1;
        s.recent_commits = 1;
        s.has_github = true;
        assert_eq!(
            status_info(&s),
            (
                "Active this week".into(),
                GREEN,
                "Nothing needs you. Keep shipping!".into()
            )
        );
        s.has_github = false;
        assert_eq!(status_info(&s).2, "Connect GitHub when you are ready.");
        s.recent_commits = 0;
        assert_eq!(
            status_info(&s),
            (
                "Resting".into(),
                DIM,
                "No commits for 14 days. Say hello!".into()
            )
        );
    }
}
