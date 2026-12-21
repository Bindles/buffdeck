//! Build records, views and limits.

use crate::autopilot::Task;
use serde::{Deserialize, Serialize};

/// Most builds kept in `builds.json`.
pub const MAX_BUILDS: usize = 50;
/// Longest build title.
pub const MAX_BUILD_TITLE: usize = 200;
/// Longest build goal text.
pub const MAX_BUILD_GOAL: usize = 2000;
/// Longest verify command accepted from a build.
pub const MAX_BUILD_VERIFY: usize = 300;
/// Review passes per build when `rounds` is not given.
pub const DEFAULT_ROUNDS: u32 = 2;
/// Most review passes a build may ask for.
pub const MAX_ROUNDS: u32 = 5;
/// Default verify timeout.
pub const VERIFY_TIMEOUT_MS: u64 = 60_000;
/// Longest verify output kept on a task.
pub const MAX_VERIFY_OUTPUT: usize = 1200;

/// One build record. Status: `active`, `paused`, `done`, `failed`, `cancelled`.
/// Phase: `plan`, `work`, `review`, `done`, `failed`, `cancelled`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Build {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub goal: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub verify: String,
    #[serde(default = "default_rounds")]
    pub max_rounds: u32,
    #[serde(default)]
    pub round: u32,
    #[serde(default)]
    pub review: bool,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub plan_task_id: String,
    #[serde(default)]
    pub review_task_id: String,
    #[serde(default)]
    pub result: String,
    #[serde(default)]
    pub from: String,
    /// External origin key, for example `a2a:<message id>`. Used for linking
    /// and for publishing the build result back to the a2a thread.
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

fn default_rounds() -> u32 {
    DEFAULT_ROUNDS
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct BuildsFile {
    #[serde(default)]
    pub(super) next: u64,
    #[serde(default)]
    pub(super) builds: Vec<Build>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildProgress {
    pub total: usize,
    pub pending: usize,
    pub claimed: usize,
    pub verifying: usize,
    pub done: usize,
    pub failed: usize,
    /// Title of the task currently in hand or next in line, if any.
    pub current: String,
}

/// Result of one build state-machine step.
#[derive(Clone, Debug, Default)]
pub struct BuildTick {
    pub build: Build,
    pub changed: bool,
    pub created_task: Option<Task>,
    pub note: String,
}

/// Result of running a verify command.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VerifyOutcome {
    pub ok: bool,
    pub output: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildView {
    #[serde(flatten)]
    pub build: Build,
    pub progress: BuildProgress,
}
