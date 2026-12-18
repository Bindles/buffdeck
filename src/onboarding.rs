#![allow(dead_code)]
//! First-run onboarding checklist and the HELP message reference.
//!
//! The checklist rows drive the DECK first-run card; the HELP rows drive the
//! message reference in the F1 overlay. Both are plain data so unit tests cover
//! them without the UI.

/// One step of the first-run checklist, in the order the user does them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    CliInstalled,
    SignedIn,
    FolderSet,
    FirstSession,
}

impl Step {
    pub fn label(self) -> &'static str {
        match self {
            Step::CliInstalled => "CLI installed",
            Step::SignedIn => "Account signed in",
            Step::FolderSet => "Working folder set",
            Step::FirstSession => "First session started",
        }
    }

    pub fn action_label(self) -> &'static str {
        match self {
            Step::CliInstalled => "INSTALL CLI",
            Step::SignedIn => "SIGN IN",
            Step::FolderSet => "SET FOLDER",
            Step::FirstSession => "START SESSION",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Step::CliInstalled => 0,
            Step::SignedIn => 1,
            Step::FolderSet => 2,
            Step::FirstSession => 3,
        }
    }

    pub fn all() -> &'static [Step] {
        &[
            Step::CliInstalled,
            Step::SignedIn,
            Step::FolderSet,
            Step::FirstSession,
        ]
    }
}

/// One rendered checklist row: done flag, whether it is the next action, and
/// a short detail line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepRow {
    pub step: Step,
    pub done: bool,
    pub next: bool,
    pub detail: String,
}

fn detail_for(step: Step, done: bool) -> String {
    match (step, done) {
        (Step::CliInstalled, true) => "Freebuff CLI found".to_string(),
        (Step::CliInstalled, false) => "Freebuff CLI not found yet".to_string(),
        (Step::SignedIn, true) => "At least one account is signed in".to_string(),
        (Step::SignedIn, false) => "No account signed in yet".to_string(),
        (Step::FolderSet, true) => "Working folder is set".to_string(),
        (Step::FolderSet, false) => "Working folder is not set".to_string(),
        (Step::FirstSession, true) => "A session has started".to_string(),
        (Step::FirstSession, false) => "No session started yet".to_string(),
    }
}

/// Build the 4-step checklist. Only the first step that is not done is marked
/// `next`; when every step is done no row is `next`.
pub fn checklist(
    cli_installed: bool,
    any_logged_in: bool,
    folder_set: bool,
    any_session: bool,
) -> Vec<StepRow> {
    let done = [cli_installed, any_logged_in, folder_set, any_session];
    let first_open = done.iter().position(|d| !*d);
    Step::all()
        .iter()
        .enumerate()
        .map(|(i, step)| StepRow {
            step: *step,
            done: done[i],
            next: first_open == Some(i),
            detail: detail_for(*step, done[i]),
        })
        .collect()
}

/// The welcome checklist shows only on a fresh start: not dismissed before, no
/// account signed in, and no session running.
pub fn should_show_welcome(seen_welcome: bool, any_logged_in: bool, any_session: bool) -> bool {
    !seen_welcome && !any_logged_in && !any_session
}

/// Short progress label for the checklist header, for example `2 of 4 done`.
pub fn progress_text(rows: &[StepRow]) -> String {
    let done = rows.iter().filter(|r| r.done).count();
    format!("{} of {} done", done, rows.len())
}

