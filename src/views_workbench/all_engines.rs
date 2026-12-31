//! WORKBENCH "ALL ENGINES" card: one reading place for projects, what changed
//! and recent activity from Freebuff Desktop, Freebuff CLI and freecode across
//! paired PCs.
//!
//! Data comes from `crate::workspace_sync::merged_index` (this PC's index plus
//! cached peer indexes), refreshed from `wb_poll` every `AE_REFRESH_MS`. This
//! file only formats and renders that read-only data; it sends nothing.

use super::*;
use crate::project_index::{
    ActivityRow, ChangedFile, ENGINE_FREEBUFF_CLI, ENGINE_FREEBUFF_DESKTOP, ENGINE_FREECODE,
    EngineSlice, ProjectEntry, WorkspaceIndex,
};

/// How often `wb_poll` rebuilds the unified index (milliseconds).
pub(super) const AE_REFRESH_MS: i64 = 120_000;

static AE_INFLIGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static AE_RESULT: std::sync::LazyLock<std::sync::Mutex<Option<WorkspaceIndex>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(None));

/// Rebuild the unified index on a worker thread. One run at a time.
pub(super) fn spawn_index_refresh(now: i64) {
    if AE_INFLIGHT.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(move || {
        let index = crate::workspace_sync::merged_index(now);
        if let Ok(mut g) = AE_RESULT.lock() {
            *g = Some(index);
        }
        AE_INFLIGHT.store(false, std::sync::atomic::Ordering::Release);
    });
}

/// Take a finished index refresh, if one is ready.
pub(super) fn take_index_result() -> Option<WorkspaceIndex> {
    AE_RESULT.lock().ok().and_then(|mut g| g.take())
}
/// Projects shown before the SHOW ALL toggle.
const AE_PROJECTS_COLLAPSED: usize = 6;
/// Newest activity rows shown.
const AE_ACTIVITY_ROWS: usize = 10;
/// Changed files shown per project row.
const AE_CHANGED_ROWS: usize = 3;

/// Short engine tag: `CLI`, `DESKTOP`, `FREECODE` (or `OTHER`).
pub(super) fn engine_label(engine: &str) -> &'static str {
    match engine.trim() {
        ENGINE_FREEBUFF_CLI => "CLI",
        ENGINE_FREEBUFF_DESKTOP => "DESKTOP",
        ENGINE_FREECODE => "FREECODE",
        _ => "OTHER",
    }
}

/// Distinct known engine tags for one project, first-seen order, at most 3.
pub(super) fn engine_tags(engines: &[EngineSlice]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for e in engines {
        let label = engine_label(&e.engine);
        if label != "OTHER" && !out.contains(&label) {
            out.push(label);
        }
    }
    out.truncate(3);
    out
}

/// Short activity kind label.
pub(super) fn kind_label(kind: &str) -> &'static str {
    match kind.trim() {
        "chat" => "chat",
        "thread" => "thread",
        "session" => "session",
        _ => "activity",
    }
}

/// Clean one line of user text; empty becomes `(untitled)`.
pub(super) fn clean_title(raw: &str, max_chars: usize) -> String {
    let line = one_line(raw, max_chars.max(2));
    if line.is_empty() {
        "(untitled)".to_string()
    } else {
        line
    }
}

/// Project name with a folder-name fallback from its path.
pub(super) fn project_title(project: &ProjectEntry) -> String {
    let name = project.name.trim();
    if !name.is_empty() {
        return clean_title(name, 36);
    }
    let trimmed = project.path.trim().trim_end_matches(['/', '\\']);
    let base = trimmed.rsplit(['/', '\\']).next().unwrap_or("").trim();
    if base.is_empty() {
        "(unnamed project)".to_string()
    } else {
        clean_title(base, 36)
    }
}

