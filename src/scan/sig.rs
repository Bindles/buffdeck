use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

/// File signature: modification time (ns) and length. `(0, 0)` when missing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileSig {
    pub mtime_ns: i64,
    pub len: u64,
}

impl FileSig {
    pub fn of(path: &Path) -> FileSig {
        match fs::metadata(path) {
            Ok(m) => FileSig {
                mtime_ns: m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos() as i64)
                    .unwrap_or(0),
                len: m.len(),
            },
            Err(_) => FileSig::default(),
        }
    }

    pub fn mtime_ms(&self) -> i64 {
        self.mtime_ns / 1_000_000
    }
}

/// Signature of one chat folder: every file `parse_chat_dir` reads, plus the
/// folder itself (its mtime is part of `updated_at` and the fallback `created_at`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChatSig {
    pub dir: FileSig,
    pub messages: FileSig,
    pub log: FileSig,
    pub meta: FileSig,
    pub title: FileSig,
    pub run_state: FileSig,
}

impl ChatSig {
    pub fn of(dir: &Path) -> ChatSig {
        ChatSig {
            dir: FileSig::of(dir),
            messages: FileSig::of(&dir.join("chat-messages.json")),
            log: FileSig::of(&dir.join("log.jsonl")),
            meta: FileSig::of(&dir.join("chat-meta.json")),
            title: FileSig::of(&dir.join("chat-title.txt")),
            run_state: FileSig::of(&dir.join("run-state.json")),
        }
    }

    /// Newest modification (ms) of the folder and every file that can move
    /// `updated_at` (messages, log, meta, title, run-state). Used to skip old
    /// chats during a live-tab lookup before opening any file.
    pub(super) fn recent_ms(&self) -> i64 {
        self.dir
            .mtime_ms()
            .max(self.messages.mtime_ms())
            .max(self.log.mtime_ms())
            .max(self.meta.mtime_ms())
            .max(self.title.mtime_ms())
            .max(self.run_state.mtime_ms())
    }
}