/// One-page message reference for the HELP overlay: (title, one-line detail).
/// Up to date with `buffdeck-msg help`.
pub fn help_message_reference() -> Vec<(String, String)> {
    let rows: &[(&str, &str)] = &[
        (
            "buffdeck-msg list",
            "Show targets, pending, dropped, and recent replies. Add --thread <tid> for one thread's timeline.",
        ),
        (
            "buffdeck-msg ask <target> <text>",
            "Send and wait for the reply (--timeout N, --hold N, --with-context). Prints #<id> thread <tid>.",
        ),
        (
            "buffdeck-msg send <target> <text>",
            "Send without waiting; the reply arrives later (--hold N, --with-context).",
        ),
        (
            "buffdeck-msg reply <id> <text>",
            "Answer a message you received; stays in the same thread.",
        ),
        (
            "buffdeck-msg followup <id> <text>",
            "Send another message in the same thread. --new starts a new thread.",
        ),
        (
            "buffdeck-msg retry <id>",
            "Send a dropped message again with a new id.",
        ),
        (
            "buffdeck-msg cancel <id>",
            "Stop waiting for a pending or queued message and drop it.",
        ),
        (
            "buffdeck-msg team list",
            "Show named teams (@name = a3,a4,PC-B/a2). team add <name> <targets> saves one (up to 12 targets); team rm <name> removes it.",
        ),
        (
            "Targets",
            "a1..a4, an account label, PC/aN, a PC name, a project folder name, @team, or a comma list like a2,a3.",
        ),
        (
            "States",
            "pending/queued (waiting), answered (reply saved), dropped (with reason), retried (sent again).",
        ),
        (
            "Hold and backoff",
            "Messages to an unreachable PC retry at 5s, 15s, 45s, 2m, 5m until the hold time ends (default 60m), then expire.",
        ),
        (
            "--with-context",
            "Adds a short handoff block: sender account, folder, chat title, last prompt, last reply.",
        ),
        (
            "Pairing",
            "Other PCs need SHARE ON LAN and one-time pairing from CONFIG \u{2192} FLEET \u{2192} PAIR PC or buffdeck-msg pair-show / pair.",
        ),
    ];
    rows.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checklist_marks_first_open_step_as_next() {
        let rows = checklist(false, false, false, false);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].step, Step::CliInstalled);
        assert!(!rows[0].done);
        assert!(rows[0].next, "fresh start points at the CLI step");
        assert!(rows[1..].iter().all(|r| !r.next));
        assert!(rows.iter().all(|r| !r.done));

        let rows = checklist(true, false, true, false);
        let done: Vec<bool> = rows.iter().map(|r| r.done).collect();
        assert_eq!(done, vec![true, false, true, false]);
        let next: Vec<bool> = rows.iter().map(|r| r.next).collect();
        assert_eq!(next, vec![false, true, false, false]);
        assert_eq!(rows[1].step, Step::SignedIn);
        assert_eq!(rows[1].detail, "No account signed in yet");
        assert_eq!(rows[0].detail, "Freebuff CLI found");

        let rows = checklist(true, true, true, false);
        assert_eq!(
            rows.iter().position(|r| r.next),
            Some(3),
            "last open step is next"
        );

        let rows = checklist(true, true, true, true);
        assert!(rows.iter().all(|r| r.done));
        assert!(rows.iter().all(|r| !r.next), "nothing is next when done");
    }

    #[test]
    fn step_metadata_order_and_labels() {
        let all = Step::all();
        assert_eq!(all.len(), 4);
        for (i, s) in all.iter().enumerate() {
            assert_eq!(s.index(), i);
            assert!(!s.label().is_empty());
            assert!(!s.action_label().is_empty());
        }
        assert_eq!(all[0], Step::CliInstalled);
    }

    #[test]
    fn welcome_shows_only_on_fresh_start() {
        assert!(should_show_welcome(false, false, false));
        assert!(!should_show_welcome(true, false, false));
        assert!(!should_show_welcome(false, true, false));
        assert!(!should_show_welcome(false, false, true));
        assert!(!should_show_welcome(true, true, true));
    }

    #[test]
    fn progress_text_counts_done_rows() {
        let rows = checklist(true, false, false, false);
        assert_eq!(progress_text(&rows), "1 of 4 done");
        let rows = checklist(true, true, true, true);
        assert_eq!(progress_text(&rows), "4 of 4 done");
        let rows = checklist(false, false, false, false);
        assert_eq!(progress_text(&rows), "0 of 4 done");
    }

    #[test]
    fn help_reference_covers_commands_targets_and_states() {
        let rows = help_message_reference();
        assert!(rows.len() >= 10);
        let text = rows
            .iter()
            .map(|(k, v)| format!("{} {}", k, v))
            .collect::<Vec<_>>()
            .join("\n");
        for needle in [
            "ask",
            "send",
            "reply",
            "followup",
            "retry",
            "cancel",
            "team",
            "list",
            "@team",
            "a1..a4",
            "PC/aN",
            "pending",
            "answered",
            "dropped",
            "retried",
            "--with-context",
            "--hold",
        ] {
            assert!(
                text.contains(needle),
                "help reference must mention {}",
                needle
            );
        }
        assert!(rows.iter().all(|(k, v)| !k.is_empty() && !v.is_empty()));
    }
}