/// Compact age: `now`, `5m`, `2h`, `6d`, `99d+`; zero/negative time gives `—`.
pub(super) fn rel_time(at_ms: i64, now_ms: i64) -> String {
    if at_ms <= 0 {
        return "—".to_string();
    }
    let d = now_ms.saturating_sub(at_ms);
    if d < 60_000 {
        "now".to_string()
    } else if d < 3_600_000 {
        format!("{}m", d / 60_000)
    } else if d < 86_400_000 {
        format!("{}h", d / 3_600_000)
    } else {
        let days = d / 86_400_000;
        if days >= 99 {
            "99d+".to_string()
        } else {
            format!("{days}d")
        }
    }
}

/// True when a row belongs to a different PC than the home PC. An explicit
/// `remote` flag wins; otherwise compare non-empty names.
pub(super) fn is_other_pc(pc: &str, home_pc: &str, remote: bool) -> bool {
    let pc = pc.trim();
    if pc.is_empty() {
        return false;
    }
    if remote {
        return true;
    }
    let home = home_pc.trim();
    !home.is_empty() && pc != home
}

/// Header pill: `HOME <PC>` (or `HOME` alone when the PC name is empty).
pub(super) fn home_label(pc: &str) -> String {
    let name = one_line(pc, 18);
    if name.is_empty() {
        "HOME".to_string()
    } else {
        format!("HOME {}", name)
    }
}

/// Header counts pill.
pub(super) fn counts_label(projects: usize, activity: usize) -> String {
    let word = if projects == 1 { "project" } else { "projects" };
    format!("{projects} {word} · {activity} activity")
}

/// One-line branch, dirty count and last commit summary.
pub(super) fn git_line(
    branch: &str,
    dirty: usize,
    last_commit: &str,
    last_commit_ms: i64,
    now_ms: i64,
) -> String {
    let branch = one_line(branch, 32);
    if branch.is_empty() {
        return if dirty > 0 {
            format!("no git · {dirty} uncommitted")
        } else {
            "no git".to_string()
        };
    }
    let dirt = if dirty == 0 {
        "clean".to_string()
    } else {
        format!("{dirty} dirty")
    };
    let commit = one_line(last_commit, 44);
    if commit.is_empty() {
        format!("{branch} · {dirt}")
    } else {
        format!(
            "{branch} · {dirt} · {} {commit}",
            rel_time(last_commit_ms, now_ms)
        )
    }
}

/// One changed file row: `M src/app.rs` (or just the path without a state).
pub(super) fn changed_text(file: &ChangedFile) -> String {
    let path = one_line(&file.path, 52);
    let path = if path.is_empty() {
        "(unknown file)".to_string()
    } else {
        path
    };
    let state = one_line(&file.state, 8);
    if state.is_empty() {
        path
    } else {
        format!("{state} {path}")
    }
}

/// Short label for a row's changed-file count.
pub(super) fn changed_count_label(n: usize) -> String {
    if n == 1 {
        "1 file".to_string()
    } else {
        format!("{n} files")
    }
}

impl AppView {
    /// Force a fresh unified index now (`ae-refresh`).
    pub(super) fn ae_refresh(&mut self, cx: &mut Context<Self>) {
        let now = now_ms();
        self.wb_ui.ae_checked_ms = now;
        self.wb_ui.ae_index = Some(crate::workspace_sync::merged_index(now));
        cx.notify();
    }

    /// Show all projects or collapse back to the first six (`ae-more`).
    pub(super) fn ae_toggle_all(&mut self, cx: &mut Context<Self>) {
        self.wb_ui.ae_show_all = !self.wb_ui.ae_show_all;
        cx.notify();
    }

