//! Limits and public data types for the CODE workspace helpers.
pub const CODE_MAX_FILES: usize = 400;
pub const CODE_MAX_FILE_BYTES: usize = 200 * 1024;
/// Largest text file the CODE editor will load or save (200 KiB).
pub const CODE_MAX_EDIT_BYTES: usize = CODE_MAX_FILE_BYTES;
/// Save error when the file changed on disk after it was opened for editing.
pub const EDIT_CHANGED_MSG: &str =
    "File changed on disk since it was opened. Reload it before saving.";
/// Save error when the file was removed on disk after it was opened for editing.
pub const EDIT_MISSING_MSG: &str = "File was removed on disk. Reload or cancel before saving.";
pub const CODE_MAX_DIFF_BYTES: usize = 120 * 1024;
pub const CODE_MAX_OUTPUT_BYTES: usize = 64 * 1024;
pub const CODE_MAX_STATUS_FILES: usize = 400;
pub const CODE_MAX_SEARCH_FILES: usize = 100;
pub const CODE_MAX_SEARCH_HITS: usize = 500;
pub const CODE_MAX_SEARCH_HITS_PER_FILE: usize = 20;
pub const CODE_MAX_SEARCH_FILE_BYTES: usize = 1024 * 1024;
pub const CODE_MAX_SEARCH_SCAN_FILES: usize = 5000;
pub const CODE_MAX_GIT_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
pub const CODE_CMD_TIMEOUT_MS: u64 = 60_000;
pub const CODE_GIT_TIMEOUT_MS: u64 = 20_000;
pub const CODE_SKIP_DIRS: [&str; 10] = [
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    "target",
    "dist",
    "build",
    ".next",
    ".cache",
    "__pycache__",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeEntry {
    /// Path relative to the project root, with `/` separators.
    pub path: String,
    pub name: String,
    pub depth: u8,
    pub is_dir: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilePreview {
    pub path: String,
    pub text: String,
    pub lines: usize,
    pub truncated: bool,
    pub binary: bool,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitFile {
    pub path: String,
    /// Two-character porcelain status, for example `" M"`, `"M "`, `"??"`.
    pub code: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitStatus {
    pub is_git: bool,
    pub branch: String,
    pub files: Vec<GitFile>,
    pub truncated: bool,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitDiff {
    pub path: String,
    pub text: String,
    pub added: usize,
    pub removed: usize,
    pub truncated: bool,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandResult {
    pub command: String,
    pub cwd: String,
    pub output: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub truncated: bool,
    pub duration_ms: u64,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Worktree {
    pub path: String,
    pub head: String,
    /// Short branch name, or `"(detached)"`.
    pub branch: String,
    pub main: bool,
    pub current: bool,
    pub bare: bool,
    pub detached: bool,
}

/// One matching line in a project-wide text search.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchHit {
    /// 1-based line number in the matched file.
    pub line: usize,
    /// Trimmed line text, capped for display.
    pub text: String,
}

/// One file with at least one search hit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchFile {
    /// Path relative to the project root, with `/` separators.
    pub path: String,
    /// Total matching lines in this file (may exceed `hits.len()`).
    pub hit_count: usize,
    /// First few matching lines (capped at [`CODE_MAX_SEARCH_HITS_PER_FILE`]).
    pub hits: Vec<SearchHit>,
}

impl SearchFile {
    /// Matching lines that were counted but not stored in `hits`.
    pub fn more_hits(&self) -> usize {
        self.hit_count.saturating_sub(self.hits.len())
    }
}

/// Result of one project-wide text search.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchResult {
    pub query: String,
    pub files: Vec<SearchFile>,
    /// Matching lines counted across all reported files.
    pub total_hits: usize,
    /// Text files that were read and searched.
    pub scanned_files: usize,
    /// True when a file, hit, or walk cap stopped the search early.
    pub truncated: bool,
    pub error: String,
}

/// A text file loaded for safe editing in CODE. `bytes` is the exact on-disk
/// content when it was loaded (or last saved), used to detect external changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditSnapshot {
    /// Path relative to the project root, with `/` separators.
    pub path: String,
    /// UTF-8 text that was loaded (or last saved).
    pub text: String,
    /// Exact bytes that were loaded (or last saved).
    pub bytes: Vec<u8>,
}
