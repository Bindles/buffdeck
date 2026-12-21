//! Snapshot limits: size caps for one turn snapshot, the manifest path bound,
//! the skipped-row bound and the internal `Limits` helper.

/// Largest number of files saved in one turn snapshot.
pub const MAX_SNAPSHOT_FILES: usize = 200;
/// Largest single file saved in a turn snapshot (2 MiB).
pub const MAX_SNAPSHOT_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// Largest total bytes saved in one turn snapshot (20 MiB).
pub const MAX_SNAPSHOT_BYTES: u64 = 20 * 1024 * 1024;
/// Oldest snapshots are pruned above this count.
pub const MAX_SNAPSHOT_COUNT: usize = 20;
/// Largest number of git-listed paths a snapshot will consider (keeps the
/// manifest bounded; larger projects skip turn snapshots with a clear note).
pub(super) const MAX_SNAPSHOT_PATHS: usize = 10_000;
/// Largest number of skipped-file rows kept in one snapshot manifest.
pub(super) const MAX_SKIPPED_ENTRIES: usize = 400;

#[derive(Clone, Copy, Debug)]
pub(super) struct Limits {
    pub(super) max_files: usize,
    pub(super) max_file_bytes: u64,
    pub(super) max_total_bytes: u64,
    pub(super) max_snapshots: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_files: MAX_SNAPSHOT_FILES,
            max_file_bytes: MAX_SNAPSHOT_FILE_BYTES,
            max_total_bytes: MAX_SNAPSHOT_BYTES,
            max_snapshots: MAX_SNAPSHOT_COUNT,
        }
    }
}