    /// ALL ENGINES card: unified projects, changed files and activity.
    /// Rendered in the Freebuff center column in all widths.
    pub(super) fn wb_render_all_engines(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal();
        let now = now_ms();
        let empty = WorkspaceIndex::default();
        let idx = self.wb_ui.ae_index.as_ref().unwrap_or(&empty);
        let home_pc = idx.pc.trim().to_string();
        let show_all = self.wb_ui.ae_show_all;
        let project_count = idx.projects.len();
        let activity_count = idx.timeline.len();
        let tag_color = |label: &str| match label {
            "CLI" => p.lime,
            "DESKTOP" => p.cyan,
            "FREECODE" => p.violet,
            _ => p.muted,
        };

        let mut card = div()
            .id("all-engines")
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .p_3()
            .rounded(px(12.))
            .border_1()
            .border_color(hx(p.border))
            .bg(hx(p.panel))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .w_full()
                    .child(section_label("ALL ENGINES", p.muted))
                    .child(pill(home_label(&home_pc), p.lime, 0.10, p.lime))
                    .child(pill(
                        counts_label(project_count, activity_count),
                        p.muted,
                        0.10,
                        p.muted,
                    ))
                    .child(div().flex_1())
                    .child(
                        button_base("ae-refresh", "REFRESH", p.cyan, false).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.ae_refresh(cx);
                            },
                        )),
                    ),
            );
        if project_count == 0 && activity_count == 0 {
            return card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child("No projects yet. Open a folder in CODE or start a chat in any engine."),
            );
        }
        // Projects: name, PC chip for paired PCs, engine tags, git line and
        // up to three changed files.
        if project_count > 0 {
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(section_label("PROJECTS · WHAT CHANGED", p.muted)),
            );
            let mut rows = div().flex().flex_col().gap_1().w_full();
            let limit = if show_all {
                project_count
            } else {
                project_count.min(AE_PROJECTS_COLLAPSED)
            };
            for project in idx.projects.iter().take(limit) {
                let other_pc = is_other_pc(&project.pc, &home_pc, project.remote);
                let mut row = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .min_w_0()
                    .p_2()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(hx(p.border))
                    .bg(hx(p.bg_deep))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .w_full()
                            .min_w_0()
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(11.))
                                    .text_color(hx(p.text))
                                    .child(project_title(project)),
                            )
                            .when(other_pc, |e| {
                                e.child(pill(
                                    format!("PC {}", one_line(&project.pc, 14)),
                                    p.amber,
                                    0.10,
                                    p.amber,
                                ))
                            })
                            .children(engine_tags(&project.engines).into_iter().map(|label| {
                                pill(label, tag_color(label), 0.10, tag_color(label))
                            })),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.muted))
                            .whitespace_normal()
                            .child(git_line(
                                &project.branch,
                                project.dirty,
                                &project.last_commit,
                                project.last_commit_ms,
                                now,
                            )),
                    );
                if project.changed.is_empty() {
                    row = row.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.faint))
                            .child("clean"),
                    );
                } else {
                    for file in project.changed.iter().take(AE_CHANGED_ROWS) {
                        row = row.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.text_soft))
                                .overflow_hidden()
                                .child(changed_text(file)),
                        );
                    }
                    let extra = project.changed.len().saturating_sub(AE_CHANGED_ROWS);
                    if extra > 0 {
                        row = row.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.faint))
                                .child(format!("+{extra} more")),
                        );
                    }
                }
                rows = rows.child(row);
            }
            card = card.child(rows);
            if project_count > AE_PROJECTS_COLLAPSED {
                card = card.child(
                    button_base(
                        "ae-more",
                        if show_all {
                            "SHOW LESS".to_string()
                        } else {
                            format!("SHOW ALL ({project_count})")
                        },
                        p.cyan,
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.ae_toggle_all(cx);
                    })),
                );
            }
        }
        // Recent activity across engines (already sorted newest first).
        card = card.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(section_label("RECENT ACTIVITY", p.muted))
                .child(pill(format!("{activity_count}"), p.muted, 0.10, p.muted)),
        );
        if activity_count == 0 {
            card = card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .child("No activity recorded yet."),
            );
        } else {
            let mut rows = div().flex().flex_col().gap_1().w_full();
            for act in idx.timeline.iter().take(AE_ACTIVITY_ROWS) {
                rows = rows.child(ae_activity_row(act, &home_pc, now, &tag_color));
            }
            card = card.child(rows);
        }
        card.child(
            div()
                .text_size(px(10.))
                .text_color(hx(p.muted))
                .whitespace_normal()
                .child(
                    "Read-only view: Freebuff CLI, Freebuff Desktop and freecode.sh on this PC, plus cached indexes from paired PCs. Refreshes every 8 s.",
                ),
        )
    }
}

