//! Task records, limits and priority helpers for the autopilot task store.

use serde::{Deserialize, Serialize};

/// Most tasks kept in the file.
pub const MAX_TASKS: usize = 500;
/// Longest task title.
pub const MAX_TITLE_CHARS: usize = 200;
/// Longest task detail.
pub const MAX_DETAIL_CHARS: usize = 2000;
/// Longest task result.
pub const MAX_RESULT_CHARS: usize = 2000;
/// A task is dispatched at most this many times; after that it stays pending
/// for a human to look at.
pub const MAX_TASK_TRIES: u32 = 3;
/// A claimed task whose worker has not finished it within this time (and is
/// not working) is put back into the queue.
pub const TASK_LEASE_MS: i64 = 60 * 60 * 1000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub detail: String,
    #[serde(default)]
    pub project: String,
    pub status: String,
    #[serde(default)]
    pub account: String,
    /// Time the task was claimed for `account` (0 when not claimed).
    #[serde(default)]
    pub claimed_at: i64,
    /// Why this account was picked (for example "lowest usage today").
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub result: String,
    #[serde(default)]
    pub from: String,
    /// `high`, `normal` or `low`. `task next` picks high first, then oldest.
    #[serde(default = "default_priority")]
    pub priority: String,
    #[serde(default)]
    pub tries: u32,
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    /// Optional build loop id when this task belongs to a build.
    #[serde(default)]
    pub build_id: String,
    /// Stage in a build: empty for normal work, or `plan`, `build`, `review`.
    #[serde(default)]
    pub stage: String,
    /// Working folder for this task (used by the verify command and prompt).
    #[serde(default)]
    pub folder: String,
    /// Shell command BuffDeck runs in `folder` after the worker closes the task.
    #[serde(default)]
    pub verify: String,
    /// Task ids that must be done and verified before this task can start.
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// External origin key, for example `a2a:<message id>`. Used for dedupe.
    #[serde(default)]
    pub source: String,
    /// Verify state: "", "pending", "passed" or "failed".
    #[serde(default)]
    pub check_state: String,
    /// One-line output from the last verify run.
    #[serde(default)]
    pub check: String,
    #[serde(default)]
    pub verified_at: i64,
    /// Recent verify runs for this task, oldest first (max `MAX_CHECK_RUNS`).
    #[serde(default)]
    pub checks: Vec<CheckRun>,
    /// Last time a capped recovery pass reopened this task (0 when never).
    #[serde(default)]
    pub recovered_at: i64,
    /// Number of capped recovery passes that reopened this task.
    #[serde(default)]
    pub recoveries: u32,
}

/// One verify run kept as evidence for reports and the UI.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckRun {
    #[serde(default)]
    pub at: i64,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub output: String,
}

/// Most verify runs kept on one task.
pub const MAX_CHECK_RUNS: usize = 8;

/// Longest verify command.
pub const MAX_VERIFY_CMD_CHARS: usize = 300;
/// Longest task folder path.
pub const MAX_FOLDER_CHARS: usize = 500;
/// Longest source key.
pub const MAX_SOURCE_CHARS: usize = 120;
/// Most dependencies one task may have.
pub const MAX_DEPENDS_ON: usize = 20;
/// Longest stored verify output.
pub const MAX_CHECK_CHARS: usize = 1200;

/// Fields for creating a task. `Default` gives a normal task; build loop and
/// a2a bridge callers fill the extra fields.
#[derive(Clone, Debug, Default)]
pub struct NewTask {
    pub title: String,
    pub detail: String,
    pub project: String,
    pub from: String,
    pub priority: String,
    pub build_id: String,
    pub stage: String,
    pub folder: String,
    pub verify: String,
    pub depends_on: Vec<String>,
    pub source: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct TasksFile {
    #[serde(default)]
    pub(super) next: u64,
    #[serde(default)]
    pub(super) tasks: Vec<Task>,
}

fn default_priority() -> String {
    "normal".into()
}

/// Clean a task priority: `high`, `normal` or `low`; anything else is `normal`.
pub fn clean_priority(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "high" | "h" | "urgent" | "1" => "high".into(),
        "low" | "l" | "3" => "low".into(),
        _ => "normal".into(),
    }
}

pub(super) fn priority_rank(p: &str) -> u8 {
    match p {
        "high" => 0,
        "low" => 2,
        _ => 1,
    }
}

pub(super) fn one_line(raw: &str, max: usize) -> String {
    crate::control::truncate_chars(&crate::control::collapse_text(raw), max)
}