/// One recent-activity row: engine tag, optional PC chip, title, age, project,
/// kind, status and changed count.
fn ae_activity_row(
    act: &ActivityRow,
    home_pc: &str,
    now: i64,
    tag_color: &impl Fn(&str) -> u32,
) -> Div {
    let p = pal();
    let label = engine_label(&act.engine);
    let other_pc = is_other_pc(&act.pc, home_pc, act.remote);
    let title = clean_title(&act.title, 60);
    let project = clean_title(&act.project, 28);
    let when = rel_time(act.updated_ms, now);

    let mut meta = div()
        .flex()
        .items_center()
        .gap_2()
        .flex_wrap()
        .w_full()
        .min_w_0()
        .font_family(FONT_MONO)
        .text_size(px(9.))
        .text_color(hx(p.muted))
        .child(format!("{project} · {}", kind_label(&act.kind)));
    let status = one_line(&act.status, 20);
    if !status.is_empty() {
        let sc = if status == "working" || status == "running" {
            p.lime
        } else {
            p.muted
        };
        meta = meta.child(pill(status, sc, 0.10, sc));
    }
    if !act.changed.is_empty() {
        meta = meta.child(pill(
            changed_count_label(act.changed.len()),
            p.amber,
            0.10,
            p.amber,
        ));
    }

    div()
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .min_w_0()
        .p_2()
        .rounded(px(8.))
        .border_1()
        .border_color(hx(p.border))
        .bg(hx(p.bg_deep))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .flex_wrap()
                .w_full()
                .min_w_0()
                .child(pill(label, tag_color(label), 0.10, tag_color(label)))
                .when(other_pc, |e| {
                    e.child(pill(
                        format!("PC {}", one_line(&act.pc, 14)),
                        p.amber,
                        0.10,
                        p.amber,
                    ))
                })
                .child(
                    div()
                        .flex_1()
                        .min_w(px(120.))
                        .overflow_hidden()
                        .text_size(px(11.))
                        .text_color(hx(p.text_soft))
                        .child(title),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.faint))
                        .child(when),
                ),
        )
        .child(meta)
}

#[cfg(test)]
mod tests {
    // Import only the pure helpers: a glob import of the gpui prelude here
    // overflows the `#[test]` macro expansion.
    use super::{
        changed_count_label, changed_text, clean_title, counts_label, engine_label, engine_tags,
        git_line, home_label, is_other_pc, kind_label, project_title, rel_time,
    };
    use crate::project_index::{ChangedFile, EngineSlice, ProjectEntry};

    #[test]
    fn engine_labels_are_short_and_distinct() {
        assert_eq!(engine_label("freebuff-cli"), "CLI");
        assert_eq!(engine_label("freebuff-desktop"), "DESKTOP");
        assert_eq!(engine_label("freecode"), "FREECODE");
        assert_eq!(engine_label(" freecode "), "FREECODE");
        assert_eq!(engine_label("something-else"), "OTHER");
        assert_eq!(kind_label("chat"), "chat");
        assert_eq!(kind_label("thread"), "thread");
        assert_eq!(kind_label("session"), "session");
        assert_eq!(kind_label("weird"), "activity");
    }

    #[test]
    fn engine_tags_dedupe_and_skip_unknown() {
        let engines = vec![
            EngineSlice {
                engine: "freebuff-cli".into(),
                ..Default::default()
            },
            EngineSlice {
                engine: "freecode".into(),
                ..Default::default()
            },
            EngineSlice {
                engine: "freebuff-cli".into(),
                ..Default::default()
            },
            EngineSlice {
                engine: "mystery".into(),
                ..Default::default()
            },
            EngineSlice {
                engine: "freebuff-desktop".into(),
                ..Default::default()
            },
        ];
        assert_eq!(engine_tags(&engines), vec!["CLI", "FREECODE", "DESKTOP"]);
        assert!(engine_tags(&[]).is_empty());
    }

    #[test]
    fn relative_time_buckets() {
        let now = 1_000_000_000i64;
        assert_eq!(rel_time(0, now), "—");
        assert_eq!(rel_time(-5, now), "—");
        assert_eq!(rel_time(now + 5_000, now), "now");
        assert_eq!(rel_time(now - 59_000, now), "now");
        assert_eq!(rel_time(now - 5 * 60_000, now), "5m");
        assert_eq!(rel_time(now - 2 * 3_600_000, now), "2h");
        assert_eq!(rel_time(now - 3 * 86_400_000, now), "3d");
        assert_eq!(rel_time(1_000, 1_000 + 200 * 86_400_000), "99d+");
    }

    #[test]
    fn titles_are_cleaned_and_capped() {
        assert_eq!(clean_title("  fix\n the   build  ", 40), "fix the build");
        assert_eq!(clean_title("   \t\n ", 40), "(untitled)");
        let long = "a".repeat(80);
        let cut = clean_title(&long, 20);
        assert!(cut.ends_with('…'));
        assert!(cut.chars().count() <= 20);
        let unnamed = ProjectEntry {
            path: "/home/me/game".into(),
            ..Default::default()
        };
        assert_eq!(project_title(&unnamed), "game");
        let win = ProjectEntry {
            path: "C:\\work\\buffdeck\\".into(),
            ..Default::default()
        };
        assert_eq!(project_title(&win), "buffdeck");
        assert_eq!(project_title(&ProjectEntry::default()), "(unnamed project)");
        let named = ProjectEntry {
            name: "BuffDeck".into(),
            ..Default::default()
        };
        assert_eq!(project_title(&named), "BuffDeck");
    }

    #[test]
    fn git_summary_shows_branch_dirty_and_commit() {
        let now = 10 * 86_400_000i64;
        let line = git_line("main", 2, "add card", now - 2 * 3_600_000, now);
        assert_eq!(line, "main · 2 dirty · 2h add card");
        assert_eq!(git_line("main", 0, "", 0, now), "main · clean");
        assert_eq!(git_line("", 3, "", 0, now), "no git · 3 uncommitted");
        assert_eq!(git_line(" ", 0, "", 0, now), "no git");
    }

    #[test]
    fn changed_rows_and_counts() {
        let file = ChangedFile {
            path: "src/app/inputs.rs".into(),
            state: "M".into(),
            ..Default::default()
        };
        assert_eq!(changed_text(&file), "M src/app/inputs.rs");
        let bare = ChangedFile {
            path: "src/new.rs".into(),
            ..Default::default()
        };
        assert_eq!(changed_text(&bare), "src/new.rs");
        let none = ChangedFile::default();
        assert_eq!(changed_text(&none), "(unknown file)");
        assert_eq!(changed_count_label(0), "0 files");
        assert_eq!(changed_count_label(1), "1 file");
        assert_eq!(changed_count_label(4), "4 files");
    }

    #[test]
    fn header_helpers_and_pc_chips() {
        assert!(!is_other_pc("", "HOME-PC", false));
        assert!(!is_other_pc("HOME-PC", "HOME-PC", false));
        assert!(is_other_pc("LAPTOP", "HOME-PC", false));
        assert!(is_other_pc("laptop", "HOME-PC", true));
        assert!(!is_other_pc("LAPTOP", "", false));
        assert_eq!(home_label("HOME-PC"), "HOME HOME-PC");
        assert_eq!(home_label("  "), "HOME");
        assert_eq!(counts_label(1, 1), "1 project · 1 activity");
        assert_eq!(counts_label(3, 12), "3 projects · 12 activity");
    }
}
