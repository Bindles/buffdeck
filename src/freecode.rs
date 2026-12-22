//! Read-only reader for freecode (`freecode.sh`) local state.
//!
//! Nothing here writes vendor files, starts freecode, or keeps tokens. Missing
//! or unknown data returns `found: false` with short `notes`.
//!
//! ## Layout (found in the installed freecode 0.1.0-rc.1993 CLI package and
//! ## the Desktop 0.1.0-rc.2027 bundle, 2026-12-21)
//!
//! * Client root: `$FREECODE_HOME` if set, else `~/.freecode/native/<client>`
//!   where `<client>` is `desktop` or `terminal` (CLI). The npm CLI payload
//!   cache is `~/.freecode/terminal-npm`.
//! * Shared engine data: `<FREECODE_HOME or ~/.freecode/native>/data/opencode/opencode.db`.
//!   That is a SQLite database (projects, chats, messages) shared by Desktop
//!   and CLI. It is read read-only with `rusqlite` (already a dependency, no
//!   new crate), with schema introspection so older/newer OpenCode tables and
//!   columns work: `project`, `session`, plus optional `message` (model id)
//!   and `part` (changed file paths from tool calls). Unreadable, locked or
//!   corrupt databases become short `notes`, never errors.
//! * Credentials: `session.json` in the client root (Desktop; Windows wraps
//!   the token with safe-storage / DPAPI) and the native auth store at
//!   `%LOCALAPPDATA%\freecode\session.json` (Windows) or
//!   `~/.config/freecode/session.json` (Linux, `XDG_CONFIG_HOME`); profile
//!   copies live under `freecode/profiles/<profile>/session.json`. The reader
//!   only reports "signed in" and an email when the file is plain JSON with an
//!   email field. It never reads or copies token values.
//! * Other root files: `harness-usage-cache.json` (delegated harness usage
//!   windows, not the freecode daily allowance), `harness-model-cache.json`,
//!   `delegation-sessions.json`, `harness-conversations/<key>/<n>.json`,
//!   `worktrees/`, `scratch/`, `prompt-operations/`, `provider-keys/`.
//!   Linux installs also keep `installation.json` in `~/.config/freecode`.
//! * Desktop Electron user data: `%APPDATA%\freecode-desktop` (Windows) or
//!   `~/.config/freecode-desktop`, or `$FREECODE_HOME/electron`. Chromium
//!   storage; not decoded here.
//!
//! Generic JSON/JSONL fallbacks (`projects.json`, `sessions.jsonl`, ...) are
//! read first when present, then the real files above, so the reader works on
//! the Linux PC and on any future JSON export.
//!
//! The freecode account rule is unified with Freebuff: at most 2 accounts
//! total (1 logged in + 1 held), the same account on every surface. Never
//! compare freecode emails with Freebuff emails (separate companies).

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

pub const ENGINE: &str = "freecode";
pub const LABEL: &str = "freecode.sh";
pub const MAX_SESSIONS: usize = 200;
pub const MAX_PROJECTS: usize = 200;
pub const MAX_CHANGED: usize = 12;
const MAX_SCAN_FILES: usize = 120;
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_PROFILE_DIRS: usize = 20;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreecodeSession {
    pub id: String,
    pub title: String,
    pub project_path: String,
    pub updated_ms: i64,
    pub status: String,
    pub model: String,
    pub files_changed: u32,
    pub changed: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreecodeProject {
    pub name: String,
    pub path: String,
    pub session_count: usize,
    pub last_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreecodeUsage {
    pub window_pct_left: Option<u8>,
    pub resets_in: String,
    pub raw: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreecodeAccount {
    pub email: Option<String>,
    pub logged_in: bool,
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreecodeData {
    pub found: bool,
    pub roots: Vec<String>,
    pub projects: Vec<FreecodeProject>,
    pub sessions: Vec<FreecodeSession>,
    pub usage: Option<FreecodeUsage>,
    pub account: Option<FreecodeAccount>,
    pub notes: Vec<String>,
}

/// Candidate data folders for this OS, in read order. Never returns empty
/// unless the OS gives no home folder at all.
pub fn home_candidates() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut push = |p: PathBuf| {
        if !p.as_os_str().is_empty() && !out.contains(&p) {
            out.push(p);
        }
    };
    if let Some(h) = std::env::var_os("FREECODE_HOME") {
        let h = PathBuf::from(h);
        if !h.as_os_str().is_empty() {
            push(h.join("electron"));
            push(h);
        }
    }
    let home = crate::config::home_dir();
    push(home.join(".freecode").join("native").join("desktop"));
    push(home.join(".freecode").join("native").join("terminal"));
    push(home.join(".freecode").join("native"));
    push(home.join(".freecode"));
    if cfg!(windows) {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            push(PathBuf::from(local).join("freecode"));
        }
        if let Some(roam) = std::env::var_os("APPDATA") {
            push(PathBuf::from(&roam).join("freecode"));
            push(PathBuf::from(roam).join("freecode-desktop"));
        }
    } else {
        push(home.join(".config").join("freecode"));
        push(home.join(".config").join("freecode-desktop"));
    }
    out
}

fn hash_meta(h: &mut std::collections::hash_map::DefaultHasher, p: &Path) {
    use std::hash::Hash;
    p.hash(h);
    match fs::symlink_metadata(p) {
        Ok(m) => {
            true.hash(h);
            m.is_dir().hash(h);
            m.len().hash(h);
            let mt = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            mt.hash(h);
        }
        Err(_) => false.hash(h),
    }
}

/// Cheap signature of every file `read_freecode_from` reads (size + mtime of
/// the fixed files, the SQLite database and its `-wal` file, and profile sign-in
/// copies). Unchanged files reuse the last result instead of re-parsing the
/// database on every poll.
fn freecode_cache_sig(candidates: &[PathBuf]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for base in candidates {
        base.hash(&mut h);
        for rel in [
            "session.json",
            "account.json",
            "usage.json",
            "usage-cache.json",
            "allowance.json",
            "harness-usage-cache.json",
            "projects.json",
            "projects.jsonl",
            "sessions.json",
            "sessions.jsonl",
            "chats.json",
            "chats.jsonl",
            "conversations.json",
            "conversations.jsonl",
            "history.jsonl",
        ] {
            hash_meta(&mut h, &base.join(rel));
        }
        for rel in [
            "data/opencode/opencode.db",
            "opencode/opencode.db",
            "native/data/opencode/opencode.db",
            "opencode.db",
        ] {
            let p = base.join(rel);
            hash_meta(&mut h, &p);
            let mut wal = p.as_os_str().to_os_string();
            wal.push("-wal");
            hash_meta(&mut h, Path::new(&wal));
        }
        if let Ok(rd) = fs::read_dir(base.join("profiles")) {
            let mut names: Vec<String> = rd
                .flatten()
                .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect();
            names.sort();
            names.truncate(MAX_PROFILE_DIRS);
            names.hash(&mut h);
            for n in &names {
                hash_meta(&mut h, &base.join("profiles").join(n).join("session.json"));
            }
        }
    }
    h.finish()
}

/// Deep session folders are walked file by file, so a cheap signature cannot
/// see nested edits: when one exists the reader skips the cache and reads fresh.
fn has_deep_session_dirs(candidates: &[PathBuf]) -> bool {
    candidates.iter().any(|b| {
        [
            "harness-conversations",
            "sessions",
            "chats",
            "conversations",
        ]
        .iter()
        .any(|d| b.join(d).is_dir())
    })
}

/// Read freecode data from the default locations for this OS and merge it.
/// The result is cached per process while the files it reads are unchanged.
pub fn read_freecode_data() -> FreecodeData {
    type CacheEntry = (Vec<PathBuf>, u64, FreecodeData);
    static CACHE: OnceLock<Mutex<Option<CacheEntry>>> = OnceLock::new();
    let candidates = home_candidates();
    if has_deep_session_dirs(&candidates) {
        return read_freecode_data_uncached(&candidates);
    }
    let sig = freecode_cache_sig(&candidates);
    let cell = CACHE.get_or_init(|| Mutex::new(None));
    let mut g = match cell.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some((paths, saved_sig, data)) = g.as_ref()
        && *saved_sig == sig
        && *paths == candidates
    {
        return data.clone();
    }
    let data = read_freecode_data_uncached(&candidates);
    *g = Some((candidates, sig, data.clone()));
    data
}

fn read_freecode_data_uncached(candidates: &[PathBuf]) -> FreecodeData {
    let mut acc = FreecodeData::default();
    let mut checked: Vec<String> = Vec::new();
    for cand in candidates {
        checked.push(cand.display().to_string());
        let d = read_freecode_from(cand);
        if !d.found {
            continue;
        }
        acc.found = true;
        for r in d.roots {
            if !acc.roots.contains(&r) {
                acc.roots.push(r);
            }
        }
        for n in d.notes {
            if !acc.notes.contains(&n) {
                acc.notes.push(n);
            }
        }
        acc.projects.extend(d.projects);
        acc.sessions.extend(d.sessions);
        if acc.usage.is_none() {
            acc.usage = d.usage;
        }
        merge_account(&mut acc.account, d.account);
    }
    if !acc.found {
        acc.notes = vec![format!(
            "no freecode data found (checked: {})",
            checked.join("; ")
        )];
    }
    // The same database is reachable from more than one candidate root
    // (`~/.freecode/native/...` and `~/.freecode/native/data/...`); merge
    // duplicate projects instead of listing them twice.
    let mut by_key: BTreeMap<String, FreecodeProject> = BTreeMap::new();
    for p in acc.projects.drain(..) {
        merge_project(&mut by_key, p);
    }
    acc.projects = by_key.into_values().collect();
    if !acc.projects.is_empty() || !acc.sessions.is_empty() {
        acc.notes
            .retain(|n| !n.contains("no readable projects or chats in this freecode folder"));
    }
    finalize(acc)
}

/// Read freecode data from one folder (tests use fake folders).
pub fn read_freecode_from(base: &Path) -> FreecodeData {
    let mut data = FreecodeData::default();
    let mut notes: Vec<String> = Vec::new();
    let mut roots: Vec<String> = Vec::new();
    let mut found = false;
    let mut account: Option<FreecodeAccount> = None;

    if !base.is_dir() {
        data.notes
            .push(format!("freecode folder not found: {}", base.display()));
        return data;
    }

    // Account: plain or protected session.json, profile copies, account.json.
    for rel in ["session.json", "account.json"] {
        if read_account_file(base, Path::new(rel), &mut account, &mut roots, &mut notes) {
            found = true;
        }
    }
    if let Ok(rd) = fs::read_dir(base.join("profiles")) {
        let mut dirs: Vec<PathBuf> = rd
            .flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|e| e.path())
            .collect();
        dirs.sort();
        dirs.truncate(MAX_PROFILE_DIRS);
        for dir in dirs {
            let Some(name) = dir.file_name() else {
                continue;
            };
            let rel = Path::new("profiles").join(name).join("session.json");
            if read_account_file(base, &rel, &mut account, &mut roots, &mut notes) {
                found = true;
            }
        }
    }

    // Usage: simple generic usage files first, else the harness usage cache.
    for name in ["usage.json", "usage-cache.json", "allowance.json"] {
        let p = base.join(name);
        if !p.is_file() {
            continue;
        }
        found = true;
        roots.push(p.display().to_string());
        data.usage = data.usage.take().or_else(|| parse_usage_file(&p));
    }
    let harness_cache = base.join("harness-usage-cache.json");
    if harness_cache.is_file() {
        found = true;
        roots.push(harness_cache.display().to_string());
        match parse_harness_usage(&harness_cache) {
            Some(u) => {
                notes.push(
                    "harness-usage-cache.json holds delegated harness windows (not the freecode daily allowance); the freecode allowance comes from its API and is not cached on disk".into(),
                );
                if data.usage.is_none() {
                    data.usage = Some(u);
                }
            }
            None => notes
                .push("harness-usage-cache.json found but it has no readable usage windows".into()),
        }
    }

    // Engine database (SQLite, shared by Desktop and CLI): read-only.
    for rel in [
        "data/opencode/opencode.db",
        "opencode/opencode.db",
        "native/data/opencode/opencode.db",
        "opencode.db",
    ] {
        let p = base.join(rel);
        if fs::symlink_metadata(&p)
            .ok()
            .is_some_and(|m| m.file_type().is_file())
        {
            found = true;
            roots.push(p.display().to_string());
            read_opencode_db(&p, &mut data.projects, &mut data.sessions, &mut notes);
        }
    }

    // Desktop harness conversations: <root>/harness-conversations/**.json.
    let harness_dir = base.join("harness-conversations");
    if harness_dir.is_dir() {
        found = true;
        roots.push(harness_dir.display().to_string());
        let mut budget = MAX_SCAN_FILES;
        scan_session_dir(
            &harness_dir,
            "",
            &mut data.sessions,
            &mut notes,
            &mut budget,
            &mut found,
        );
        if budget == 0 {
            notes.push(format!(
                "harness-conversations scan stopped after {MAX_SCAN_FILES} files"
            ));
        }
    }

    // Explicit JSON/JSONL project lists.
    for name in ["projects.json", "projects.jsonl"] {
        let p = base.join(name);
        if p.is_file() {
            found = true;
            roots.push(p.display().to_string());
            read_projects_file(&p, &mut data.projects, &mut notes);
        }
    }

    // Explicit JSON/JSONL sessions and session folders.
    for name in [
        "sessions.json",
        "sessions.jsonl",
        "chats.json",
        "chats.jsonl",
        "conversations.json",
        "conversations.jsonl",
        "history.jsonl",
    ] {
        let p = base.join(name);
        if p.is_file() {
            found = true;
            roots.push(p.display().to_string());
            read_sessions_file(&p, name, &mut data.sessions, &mut notes);
        }
    }
    for name in ["sessions", "chats", "conversations"] {
        let dir = base.join(name);
        if dir.is_dir() {
            found = true;
            roots.push(dir.display().to_string());
            let mut budget = MAX_SCAN_FILES;
            scan_session_dir(
                &dir,
                "",
                &mut data.sessions,
                &mut notes,
                &mut budget,
                &mut found,
            );
        }
    }

    // Roll sessions up into projects (explicit projects keep their names).
    let mut by_key: BTreeMap<String, FreecodeProject> = BTreeMap::new();
    for p in data.projects.drain(..) {
        merge_project(&mut by_key, p);
    }
    let mut rollup: BTreeMap<String, FreecodeProject> = BTreeMap::new();
    for s in &data.sessions {
        if s.project_path.is_empty() {
            continue;
        }
        let key = project_key(&s.project_path, "");
        match rollup.get_mut(&key) {
            Some(p) => {
                p.session_count += 1;
                p.last_ms = p.last_ms.max(s.updated_ms);
            }
            None => {
                rollup.insert(
                    key,
                    FreecodeProject {
                        name: path_name(&s.project_path),
                        path: s.project_path.clone(),
                        session_count: 1,
                        last_ms: s.updated_ms,
                    },
                );
            }
        }
    }
    for p in rollup.into_values() {
        merge_project(&mut by_key, p);
    }
    data.projects = by_key.into_values().collect();

    data.found = found;
    data.roots = roots;
    data.account = account;
    data.notes = notes;
    if !found {
        data.notes = vec![format!("no freecode data in {}", base.display())];
    } else if data.projects.is_empty()
        && data.sessions.is_empty()
        && !data.notes.iter().any(|n| n.contains("opencode.db"))
    {
        data.notes
            .push("no readable projects or chats in this freecode folder".into());
    }
    finalize(data)
}

/// True when a real `freecode` CLI command is on PATH or in a known install folder.
pub fn cli_present() -> bool {
    cli_binary().is_some()
}

/// Unified freecode account rule (same as Freebuff): at most 2 accounts total
/// (1 logged in + 1 held), and the same account on every surface. Returns a
/// short warning when two or more distinct emails are present. Blank emails
/// are ignored; zero or one present email gives `None`. Emails are never
/// included in the warning text.
///
/// Called by `accounts_warning` (per-surface state shown in CONFIG).
pub fn account_warning(
    desktop_email: Option<&str>,
    cli_email: Option<&str>,
    web_email: Option<&str>,
) -> Option<String> {
    let surfaces = [
        ("desktop", desktop_email),
        ("cli", cli_email),
        ("web", web_email),
    ];
    let mut present: Vec<&str> = Vec::new();
    let mut distinct: Vec<String> = Vec::new();
    for (surface, email) in surfaces {
        let Some(raw) = email else { continue };
        let Some(key) = normalized_email(raw) else {
            continue;
        };
        present.push(surface);
        if !distinct.contains(&key) {
            distinct.push(key);
        }
    }
    if distinct.len() < 2 {
        return None;
    }
    Some(format!(
        "freecode account mismatch: {} must use one account on every surface (never Desktop account A + CLI account B); sign in with the same account or sign out of the extra one",
        present.join(", ")
    ))
}

/// Sign-in state per freecode surface (desktop, CLI, web). `web` stays empty:
/// the freecode website keeps no sign-in file on this PC, so its state reads
/// as unknown. Token values are never read or copied.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreecodeAccounts {
    pub desktop: Vec<FreecodeAccount>,
    pub cli: Vec<FreecodeAccount>,
    pub web: Vec<FreecodeAccount>,
    pub roots: Vec<String>,
    pub notes: Vec<String>,
}

/// Folders where the desktop and CLI clients keep their sign-in files on this
/// OS. Desktop: the Electron data folder and the `desktop` client root. CLI:
/// the `terminal` client root plus the native auth store (`%LOCALAPPDATA%\
/// freecode`, `%APPDATA%\freecode` on Windows; `~/.config/freecode` on Linux).
pub fn account_dirs() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut desktop: Vec<PathBuf> = Vec::new();
    let mut cli: Vec<PathBuf> = Vec::new();
    let push = |v: &mut Vec<PathBuf>, p: PathBuf| {
        if !p.as_os_str().is_empty() && !v.contains(&p) {
            v.push(p);
        }
    };
    if let Some(h) = std::env::var_os("FREECODE_HOME") {
        let h = PathBuf::from(h);
        if !h.as_os_str().is_empty() {
            push(&mut desktop, h.join("electron"));
            push(&mut desktop, h.join("desktop"));
            push(&mut cli, h.join("terminal"));
        }
    }
    let home = crate::config::home_dir();
    push(
        &mut desktop,
        home.join(".freecode").join("native").join("desktop"),
    );
    push(
        &mut cli,
        home.join(".freecode").join("native").join("terminal"),
    );
    if cfg!(windows) {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            push(&mut cli, PathBuf::from(local).join("freecode"));
        }
        if let Some(roam) = std::env::var_os("APPDATA") {
            push(&mut cli, PathBuf::from(roam).join("freecode"));
        }
    } else {
        push(&mut cli, home.join(".config").join("freecode"));
    }
    (desktop, cli)
}

/// Read sign-in state for every freecode surface from the default locations.
/// Read-only: never signs in, signs out, or edits freecode files.
pub fn read_freecode_accounts() -> FreecodeAccounts {
    let (desktop, cli) = account_dirs();
    let mut a = read_freecode_accounts_from(&desktop, &cli);
    a.notes
        .push("web: sign-in state is not stored on this PC; check the freecode website".into());
    a
}

/// Read per-surface accounts from explicit folders (tests use fake folders).
pub fn read_freecode_accounts_from(
    desktop_dirs: &[PathBuf],
    cli_dirs: &[PathBuf],
) -> FreecodeAccounts {
    let mut out = FreecodeAccounts::default();
    for dir in desktop_dirs {
        scan_account_dir(dir, &mut out.desktop, &mut out.roots, &mut out.notes);
    }
    for dir in cli_dirs {
        scan_account_dir(dir, &mut out.cli, &mut out.roots, &mut out.notes);
    }
    out.roots.sort();
    out.roots.dedup();
    let mut seen: HashSet<String> = HashSet::new();
    out.notes.retain(|n| seen.insert(n.clone()));
    out
}

fn push_account(out: &mut Vec<FreecodeAccount>, a: FreecodeAccount) {
    if !out.iter().any(|cur| cur.source == a.source) {
        out.push(a);
    }
}

fn scan_account_dir(
    base: &Path,
    out: &mut Vec<FreecodeAccount>,
    roots: &mut Vec<String>,
    notes: &mut Vec<String>,
) {
    if !base.is_dir() {
        return;
    }
    for rel in ["session.json", "account.json"] {
        let mut acc: Option<FreecodeAccount> = None;
        if read_account_file(base, Path::new(rel), &mut acc, roots, notes)
            && let Some(a) = acc
        {
            push_account(out, a);
        }
    }
    if let Ok(rd) = fs::read_dir(base.join("profiles")) {
        let mut dirs: Vec<PathBuf> = rd
            .flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|e| e.path())
            .collect();
        dirs.sort();
        dirs.truncate(MAX_PROFILE_DIRS);
        for dir in dirs {
            let Some(name) = dir.file_name() else {
                continue;
            };
            let rel = Path::new("profiles").join(name).join("session.json");
            let mut acc: Option<FreecodeAccount> = None;
            if read_account_file(base, &rel, &mut acc, roots, notes)
                && let Some(a) = acc
            {
                push_account(out, a);
            }
        }
    }
}

fn distinct_emails(list: &[FreecodeAccount]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for a in list.iter().filter(|a| a.logged_in) {
        let Some(email) = a.email.as_deref() else {
            continue;
        };
        let Some(key) = normalized_email(email) else {
            continue;
        };
        if !out.contains(&key) {
            out.push(key);
        }
    }
    out
}

/// Unified freecode account rule: max 2 accounts total (1 logged in + 1 held)
/// and the same account on every surface (never Desktop account A + CLI
/// account B). Returns a short warning when one surface has more than one
/// distinct email, or when two surfaces have different emails. Unknown emails
/// are ignored; emails never appear in the warning text. Never compares with
/// Freebuff emails (separate products).
pub fn accounts_warning(accounts: &FreecodeAccounts) -> Option<String> {
    let surfaces: [(&str, &Vec<FreecodeAccount>); 3] = [
        ("desktop", &accounts.desktop),
        ("cli", &accounts.cli),
        ("web", &accounts.web),
    ];
    let mut multi: Vec<&str> = Vec::new();
    let mut first: Vec<Option<String>> = Vec::new();
    for (name, list) in surfaces {
        let emails = distinct_emails(list);
        if emails.len() > 1 {
            multi.push(name);
        }
        first.push(emails.into_iter().next());
    }
    if !multi.is_empty() {
        return Some(format!(
            "freecode: more than one account signed in on {}; max 1 logged in + 1 held, the same account on every surface (sign out of the extra one)",
            multi.join(", ")
        ));
    }
    account_warning(
        first.first().and_then(|e| e.as_deref()),
        first.get(1).and_then(|e| e.as_deref()),
        first.get(2).and_then(|e| e.as_deref()),
    )
}

// ------------------------------------------------ SQLite engine database

const SQLITE_BUSY_MS: u64 = 250;
const MAX_DB_MESSAGES: i64 = 4000;
const MAX_DB_PARTS: i64 = 2000;

fn sqlite_table_exists(conn: &Connection, table: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1 LIMIT 1",
        [table],
        |_| Ok(()),
    )
    .is_ok()
}

fn sqlite_columns(conn: &Connection, table: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(mut stmt) = conn.prepare(&format!("PRAGMA table_info(\"{table}\")")) else {
        return out;
    };
    let Ok(mut rows) = stmt.query([]) else {
        return out;
    };
    while let Ok(Some(r)) = rows.next() {
        if let Ok(name) = r.get::<_, String>(1) {
            out.push(name.to_ascii_lowercase());
        }
    }
    out
}

fn has_col(cols: &[String], name: &str) -> bool {
    cols.iter().any(|c| c == name)
}

/// Column expression for a dynamically built SELECT: the column when it
/// exists, otherwise `NULL`, so older/newer schemas never break the query.
fn select_col(cols: &[String], name: &str) -> String {
    if has_col(cols, name) {
        format!("\"{name}\"")
    } else {
        "NULL".to_string()
    }
}

fn vr_text(v: rusqlite::types::ValueRef<'_>) -> String {
    use rusqlite::types::ValueRef;
    match v {
        ValueRef::Null => String::new(),
        ValueRef::Integer(i) => i.to_string(),
        ValueRef::Real(f) => f.to_string(),
        ValueRef::Text(t) => String::from_utf8_lossy(t).trim().to_string(),
        ValueRef::Blob(_) => String::new(),
    }
}

fn vr_i64(v: rusqlite::types::ValueRef<'_>) -> Option<i64> {
    use rusqlite::types::ValueRef;
    match v {
        ValueRef::Integer(i) => Some(i),
        ValueRef::Real(f) if f.is_finite() => Some(f.round() as i64),
        ValueRef::Text(t) => {
            let s = String::from_utf8_lossy(t);
            let s = s.trim();
            s.parse::<i64>()
                .ok()
                .or_else(|| s.parse::<f64>().ok().map(|f| f.round() as i64))
                .or_else(|| iso_ms(s))
        }
        _ => None,
    }
}

/// SQLite timestamps may be seconds or milliseconds, numbers or strings.
fn vr_ms(v: rusqlite::types::ValueRef<'_>) -> i64 {
    match v {
        rusqlite::types::ValueRef::Text(t) => {
            let s = String::from_utf8_lossy(t);
            let s = s.trim();
            if s.is_empty() {
                0
            } else if let Ok(n) = s.parse::<f64>() {
                num_ms(n)
            } else {
                iso_ms(s).unwrap_or(0)
            }
        }
        other => vr_i64(other).map(|n| num_ms(n as f64)).unwrap_or(0),
    }
}

fn row_text(r: &rusqlite::Row<'_>, i: usize) -> String {
    r.get_ref(i).map(vr_text).unwrap_or_default()
}

fn row_ms(r: &rusqlite::Row<'_>, i: usize) -> i64 {
    r.get_ref(i).map(vr_ms).unwrap_or(0)
}

fn row_i64(r: &rusqlite::Row<'_>, i: usize) -> Option<i64> {
    r.get_ref(i).ok().and_then(vr_i64)
}

fn collect_paths(v: &Value, list: &mut Vec<String>) {
    match v {
        Value::Array(items) => {
            for it in items {
                match it {
                    Value::String(s) => push_changed(list, s.clone()),
                    other => {
                        if let Some(p) = first_str(
                            other,
                            &["file", "path", "filePath", "file_path", "filename", "name"],
                        ) {
                            push_changed(list, p);
                        }
                    }
                }
            }
        }
        Value::Object(map) => {
            if let Some(p) = first_str(
                v,
                &["file", "path", "filePath", "file_path", "filename", "name"],
            ) {
                push_changed(list, p);
            } else {
                for key in map.keys() {
                    push_changed(list, key.clone());
                }
            }
        }
        _ => {}
    }
}

/// Changed file paths from a session `summary_diffs` value (JSON array of
/// `{file, ...}`, a JSON map, or plain text with one path per line).
fn changed_from_diffs(text: &str) -> Vec<String> {
    let mut list: Vec<String> = Vec::new();
    let t = text.trim();
    if t.is_empty() {
        return list;
    }
    match serde_json::from_str::<Value>(t) {
        Ok(v) => collect_paths(&v, &mut list),
        Err(_) => {
            for line in t.lines() {
                let line = line.trim();
                if !line.is_empty() && !line.contains('\0') {
                    push_changed(&mut list, line.to_string());
                }
            }
        }
    }
    list
}

fn model_from_message(v: &Value) -> Option<String> {
    let role = first_str(v, &["role"]).unwrap_or_default();
    if !role.is_empty() && role != "assistant" {
        return None;
    }
    let raw = if let Some(s) = first_str(v, &["modelID", "modelId", "model_id"]) {
        s
    } else {
        match v.get("model") {
            Some(Value::String(s)) => s.trim().to_string(),
            Some(m) => first_str(m, &["id", "modelID", "modelId", "name"]).unwrap_or_default(),
            None => String::new(),
        }
    };
    if raw.is_empty() {
        None
    } else {
        Some(crate::util::one_line(&raw, 80))
    }
}

/// Tool name in a `part`/`session_part` row (`name` in the freecode 0.1.0
/// schema, `tool` in older OpenCode rows).
fn tool_name(v: &Value) -> String {
    first_str(v, &["name", "tool", "toolName"])
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// True for tool names that write or edit files. Read/shell/search/question
/// tools never count as changed files, even when they carry a `path` input.
fn is_file_edit_tool(name: &str) -> bool {
    matches!(
        name,
        "edit"
            | "write"
            | "patch"
            | "apply_patch"
            | "multiedit"
            | "str_replace"
            | "str_replace_editor"
            | "edit_file"
            | "write_file"
            | "create_file"
            | "notebookedit"
    )
}

/// File paths from one OpenCode `part`/`session_part` row: only tool parts
/// from a file-edit tool (or unnamed rows with an explicit `filePath`), from
/// `state.input.filePath` / `file_path` / `path` or `state.metadata.files`.
fn files_from_part(v: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if v.get("type").and_then(|x| x.as_str()) != Some("tool") {
        return out;
    }
    let name = tool_name(v);
    let named = !name.is_empty();
    if named && !is_file_edit_tool(&name) {
        return out;
    }
    let state = v.get("state").unwrap_or(v);
    let paths: &[&[&str]] = if named {
        &[
            &["input", "filePath"],
            &["input", "file_path"],
            &["input", "path"],
            &["metadata", "filePath"],
            &["metadata", "file_path"],
            &["metadata", "path"],
        ]
    } else {
        &[
            &["input", "filePath"],
            &["input", "file_path"],
            &["metadata", "filePath"],
            &["metadata", "file_path"],
        ]
    };
    for path in paths {
        if let Some(s) = nested(state, path).and_then(|x| x.as_str()) {
            push_changed(&mut out, s.to_string());
        }
    }
    if let Some(files) = nested(state, &["metadata", "files"]).or_else(|| nested(state, &["files"]))
    {
        collect_paths(files, &mut out);
    }
    out
}

/// Model id from a session table `model` column (plain text or the freecode
/// JSON object `{"id":"gemini-neon","providerID":"freecode"}`).
fn model_from_session_col(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return String::new();
    }
    if t.starts_with('{')
        && let Ok(v) = serde_json::from_str::<Value>(t)
        && let Some(s) = first_str(&v, &["id", "modelID", "modelId", "name"])
    {
        return crate::util::one_line(&s, 80);
    }
    crate::util::one_line(t, 80)
}

/// Read projects, chats, models and changed files from freecode's shared
/// SQLite engine database (`opencode.db`). Read-only: never creates or writes
/// the file; schema differences are tolerated by introspecting columns.
fn read_opencode_db(
    path: &Path,
    projects: &mut Vec<FreecodeProject>,
    sessions: &mut Vec<FreecodeSession>,
    notes: &mut Vec<String>,
) {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = match Connection::open_with_flags(path, flags) {
        Ok(c) => c,
        Err(e) => {
            notes.push(format!(
                "SQLite engine database {}: could not open read-only ({e})",
                path.display()
            ));
            return;
        }
    };
    let _ = conn.busy_timeout(Duration::from_millis(SQLITE_BUSY_MS));
    let _ = conn.execute_batch("PRAGMA query_only = ON;");

    let has_project = sqlite_table_exists(&conn, "project");
    // freecode 0.1.0 (rc.2027) stores chats in `session_v2`; older OpenCode
    // builds use `session`. Read every session table that exists.
    let session_tables: Vec<&str> = ["session", "session_v2"]
        .into_iter()
        .filter(|t| sqlite_table_exists(&conn, t))
        .collect();
    let has_session = !session_tables.is_empty();
    if !has_project && !has_session {
        notes.push(format!(
            "SQLite engine database {} has no project or session table",
            path.display()
        ));
        return;
    }

    // Projects: id -> (worktree, name).
    let mut proj_by_id: BTreeMap<String, (String, String)> = BTreeMap::new();
    if has_project {
        let cols = sqlite_columns(&conn, "project");
        if has_col(&cols, "worktree") || has_col(&cols, "name") {
            let sql = format!(
                "SELECT {}, {}, {}, {} FROM \"project\"",
                select_col(&cols, "worktree"),
                select_col(&cols, "name"),
                select_col(&cols, "time_updated"),
                select_col(&cols, "id"),
            );
            if let Ok(mut stmt) = conn.prepare(&sql)
                && let Ok(mut rows) = stmt.query([])
            {
                while let Ok(Some(r)) = rows.next() {
                    let worktree = clean_path(&row_text(r, 0));
                    if worktree.is_empty() {
                        continue;
                    }
                    let name = row_text(r, 1);
                    let name = if name.is_empty() {
                        path_name(&worktree)
                    } else {
                        crate::util::one_line(&name, 80)
                    };
                    let id = row_text(r, 3);
                    if !id.is_empty() {
                        proj_by_id.insert(id, (worktree.clone(), name.clone()));
                    }
                    projects.push(FreecodeProject {
                        name,
                        path: worktree,
                        session_count: 0,
                        last_ms: row_ms(r, 2),
                    });
                }
            }
        }
    }

    let session_start = sessions.len();
    for table in &session_tables {
        let cols = sqlite_columns(&conn, table);
        let order = if has_col(&cols, "time_updated") {
            " ORDER BY \"time_updated\" DESC"
        } else if has_col(&cols, "time_created") {
            " ORDER BY \"time_created\" DESC"
        } else {
            ""
        };
        let sql = format!(
            "SELECT {}, {}, {}, {}, {}, {}, {}, {}, {}, {} FROM \"{}\"{}",
            select_col(&cols, "id"),
            select_col(&cols, "title"),
            select_col(&cols, "project_id"),
            select_col(&cols, "directory"),
            select_col(&cols, "time_created"),
            select_col(&cols, "time_updated"),
            select_col(&cols, "time_archived"),
            select_col(&cols, "summary_files"),
            select_col(&cols, "summary_diffs"),
            select_col(&cols, "model"),
            table,
            order,
        );
        if let Ok(mut stmt) = conn.prepare(&sql)
            && let Ok(mut rows) = stmt.query([])
        {
            while let Ok(Some(r)) = rows.next() {
                let archived_ms = row_ms(r, 6);
                if archived_ms > 0 {
                    continue;
                }
                let id = row_text(r, 0);
                if id.is_empty() {
                    continue;
                }
                let proj_id = row_text(r, 2);
                let mut project_path = clean_path(&row_text(r, 3));
                if project_path.is_empty()
                    && let Some((worktree, _)) = proj_by_id.get(&proj_id)
                {
                    project_path = worktree.clone();
                }
                let raw_title = row_text(r, 1);
                let title = if raw_title.is_empty() {
                    "Untitled session".to_string()
                } else {
                    crate::util::one_line(&raw_title, 120)
                };
                let created = row_ms(r, 4);
                let updated = row_ms(r, 5);
                let updated_ms = if updated > 0 { updated } else { created };
                let changed = changed_from_diffs(&row_text(r, 8));
                let files_n = row_i64(r, 7).unwrap_or(0).max(0).min(u32::MAX as i64) as u32;
                let files_changed = files_n.max(changed.len() as u32);
                sessions.push(FreecodeSession {
                    id,
                    title,
                    project_path,
                    updated_ms,
                    status: String::new(),
                    model: model_from_session_col(&row_text(r, 9)),
                    files_changed,
                    changed,
                });
            }
        }
    }

    // Optional lightweight lookups: latest assistant model per session and
    // file paths from tool parts. Missing tables/columns are skipped.
    if has_session {
        // Models: latest assistant model per session. `message` is the older
        // table; freecode 0.1.0 uses `session_message` (type + data).
        let mut model_by_session: BTreeMap<String, String> = BTreeMap::new();
        for table in ["message", "session_message"] {
            if !sqlite_table_exists(&conn, table) {
                continue;
            }
            let cols = sqlite_columns(&conn, table);
            if !(has_col(&cols, "session_id") && has_col(&cols, "data")) {
                continue;
            }
            let filter = if has_col(&cols, "type") {
                " WHERE \"type\" = 'assistant'"
            } else {
                ""
            };
            let sql = format!(
                "SELECT \"session_id\", \"data\" FROM \"{table}\"{filter} ORDER BY rowid DESC LIMIT {MAX_DB_MESSAGES}"
            );
            if let Ok(mut stmt) = conn.prepare(&sql)
                && let Ok(mut rows) = stmt.query([])
            {
                while let Ok(Some(r)) = rows.next() {
                    let sid = row_text(r, 0);
                    if sid.is_empty() || model_by_session.contains_key(&sid) {
                        continue;
                    }
                    let data = row_text(r, 1);
                    if let Ok(v) = serde_json::from_str::<Value>(&data)
                        && let Some(m) = model_from_message(&v)
                    {
                        model_by_session.insert(sid, m);
                    }
                }
            }
        }

        // Changed files: `part` is the older table; freecode 0.1.0 uses
        // `session_part` (type + data). Only file-edit tool rows count.
        let mut changed_by_session: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for table in ["part", "session_part"] {
            if !sqlite_table_exists(&conn, table) {
                continue;
            }
            let cols = sqlite_columns(&conn, table);
            if !(has_col(&cols, "session_id") && has_col(&cols, "data")) {
                continue;
            }
            let filter = if has_col(&cols, "type") {
                " WHERE \"type\" = 'tool' AND"
            } else {
                " WHERE"
            };
            let likes = "(\"data\" LIKE '%\"filePath\"%' OR \"data\" LIKE '%\"file_path\"%' OR \"data\" LIKE '%\"files\"%' OR \"data\" LIKE '%\"path\"%')";
            let with_order = format!(
                "SELECT \"session_id\", \"data\" FROM \"{table}\"{filter} {likes} ORDER BY rowid DESC LIMIT {MAX_DB_PARTS}"
            );
            let plain = format!(
                "SELECT \"session_id\", \"data\" FROM \"{table}\"{filter} {likes} LIMIT {MAX_DB_PARTS}"
            );
            let mut rows_out: Option<Vec<(String, String)>> = None;
            for sql in [&with_order, &plain] {
                if let Ok(mut stmt) = conn.prepare(sql)
                    && let Ok(mut rows) = stmt.query([])
                {
                    let mut got: Vec<(String, String)> = Vec::new();
                    while let Ok(Some(r)) = rows.next() {
                        got.push((row_text(r, 0), row_text(r, 1)));
                    }
                    rows_out = Some(got);
                    break;
                }
            }
            for (sid, data) in rows_out.unwrap_or_default() {
                if sid.is_empty() {
                    continue;
                }
                if let Ok(v) = serde_json::from_str::<Value>(&data) {
                    let files = files_from_part(&v);
                    if files.is_empty() {
                        continue;
                    }
                    let entry = changed_by_session.entry(sid).or_default();
                    for p in files {
                        push_changed(entry, p);
                    }
                }
            }
        }

        for s in sessions[session_start..].iter_mut() {
            if s.model.is_empty()
                && let Some(m) = model_by_session.get(&s.id)
            {
                s.model = m.clone();
            }
            if let Some(extra) = changed_by_session.get(&s.id) {
                for p in extra {
                    push_changed(&mut s.changed, p.clone());
                }
            }
            if s.files_changed == 0 && !s.changed.is_empty() {
                s.files_changed = s.changed.len() as u32;
            }
        }
    }
}

// ---------------------------------------------------------------- helpers

fn normalize_email(s: &str) -> String {
    s.trim().to_ascii_lowercase()
}

fn merge_account(dst: &mut Option<FreecodeAccount>, src: Option<FreecodeAccount>) {
    let Some(src) = src else { return };
    match dst {
        None => *dst = Some(src),
        Some(cur) => {
            let cur_has_email = cur.email.is_some();
            let src_has_email = src.email.is_some();
            if (!cur_has_email && src_has_email) || (!cur.logged_in && src.logged_in) {
                *cur = src;
            }
        }
    }
}

fn finalize(mut data: FreecodeData) -> FreecodeData {
    data.roots.sort();
    data.roots.dedup();
    data.sessions.sort_by(|a, b| {
        b.updated_ms
            .cmp(&a.updated_ms)
            .then_with(|| a.id.cmp(&b.id))
    });
    let mut seen: HashSet<String> = HashSet::new();
    data.sessions.retain(|s| seen.insert(s.id.clone()));
    data.sessions.truncate(MAX_SESSIONS);
    data.projects.sort_by(|a, b| {
        b.last_ms.cmp(&a.last_ms).then_with(|| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        })
    });
    data.projects.truncate(MAX_PROJECTS);
    data
}

fn project_key(path: &str, name: &str) -> String {
    let p = path.trim().trim_end_matches(['/', '\\']);
    if !p.is_empty() {
        p.to_ascii_lowercase()
    } else {
        format!("name:{}", name.trim().to_ascii_lowercase())
    }
}

fn merge_project(map: &mut BTreeMap<String, FreecodeProject>, p: FreecodeProject) {
    let key = project_key(&p.path, &p.name);
    match map.get_mut(&key) {
        Some(cur) => {
            if cur.path.is_empty() {
                cur.path = p.path;
            }
            cur.session_count = cur.session_count.max(p.session_count);
            cur.last_ms = cur.last_ms.max(p.last_ms);
            if cur.name.is_empty() {
                cur.name = p.name;
            }
        }
        None => {
            map.insert(key, p);
        }
    }
}

fn clean_path(p: &str) -> String {
    let t = p.trim();
    let trimmed = t.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() || trimmed.ends_with(':') {
        t.to_string()
    } else {
        trimmed.to_string()
    }
}

fn path_name(path: &str) -> String {
    let t = clean_path(path);
    let base = t
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("project");
    if base.is_empty() {
        "project".into()
    } else {
        base.to_string()
    }
}

fn read_text(path: &Path) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    Some(text.trim_start_matches('\u{feff}').to_string())
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&read_text(path)?).ok()
}

fn file_mtime_ms(path: &Path) -> i64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn json_ms(v: &Value) -> i64 {
    match v {
        Value::Number(n) => num_ms(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => {
            let t = s.trim();
            if let Ok(n) = t.parse::<f64>() {
                num_ms(n)
            } else {
                iso_ms(t).unwrap_or(0)
            }
        }
        _ => 0,
    }
}

fn num_ms(f: f64) -> i64 {
    if !f.is_finite() || f <= 0.0 {
        return 0;
    }
    let n = if f >= 9.0e18 {
        i64::MAX
    } else {
        f.round() as i64
    };
    if n < 1_000_000_000_000 {
        n.saturating_mul(1000)
    } else {
        n
    }
}

fn iso_ms(s: &str) -> Option<i64> {
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
        return Some(dt.timestamp_millis());
    }
    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|dt| dt.and_utc().timestamp_millis())
}

fn first_str(v: &Value, keys: &[&str]) -> Option<String> {
    let obj = v.as_object()?;
    for k in keys {
        if let Some(s) = obj.get(*k).and_then(|x| x.as_str()) {
            let t = s.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

fn nested<'a>(v: &'a Value, path: &[&str]) -> Option<&'a Value> {
    let mut cur = v;
    for k in path {
        cur = cur.get(*k)?;
    }
    Some(cur)
}

fn first_ms(v: &Value, keys: &[&str]) -> Option<i64> {
    for k in keys {
        if let Some(x) = v.get(*k) {
            let t = json_ms(x);
            if t > 0 {
                return Some(t);
            }
        }
    }
    if let Some(time) = v.get("time").and_then(|x| x.as_object()) {
        for k in ["updated", "completed", "created"] {
            if let Some(x) = time.get(k) {
                let t = json_ms(x);
                if t > 0 {
                    return Some(t);
                }
            }
        }
    }
    None
}

fn email_in(v: &Value) -> Option<String> {
    let mut candidates: Vec<&Value> = vec![v];
    for k in [
        "user", "account", "profile", "session", "identity", "owner", "data",
    ] {
        if let Some(x) = v.get(k) {
            candidates.push(x);
        }
    }
    for obj in candidates {
        let Some(s) = obj.get("email").and_then(|x| x.as_str()) else {
            continue;
        };
        let t = s.trim();
        if !t.is_empty() && t.contains('@') && !t.chars().any(|c| c.is_whitespace()) {
            return Some(t.to_string());
        }
    }
    None
}

const TOKEN_KEYS: [&str; 10] = [
    "protectedSessionToken",
    "sessionToken",
    "accessToken",
    "refreshToken",
    "access_token",
    "refresh_token",
    "token",
    "dpopPrivateJwk",
    "privateKey",
    "idToken",
];

/// True when a JSON value holds a non-empty token-like string. Only the
/// presence is used; values are never copied into `FreecodeData`.
fn has_secret(v: &Value) -> bool {
    match v {
        Value::Object(map) => map.iter().any(|(k, val)| match val {
            Value::String(s) => !s.trim().is_empty() && TOKEN_KEYS.contains(&k.as_str()),
            Value::Object(_) | Value::Array(_) => has_secret(val),
            _ => false,
        }),
        Value::Array(items) => items.iter().any(has_secret),
        _ => false,
    }
}

fn read_account_file(
    base: &Path,
    rel: &Path,
    account: &mut Option<FreecodeAccount>,
    roots: &mut Vec<String>,
    notes: &mut Vec<String>,
) -> bool {
    let path = base.join(rel);
    let Ok(meta) = fs::symlink_metadata(&path) else {
        return false;
    };
    if !meta.file_type().is_file() {
        return false;
    }
    let disp = path.display().to_string();
    roots.push(disp.clone());
    let Some(value) = read_json(&path) else {
        notes.push(format!(
            "{} is not plain JSON (protected or encrypted); a freecode login may be present but its email cannot be read",
            rel.display()
        ));
        merge_account(
            account,
            Some(FreecodeAccount {
                email: None,
                logged_in: true,
                source: disp,
            }),
        );
        return true;
    };
    let email = email_in(&value);
    let logged = email.is_some() || has_secret(&value);
    if logged {
        merge_account(
            account,
            Some(FreecodeAccount {
                email,
                logged_in: true,
                source: disp,
            }),
        );
    } else {
        notes.push(format!(
            "{} has neither an email nor a token field; freecode login not detected",
            rel.display()
        ));
    }
    true
}

fn parse_harness_usage(path: &Path) -> Option<FreecodeUsage> {
    let v = read_json(path)?;
    let users = v.get("users")?.as_object()?;
    let mut best: Option<(f64, String, String)> = None;
    for user in users.values() {
        let Some(harnesses) = user.as_object() else {
            continue;
        };
        for (harness, hval) in harnesses {
            let Some(windows) = hval.get("windows").and_then(|w| w.as_array()) else {
                continue;
            };
            for w in windows {
                let Some(rem) = w.get("remaining").and_then(|x| x.as_f64()) else {
                    continue;
                };
                if !rem.is_finite() {
                    continue;
                }
                let label = w
                    .get("label")
                    .and_then(|x| x.as_str())
                    .unwrap_or("window")
                    .trim();
                let resets = w
                    .get("resetsAt")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let raw = format!("harness-usage-cache.json: {harness} · {label}");
                let better = best.as_ref().is_none_or(|(r, _, _)| rem < *r);
                if better {
                    best = Some((
                        rem,
                        if resets.is_empty() {
                            label.to_string()
                        } else {
                            resets
                        },
                        raw,
                    ));
                }
            }
        }
    }
    let (rem, resets_in, raw) = best?;
    Some(FreecodeUsage {
        window_pct_left: Some(rem.clamp(0.0, 100.0).round() as u8),
        resets_in,
        raw,
    })
}

fn pct_from(v: &Value, keys: &[&str], fraction: bool) -> Option<u8> {
    for k in keys {
        let Some(x) = v.get(*k) else { continue };
        let Some(n) = x.as_f64() else { continue };
        if !n.is_finite() {
            continue;
        }
        let pct = if fraction { n * 100.0 } else { n };
        return Some(pct.clamp(0.0, 100.0).round() as u8);
    }
    None
}

fn parse_usage_file(path: &Path) -> Option<FreecodeUsage> {
    let v = read_json(path)?;
    let pct = pct_from(
        &v,
        &[
            "window_pct_left",
            "pct_left",
            "remaining_percent",
            "remainingPercent",
            "percent_left",
            "remaining_pct",
            "percent",
        ],
        false,
    )
    .or_else(|| pct_from(&v, &["remaining_fraction", "fraction_left"], true))
    .or_else(|| {
        v.get("window")
            .and_then(|w| pct_from(w, &["pct_left", "remaining_percent", "percent"], false))
    });
    let resets = [
        "resets_in",
        "resetsIn",
        "resets_at",
        "resetsAt",
        "reset_at",
        "reset",
    ]
    .iter()
    .find_map(|k| v.get(*k))
    .map(|x| match x {
        Value::String(s) => s.trim().to_string(),
        Value::Number(_) => {
            let ms = json_ms(x);
            if ms > 0 {
                crate::util::fmt_datetime(ms)
            } else {
                String::new()
            }
        }
        _ => String::new(),
    })
    .unwrap_or_default();
    if pct.is_none() && resets.is_empty() {
        return None;
    }
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("usage.json");
    Some(FreecodeUsage {
        window_pct_left: pct,
        resets_in: resets,
        raw: name.to_string(),
    })
}

fn read_projects_file(path: &Path, out: &mut Vec<FreecodeProject>, notes: &mut Vec<String>) {
    let Some(text) = read_text(path) else {
        return;
    };
    let is_jsonl = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("jsonl"));
    if is_jsonl {
        let mut bad = 0usize;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            match serde_json::from_str::<Value>(line) {
                Ok(v) => push_projects_from_value(&v, out),
                Err(_) => bad += 1,
            }
        }
        if bad > 0 {
            notes.push(format!(
                "{bad} corrupt JSONL line(s) skipped in {}",
                path.display()
            ));
        }
        return;
    }
    match serde_json::from_str::<Value>(text.trim()) {
        Ok(v) => push_projects_from_value(&v, out),
        Err(_) => notes.push(format!(
            "corrupt freecode project file skipped: {}",
            path.display()
        )),
    }
}

fn push_projects_from_value(v: &Value, out: &mut Vec<FreecodeProject>) {
    match v {
        Value::Array(items) => {
            for it in items {
                push_project(it, out);
            }
        }
        Value::Object(map) => {
            if let Some(items) = map
                .get("projects")
                .or_else(|| map.get("items"))
                .and_then(|x| x.as_array())
            {
                for it in items {
                    push_project(it, out);
                }
            } else if map.contains_key("path")
                || map.contains_key("directory")
                || map.contains_key("name")
            {
                push_project(v, out);
            }
        }
        _ => {}
    }
}

fn push_project(v: &Value, out: &mut Vec<FreecodeProject>) {
    if !v.is_object() {
        return;
    }
    let path = first_str(v, &["path", "directory", "dir", "folder", "cwd", "root"])
        .map(|p| clean_path(&p))
        .unwrap_or_default();
    let mut name = first_str(v, &["name", "title", "project"]).unwrap_or_default();
    if name.is_empty() && !path.is_empty() {
        name = path_name(&path);
    }
    if name.is_empty() {
        return;
    }
    let session_count = v
        .get("session_count")
        .or_else(|| v.get("sessionCount"))
        .or_else(|| v.get("sessions_count"))
        .and_then(|x| x.as_u64())
        .map(|n| n as usize)
        .or_else(|| {
            v.get("sessions")
                .or_else(|| v.get("chats"))
                .and_then(|x| x.as_array())
                .map(|a| a.len())
        })
        .unwrap_or(0);
    let last_ms = first_ms(
        v,
        &[
            "last_ms",
            "lastMs",
            "updated_ms",
            "updatedMs",
            "updated_at",
            "updatedAt",
            "updated",
            "mtime",
            "last_active",
            "lastActive",
        ],
    )
    .unwrap_or(0);
    out.push(FreecodeProject {
        name: crate::util::one_line(&name, 80),
        path,
        session_count,
        last_ms,
    });
}

fn looks_like_session(v: &Value) -> bool {
    const KEYS: [&str; 16] = [
        "id",
        "session_id",
        "sessionId",
        "sessionID",
        "title",
        "name",
        "summary",
        "project_path",
        "projectPath",
        "directory",
        "cwd",
        "updated_ms",
        "updatedAt",
        "updated",
        "messages",
        "files",
    ];
    v.as_object()
        .is_some_and(|m| KEYS.iter().any(|k| m.contains_key(*k)))
}

fn clean_id_part(s: &str) -> String {
    s.replace('\\', "/")
}

fn scan_session_dir(
    dir: &Path,
    prefix: &str,
    out: &mut Vec<FreecodeSession>,
    notes: &mut Vec<String>,
    budget: &mut usize,
    found: &mut bool,
) {
    let mut stack: Vec<(PathBuf, String, usize)> = vec![(dir.to_path_buf(), prefix.to_string(), 0)];
    while let Some((cur, rel, depth)) = stack.pop() {
        if *budget == 0 {
            break;
        }
        let Ok(rd) = fs::read_dir(&cur) else {
            continue;
        };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries.into_iter().rev() {
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let child_rel = if rel.is_empty() {
                fname.to_string()
            } else {
                format!("{rel}/{fname}")
            };
            if meta.file_type().is_dir() {
                if depth < 4 {
                    stack.push((path, child_rel, depth + 1));
                }
                continue;
            }
            if !meta.file_type().is_file() {
                continue;
            }
            let is_known = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("json") || e.eq_ignore_ascii_case("jsonl"));
            if !is_known {
                continue;
            }
            if *budget == 0 {
                break;
            }
            *budget -= 1;
            *found = true;
            let id_prefix = child_rel
                .rsplit_once('.')
                .map(|(a, _)| a)
                .unwrap_or(child_rel.as_str());
            read_sessions_file(&path, &clean_id_part(id_prefix), out, notes);
        }
    }
}

fn read_sessions_file(
    path: &Path,
    id_prefix: &str,
    out: &mut Vec<FreecodeSession>,
    notes: &mut Vec<String>,
) {
    let Some(text) = read_text(path) else {
        return;
    };
    let fallback_ms = file_mtime_ms(path);
    let is_jsonl = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("jsonl"));
    if is_jsonl {
        let mut bad = 0usize;
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            match serde_json::from_str::<Value>(line) {
                Ok(v) => {
                    let fb = format!("{id_prefix}#{}", i + 1);
                    if let Some(s) = session_from_value(&v, &fb, fallback_ms) {
                        out.push(s);
                    }
                }
                Err(_) => bad += 1,
            }
        }
        if bad > 0 {
            notes.push(format!(
                "{bad} corrupt JSONL line(s) skipped in {}",
                path.display()
            ));
        }
        return;
    }
    match serde_json::from_str::<Value>(text.trim()) {
        Ok(v) => push_sessions_from_value(&v, id_prefix, fallback_ms, out),
        Err(_) => notes.push(format!(
            "corrupt freecode session file skipped: {}",
            path.display()
        )),
    }
}

fn push_sessions_from_value(
    v: &Value,
    id_prefix: &str,
    fallback_ms: i64,
    out: &mut Vec<FreecodeSession>,
) {
    match v {
        Value::Array(items) => {
            for (i, it) in items.iter().enumerate() {
                let fb = format!("{id_prefix}#{}", i + 1);
                if let Some(s) = session_from_value(it, &fb, fallback_ms) {
                    out.push(s);
                }
            }
        }
        Value::Object(map) => {
            let list = [
                "sessions",
                "chats",
                "conversations",
                "threads",
                "items",
                "history",
            ]
            .iter()
            .find_map(|k| map.get(*k).and_then(|x| x.as_array()));
            if let Some(items) = list {
                for (i, it) in items.iter().enumerate() {
                    let fb = format!("{id_prefix}#{}", i + 1);
                    if let Some(s) = session_from_value(it, &fb, fallback_ms) {
                        out.push(s);
                    }
                }
            } else {
                if let Some(s) = session_from_value(v, id_prefix, fallback_ms) {
                    out.push(s);
                }
            }
        }
        _ => {}
    }
}

fn project_path_of(v: &Value) -> String {
    if let Some(p) = first_str(
        v,
        &[
            "project_path",
            "projectPath",
            "directory",
            "dir",
            "cwd",
            "worktree",
            "workspace",
        ],
    ) {
        return clean_path(&p);
    }
    if let Some(s) = v
        .get("project")
        .filter(|x| x.is_object())
        .and_then(|p| first_str(p, &["path", "directory", "worktree", "root"]))
    {
        return clean_path(&s);
    }
    if let Some(Value::String(s)) = v.get("project") {
        let t = s.trim();
        if t.contains('/') || t.contains('\\') {
            return clean_path(t);
        }
    }
    if let Some(p) = nested(v, &["location", "directory"]).and_then(|x| x.as_str()) {
        return clean_path(p);
    }
    String::new()
}

fn model_of(v: &Value) -> String {
    let raw = match v.get("model") {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Object(_)) => v
            .get("model")
            .and_then(|m| first_str(m, &["id", "name", "modelID", "modelId"]))
            .unwrap_or_default(),
        _ => first_str(v, &["model_id", "modelId", "modelID"]).unwrap_or_default(),
    };
    crate::util::one_line(&raw, 60)
}

fn push_changed(list: &mut Vec<String>, p: String) {
    let p = crate::util::one_line(&p, 200);
    if p.is_empty() || list.contains(&p) {
        return;
    }
    if list.len() < MAX_CHANGED {
        list.push(p);
    }
}

fn extract_changed(v: &Value) -> (Vec<String>, Option<u32>) {
    const KEYS: [&str; 7] = [
        "changed_files",
        "changedFiles",
        "files_changed",
        "filesChanged",
        "files",
        "changed",
        "diffs",
    ];
    let mut list: Vec<String> = Vec::new();
    let mut count: Option<u32> = None;
    for k in ["files_changed", "filesChanged", "files_count", "filesCount"] {
        if let Some(n) = v.get(k).and_then(|x| x.as_u64()) {
            count = Some(n.min(u32::MAX as u64) as u32);
            break;
        }
    }
    for k in KEYS {
        let Some(val) = v.get(k) else { continue };
        match val {
            Value::Array(items) => {
                count.get_or_insert(items.len().min(u32::MAX as usize) as u32);
                for it in items {
                    let p = match it {
                        Value::String(s) => s.trim().to_string(),
                        Value::Object(_) => first_str(
                            it,
                            &["path", "file", "filename", "file_path", "filePath", "name"],
                        )
                        .unwrap_or_default(),
                        _ => String::new(),
                    };
                    push_changed(&mut list, p);
                }
                break;
            }
            Value::Object(map) => {
                if let Some(p) = first_str(val, &["path", "file", "filename"]) {
                    push_changed(&mut list, p);
                    count.get_or_insert(1);
                } else {
                    count.get_or_insert(map.len().min(u32::MAX as usize) as u32);
                    for (path, sub) in map {
                        if sub.is_null() {
                            continue;
                        }
                        push_changed(&mut list, path.clone());
                    }
                }
                break;
            }
            Value::Number(n) => {
                let n = n.as_u64().unwrap_or(0).min(u32::MAX as u64) as u32;
                count.get_or_insert(n);
            }
            _ => {}
        }
    }
    if !list.is_empty() {
        count.get_or_insert(list.len() as u32);
    }
    (list, count)
}

fn session_from_value(v: &Value, fallback_id: &str, fallback_ms: i64) -> Option<FreecodeSession> {
    if !v.is_object() || !looks_like_session(v) {
        return None;
    }
    let id = first_str(
        v,
        &[
            "id",
            "session_id",
            "sessionId",
            "sessionID",
            "uuid",
            "conversation_id",
            "conversationId",
        ],
    )
    .unwrap_or_else(|| fallback_id.to_string());
    let title_raw = first_str(
        v,
        &["title", "name", "summary", "subject", "prompt", "label"],
    )
    .unwrap_or_default();
    let title = if title_raw.is_empty() {
        "(untitled)".to_string()
    } else {
        crate::util::one_line(&title_raw, 140)
    };
    let project_path = project_path_of(v);
    let updated_ms = first_ms(
        v,
        &[
            "updated_ms",
            "updatedMs",
            "updated_at",
            "updatedAt",
            "updated",
            "mtime",
            "last_ms",
            "lastMs",
            "created_at",
            "createdAt",
            "created",
        ],
    )
    .unwrap_or(fallback_ms);
    let status = first_str(v, &["status", "state"])
        .map(|s| crate::util::one_line(&s, 24))
        .unwrap_or_else(|| "saved".to_string());
    let model = model_of(v);
    let (changed, count) = extract_changed(v);
    let files_changed = count.unwrap_or(changed.len() as u32);
    Some(FreecodeSession {
        id,
        title,
        project_path,
        updated_ms,
        status,
        model,
        files_changed,
        changed,
    })
}

/// Lowercase, trimmed email for comparisons; `None` when blank.
pub fn normalized_email(email: &str) -> Option<String> {
    let key = normalize_email(email);
    if key.is_empty() { None } else { Some(key) }
}

// ------------------------------------------------------------------ CORE-9 CLI adapter
//
// Automatic sends into freecode go only through the official interactive
// freecode CLI in a real PTY (a WORKBENCH terminal tab). There is no wrapper,
// no API proxy, and no extra flags: BuffDeck starts `freecode`, waits for the
// TUI to draw, and types the prompt. freecode uses the same real sign-in and
// data as freecode Desktop (unified account rule), so no config folder is
// isolated here. Check freecode's terms and its session-licensing setting
// before you send sensitive code.

/// Env override for the freecode interactive CLI binary (tests and custom installs).
pub const CLI_BIN_ENV: &str = "BUFFDECK_FREECODE_BIN";

/// Warning shown in the freecode terminal: real account, terms and
/// session-licensing check, official interactive CLI only.
pub const CLI_WARNING: &str = "freecode uses your real freecode account on this PC (unified rule: the same account on every surface). BuffDeck types prompts into the official interactive freecode CLI only (no wrapper, no API proxy). Check freecode's terms and its session-licensing setting before you send sensitive code.";

/// Launch plan for the official freecode interactive CLI (CORE-9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliLaunch {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: String,
    pub warning: String,
}

/// True when `path` is the freecode Desktop Electron app, not the CLI. The
/// Desktop binary must never be started as an interactive CLI: Linux installs
/// use `/opt/freecode/freecode`, Windows installs live under
/// `%LOCALAPPDATA%\Programs\freecode\`.
pub fn is_desktop_binary(path: &Path) -> bool {
    let norm = path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    if norm.ends_with(".cmd") || norm.ends_with(".bat") || norm.ends_with(".ps1") {
        return false;
    }
    norm.ends_with("/opt/freecode/freecode") || norm.contains("/programs/freecode/")
}

/// Pick the freecode CLI binary: an explicit override, then `freecode` on
/// PATH (Windows also `freecode.cmd`, `freecode.exe`, `freecode.bat`), then
/// the Windows npm shim `%APPDATA%\npm\freecode.cmd`. Desktop binaries are
/// skipped. Pure except for the `exists` check.
pub fn cli_binary_in(
    override_bin: Option<&Path>,
    path_dirs: &[PathBuf],
    appdata: Option<&Path>,
    is_windows: bool,
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if let Some(p) = override_bin {
        return exists(p).then(|| p.to_path_buf());
    }
    let names: &[&str] = if is_windows {
        &["freecode.cmd", "freecode.exe", "freecode.bat", "freecode"]
    } else {
        &["freecode"]
    };
    for dir in path_dirs {
        for name in names {
            let cand = dir.join(name);
            if exists(&cand) && !is_desktop_binary(&cand) {
                return Some(cand);
            }
        }
    }
    if is_windows && let Some(roaming) = appdata {
        let cand = roaming.join("npm").join("freecode.cmd");
        if exists(&cand) {
            return Some(cand);
        }
    }
    None
}

/// Locate the official freecode interactive CLI on this PC.
pub fn cli_binary() -> Option<PathBuf> {
    if let Some(raw) = std::env::var_os(CLI_BIN_ENV)
        && !raw.is_empty()
    {
        let p = PathBuf::from(raw);
        return cli_binary_in(Some(&p), &[], None, false, |x| x.is_file());
    }
    let path_dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    let appdata = std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    cli_binary_in(None, &path_dirs, appdata.as_deref(), cfg!(windows), |x| {
        if !x.is_file() {
            return false;
        }
        // On Linux the Desktop app installs `/usr/bin/freecode ->
        // /opt/freecode/freecode` (Electron). Check the real target too: the
        // Desktop bundle is not the interactive CLI.
        if !cfg!(windows)
            && let Ok(real) = fs::canonicalize(x)
            && is_desktop_binary(&real)
        {
            return false;
        }
        true
    })
}

/// Build the PTY launch for the official freecode interactive CLI in `cwd`.
/// No isolated config and no extra flags: freecode uses the same real sign-in
/// and data as freecode Desktop.
pub fn launch_spec(cwd: &str) -> Result<CliLaunch, String> {
    let Some(program) = cli_binary() else {
        return Err(format!(
            "freecode CLI not found. Install the freecode CLI or put `freecode` on PATH (or set {}).",
            CLI_BIN_ENV
        ));
    };
    if is_desktop_binary(&program) {
        return Err(
            "freecode Desktop is not the interactive CLI. Put the freecode CLI on PATH or set BUFFDECK_FREECODE_BIN."
                .into(),
        );
    }
    let bd_home = crate::config::buffdeck_home();
    let env = vec![
        ("BUFFDECK_AGENT".to_string(), "freecode".to_string()),
        (
            "BUFFDECK_HOME".to_string(),
            bd_home.to_string_lossy().to_string(),
        ),
    ];
    Ok(CliLaunch {
        program,
        args: Vec::new(),
        env,
        cwd: cwd.to_string(),
        warning: CLI_WARNING.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-freecode-test-{tag}-{}-{}",
            std::process::id(),
            crate::util::now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(base: &Path, rel: &str, text: &str) {
        let p = base.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(p, text).unwrap();
    }

    #[test]
    fn empty_and_missing_bases_are_not_found() {
        let dir = temp_dir("empty");
        let d = read_freecode_from(&dir);
        assert!(!d.found);
        assert!(d.projects.is_empty());
        assert!(d.sessions.is_empty());
        assert!(d.notes.iter().any(|n| n.contains("no freecode data")));
        let _ = fs::remove_dir_all(&dir);

        let missing = std::env::temp_dir().join("buffdeck-freecode-test-does-not-exist-xyz");
        let d = read_freecode_from(&missing);
        assert!(!d.found);
        assert!(d.notes.iter().any(|n| n.contains("not found")));
    }

    #[test]
    fn reads_projects_sessions_usage_and_account_without_tokens() {
        let dir = temp_dir("full");
        write(
            &dir,
            "projects.json",
            r#"[{"name":"Game","path":"/home/me/game","session_count":2,"last_ms":1700000000000}]"#,
        );
        write(
            &dir,
            "sessions.jsonl",
            concat!(
                r#"{"id":"s1","title":"Build level","project_path":"/home/me/game/","updated":1700000000,"status":"done","model":{"id":"free-model"},"files_changed":14,"changed_files":["a.rs",{"path":"b.rs"},"a.rs"]}"#,
                "\n",
                "not json at all\n",
                r#"{"sessionId":"s2","title":"Fix bug","directory":"/home/me/other","updatedAt":"2026-12-21T10:00:00Z","changed":{"x.ts":1,"y.ts":2}}"#,
                "\n",
            ),
        );
        write(
            &dir,
            "usage.json",
            r#"{"remaining_percent":62,"resets_in":"3h"}"#,
        );
        write(
            &dir,
            "session.json",
            r#"{"email":"User@Example.com","accessToken":"super-secret-token-value"}"#,
        );
        let d = read_freecode_from(&dir);
        assert!(d.found);
        assert_eq!(d.projects.len(), 2);
        let game = d.projects.iter().find(|p| p.name == "Game").unwrap();
        assert_eq!(game.path, "/home/me/game");
        assert_eq!(game.session_count, 2);
        assert_eq!(game.last_ms, 1_700_000_000_000);
        let other = d.projects.iter().find(|p| p.name == "other").unwrap();
        assert_eq!(other.session_count, 1);

        assert_eq!(d.sessions.len(), 2);
        let s1 = d.sessions.iter().find(|s| s.id == "s1").unwrap();
        assert_eq!(s1.title, "Build level");
        assert_eq!(s1.project_path, "/home/me/game");
        assert_eq!(s1.files_changed, 14);
        assert_eq!(s1.changed.len(), 2);
        assert_eq!(s1.changed[0], "a.rs");
        assert_eq!(s1.model, "free-model");
        assert_eq!(s1.updated_ms, 1_700_000_000_000);
        let s2 = d.sessions.iter().find(|s| s.id == "s2").unwrap();
        // JSON objects without preserved order come out key-sorted.
        assert_eq!(s2.changed, vec!["x.ts".to_string(), "y.ts".to_string()]);
        assert!(s2.updated_ms > 1_700_000_000_000);
        assert!(
            d.notes
                .iter()
                .any(|n| n.contains("1 corrupt JSONL line(s) skipped"))
        );

        let usage = d.usage.as_ref().unwrap();
        assert_eq!(usage.window_pct_left, Some(62));
        assert_eq!(usage.resets_in, "3h");
        let account = d.account.as_ref().unwrap();
        assert!(account.logged_in);
        assert_eq!(account.email.as_deref(), Some("User@Example.com"));
        let json = serde_json::to_string(&d).unwrap();
        assert!(!json.contains("super-secret-token-value"));
        assert!(!json.contains("accessToken"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_harness_usage_and_protected_session() {
        let dir = temp_dir("harness");
        write(
            &dir,
            "harness-usage-cache.json",
            r#"{"users":{"u1":{"claude":{"windows":[{"id":"primary","label":"5h","remaining":71.4,"resetsAt":"2026-12-21T20:00:00Z"},{"id":"weekly","label":"Weekly","remaining":18.6}]},"codex":{"windows":[]}}}}"#,
        );
        write(
            &dir,
            "session.json",
            r#"{"version":2,"protection":"electron-safe-storage","protectedSessionToken":"cipher-text-xyz"}"#,
        );
        let d = read_freecode_from(&dir);
        assert!(d.found);
        let usage = d.usage.as_ref().unwrap();
        assert_eq!(usage.window_pct_left, Some(19));
        assert_eq!(usage.resets_in, "Weekly");
        assert!(usage.raw.starts_with("harness-usage-cache.json"));
        assert!(
            d.notes
                .iter()
                .any(|n| n.contains("delegated harness windows"))
        );
        let account = d.account.as_ref().unwrap();
        assert!(account.logged_in);
        assert_eq!(account.email, None);
        assert!(account.source.ends_with("session.json"));
        let json = serde_json::to_string(&d).unwrap();
        assert!(!json.contains("cipher-text-xyz"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_sqlite_db_is_noted_and_tolerated() {
        let dir = temp_dir("db");
        write(&dir, "data/opencode/opencode.db", "SQLite format 3\0");
        let d = read_freecode_from(&dir);
        assert!(d.found);
        assert!(d.projects.is_empty());
        assert!(d.sessions.is_empty());
        assert!(
            d.notes
                .iter()
                .any(|n| n.contains("opencode.db") && n.contains("SQLite"))
        );
        assert!(d.roots.iter().any(|r| r.ends_with("opencode.db")));
        let _ = fs::remove_dir_all(&dir);
    }

    fn create_opencode_db(path: &Path, sql: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(sql).unwrap();
    }

    #[test]
    fn reads_sqlite_projects_sessions_models_and_changed_files() {
        let dir = temp_dir("sqlite-full");
        let db = dir.join("data/opencode/opencode.db");
        create_opencode_db(
            &db,
            r#"
            CREATE TABLE project (id TEXT PRIMARY KEY, worktree TEXT, name TEXT, time_updated INTEGER);
            CREATE TABLE session (id TEXT PRIMARY KEY, project_id TEXT, directory TEXT, title TEXT,
                time_created INTEGER, time_updated INTEGER, time_archived INTEGER,
                summary_files INTEGER, summary_diffs TEXT);
            CREATE TABLE message (id TEXT PRIMARY KEY, session_id TEXT, data TEXT);
            CREATE TABLE part (id TEXT PRIMARY KEY, message_id TEXT, session_id TEXT, data TEXT);
            INSERT INTO project VALUES ('p1', '/home/me/game/', 'game', 1700000000000);
            INSERT INTO session VALUES ('s1', 'p1', '/home/me/game', 'Build level',
                1700000000000, 1700000500000, 0, 3,
                '[{"file":"src/main.rs"},{"path":"README.md"}]');
            INSERT INTO session VALUES ('s2', 'p1', '/home/me/game', 'Old archived',
                1700000000000, 1700000600000, 1700000700000, 0, NULL);
            INSERT INTO session VALUES ('s3', NULL, '/home/me/other', '',
                1700000100, 1700000100, 0, NULL, NULL);
            INSERT INTO message VALUES ('m1', 's1', '{"role":"assistant","modelID":"free-vision-1"}');
            INSERT INTO message VALUES ('m2', 's1', '{"role":"user"}');
            INSERT INTO part VALUES ('pt1', 'm1', 's1',
                '{"type":"tool","state":{"input":{"filePath":"src/lib.rs"}}}');
            INSERT INTO part VALUES ('pt2', 'm1', 's1',
                '{"type":"text","text":"{\"filePath\":\"ignored.rs\"}"}');
            "#,
        );
        let d = read_freecode_from(&dir);
        assert!(d.found, "notes: {:?}", d.notes);
        // s2 is archived, so only s1 and s3 remain.
        assert_eq!(d.sessions.len(), 2, "notes: {:?}", d.notes);
        let s1 = d.sessions.iter().find(|s| s.id == "s1").unwrap();
        assert_eq!(s1.title, "Build level");
        assert_eq!(s1.project_path, "/home/me/game");
        assert_eq!(s1.updated_ms, 1_700_000_500_000);
        assert_eq!(s1.model, "free-vision-1");
        assert_eq!(s1.files_changed, 3);
        assert_eq!(
            s1.changed,
            vec![
                "src/main.rs".to_string(),
                "README.md".to_string(),
                "src/lib.rs".to_string()
            ]
        );
        let s3 = d.sessions.iter().find(|s| s.id == "s3").unwrap();
        assert_eq!(s3.title, "Untitled session");
        assert_eq!(s3.project_path, "/home/me/other");
        // Seconds in SQLite become milliseconds.
        assert_eq!(s3.updated_ms, 1_700_000_100_000);
        assert_eq!(s3.model, "");

        assert_eq!(d.projects.len(), 2);
        let game = d.projects.iter().find(|p| p.name == "game").unwrap();
        assert_eq!(game.path, "/home/me/game");
        assert_eq!(game.session_count, 1);
        assert_eq!(game.last_ms, 1_700_000_500_000);
        let other = d.projects.iter().find(|p| p.name == "other").unwrap();
        assert_eq!(other.session_count, 1);
        assert!(
            !d.notes
                .iter()
                .any(|n| n.contains("not decoded") || n.contains("could not open")),
            "unexpected notes: {:?}",
            d.notes
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_sqlite_v2_schema_like_freecode_rc2027() {
        // Shape taken from the real Linux PC database (freecode Desktop
        // 0.1.0-rc.2027): project, session_v2 (JSON model column),
        // session_message (type + data) and session_part (type + data).
        let dir = temp_dir("sqlite-v2");
        let db = dir.join("data/opencode/opencode.db");
        create_opencode_db(
            &db,
            r#"
            CREATE TABLE project (id TEXT PRIMARY KEY, worktree TEXT, vcs TEXT, name TEXT,
                time_created INTEGER, time_updated INTEGER, time_archived INTEGER);
            CREATE TABLE session_v2 (id TEXT PRIMARY KEY, project_id TEXT, directory TEXT, title TEXT,
                model TEXT, time_created INTEGER, time_updated INTEGER, time_archived INTEGER,
                summary_files INTEGER, summary_diffs TEXT);
            CREATE TABLE session_message (id TEXT, session_id TEXT, type TEXT, seq INTEGER, data TEXT);
            CREATE TABLE session_part (message_id TEXT, session_id TEXT, ordinal INTEGER, type TEXT, data TEXT);
            INSERT INTO project VALUES ('bcf', '/home/me/Projects', NULL, NULL, 1797888644665, 1797888644665, NULL);
            INSERT INTO session_v2 VALUES ('ses_1', 'bcf', '/home/me/Projects', 'New chat',
                '{"id":"gemini-neon","providerID":"freecode"}', 1797888644665, 1797889073010, NULL, NULL, NULL);
            INSERT INTO session_message VALUES ('m1', 'ses_1', 'assistant', 1,
                '{"model":{"id":"gemini-neon","providerID":"freecode"}}');
            INSERT INTO session_part VALUES ('m1', 'ses_1', 1, 'tool',
                '{"type":"tool","name":"read","state":{"input":{"path":"/home/me/Projects"}}}');
            INSERT INTO session_part VALUES ('m1', 'ses_1', 2, 'tool',
                '{"type":"tool","name":"edit","state":{"input":{"filePath":"/home/me/game/src/main.rs"}}}');
            INSERT INTO session_part VALUES ('m1', 'ses_1', 3, 'tool',
                '{"type":"tool","name":"shell","state":{"input":{"command":"ls"}}}');
            "#,
        );
        let d = read_freecode_from(&dir);
        assert!(d.found, "notes: {:?}", d.notes);
        assert_eq!(d.sessions.len(), 1, "notes: {:?}", d.notes);
        let s = &d.sessions[0];
        assert_eq!(s.id, "ses_1");
        assert_eq!(s.title, "New chat");
        assert_eq!(s.project_path, "/home/me/Projects");
        assert_eq!(s.model, "gemini-neon");
        assert_eq!(s.updated_ms, 1_797_889_073_010);
        assert_eq!(s.files_changed, 1);
        assert_eq!(s.changed, vec!["/home/me/game/src/main.rs".to_string()]);
        assert_eq!(d.projects.len(), 1);
        assert_eq!(d.projects[0].path, "/home/me/Projects");
        assert_eq!(d.projects[0].session_count, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_sqlite_with_minimal_session_only_schema() {
        let dir = temp_dir("sqlite-min");
        let db = dir.join("opencode.db");
        create_opencode_db(
            &db,
            r#"
            CREATE TABLE session (id TEXT, title TEXT, directory TEXT, time_updated INTEGER);
            INSERT INTO session VALUES ('m1', 'Minimal chat', '/work/app/', 1700000000000);
            "#,
        );
        let d = read_freecode_from(&dir);
        assert!(d.found, "notes: {:?}", d.notes);
        assert_eq!(d.sessions.len(), 1, "notes: {:?}", d.notes);
        assert_eq!(d.sessions[0].title, "Minimal chat");
        assert_eq!(d.sessions[0].project_path, "/work/app");
        assert_eq!(d.sessions[0].updated_ms, 1_700_000_000_000);
        assert_eq!(d.projects.len(), 1);
        assert_eq!(d.projects[0].name, "app");
        assert_eq!(d.projects[0].session_count, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sqlite_without_engine_tables_is_noted() {
        let dir = temp_dir("sqlite-empty");
        let db = dir.join("data/opencode/opencode.db");
        create_opencode_db(&db, "CREATE TABLE other (id INTEGER);");
        let d = read_freecode_from(&dir);
        assert!(d.found);
        assert!(d.sessions.is_empty());
        assert!(
            d.notes
                .iter()
                .any(|n| n.contains("opencode.db") && n.contains("no project or session table")),
            "notes: {:?}",
            d.notes
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_files_are_tolerated() {
        let dir = temp_dir("corrupt");
        write(&dir, "sessions.json", "{not json");
        write(&dir, "projects.json", "[[[");
        write(&dir, "session.json", "garbage");
        let d = read_freecode_from(&dir);
        assert!(d.found);
        assert!(d.sessions.is_empty());
        assert!(d.projects.is_empty());
        assert!(
            d.notes
                .iter()
                .any(|n| n.contains("corrupt freecode session file"))
        );
        assert!(
            d.notes
                .iter()
                .any(|n| n.contains("corrupt freecode project file"))
        );
        let account = d.account.as_ref().unwrap();
        assert!(account.logged_in);
        assert_eq!(account.email, None);
        assert!(d.notes.iter().any(|n| n.contains("not plain JSON")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_dir_scan_rolls_up_and_caps_changed_files() {
        let dir = temp_dir("scan");
        let many: Vec<String> = (0..20).map(|i| format!("\"f{i}.rs\"")).collect();
        let body = format!(
            r#"{{"id":"a1","title":"Older","project_path":"/w/proj","updated_ms":1000,"files_changed":20,"changed_files":[{}]}}"#,
            many.join(",")
        );
        write(&dir, "sessions/a.json", &body);
        write(
            &dir,
            "sessions/sub/b.json",
            r#"{"id":"b1","title":"Newer","project_path":"/w/proj","updated_ms":5000}"#,
        );
        let d = read_freecode_from(&dir);
        assert!(d.found);
        assert_eq!(d.sessions.len(), 2);
        let a = d.sessions.iter().find(|s| s.id == "a1").unwrap();
        assert_eq!(a.changed.len(), MAX_CHANGED);
        assert_eq!(a.files_changed, 20);
        assert_eq!(d.sessions[0].id, "b1");
        let p = d.projects.iter().find(|p| p.path == "/w/proj").unwrap();
        assert_eq!(p.name, "proj");
        assert_eq!(p.session_count, 2);
        // Small numeric timestamps are seconds and are scaled to ms.
        assert_eq!(p.last_ms, 5_000_000);

        // Explicit project name wins over the rollup name.
        write(
            &dir,
            "projects.json",
            r#"{"projects":[{"path":"/w/proj","name":"My Game"}]}"#,
        );
        let d = read_freecode_from(&dir);
        let p = d.projects.iter().find(|p| p.path == "/w/proj").unwrap();
        assert_eq!(p.name, "My Game");
        assert_eq!(p.session_count, 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn duplicate_sessions_keep_newest_and_profiles_are_read() {
        let dir = temp_dir("profiles");
        write(
            &dir,
            "sessions.json",
            r#"[{"id":"dup","title":"Old","updated_ms":1000},{"id":"dup","title":"New","updated_ms":2000}]"#,
        );
        write(
            &dir,
            "profiles/work/session.json",
            r#"{"email":"work@example.com"}"#,
        );
        write(&dir, "session.json", r#"{"email":"main@example.com"}"#);
        let d = read_freecode_from(&dir);
        assert_eq!(d.sessions.len(), 1);
        assert_eq!(d.sessions[0].title, "New");
        let account = d.account.as_ref().unwrap();
        assert_eq!(account.email.as_deref(), Some("main@example.com"));
        assert!(d.projects.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn harness_conversations_dir_is_scanned() {
        let dir = temp_dir("hconv");
        write(
            &dir,
            "harness-conversations/u/p/claude/1.json",
            r#"{"id":"c1","title":"Harness chat","project":"/w/p","updatedAt":"2026-12-20T08:00:00Z"}"#,
        );
        let d = read_freecode_from(&dir);
        assert!(d.found);
        assert_eq!(d.sessions.len(), 1);
        assert_eq!(d.sessions[0].title, "Harness chat");
        assert_eq!(d.projects.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn account_warning_cases() {
        assert_eq!(account_warning(None, None, None), None);
        assert_eq!(account_warning(Some("  "), None, Some("")), None);
        assert_eq!(
            account_warning(Some("Me@Example.com "), Some("me@example.com"), None),
            None
        );
        assert_eq!(account_warning(Some("only@example.com"), None, None), None);
        let w = account_warning(Some("a@example.com"), Some("b@example.com"), None).unwrap();
        assert!(w.contains("desktop"));
        assert!(w.contains("cli"));
        assert!(w.contains("one account on every surface"));
        assert!(!w.contains("a@example.com"));
        assert!(!w.contains("b@example.com"));

        let w3 = account_warning(
            Some("a@example.com"),
            Some("a@example.com"),
            Some("c@example.com"),
        )
        .unwrap();
        assert!(w3.contains("desktop, cli, web"));
        assert_eq!(
            account_warning(None, Some("a@example.com"), Some("A@EXAMPLE.COM")),
            None
        );
    }

    #[test]
    fn surfaces_accounts_and_warning() {
        let dir = temp_dir("accounts");
        let desktop = dir.join("desktop");
        let cli = dir.join("cli");
        write(&desktop, "session.json", r#"{"email":"Me@Example.com"}"#);
        write(&cli, "session.json", r#"{"email":"me@example.com"}"#);
        let a =
            read_freecode_accounts_from(std::slice::from_ref(&desktop), std::slice::from_ref(&cli));
        assert_eq!(a.desktop.len(), 1);
        assert_eq!(a.cli.len(), 1);
        assert_eq!(a.desktop[0].email.as_deref(), Some("Me@Example.com"));
        assert!(a.desktop[0].logged_in);
        assert!(accounts_warning(&a).is_none());

        // Different accounts on Desktop and CLI warn; emails stay out of text.
        write(&cli, "session.json", r#"{"email":"other@example.com"}"#);
        let a =
            read_freecode_accounts_from(std::slice::from_ref(&desktop), std::slice::from_ref(&cli));
        let w = accounts_warning(&a).unwrap();
        assert!(w.contains("desktop, cli"));
        assert!(w.contains("one account on every surface"));
        assert!(!w.contains("example.com"));

        // Protected (non-JSON) login: signed in, email unknown, no warning.
        write(&desktop, "session.json", "not json at all");
        let a =
            read_freecode_accounts_from(std::slice::from_ref(&desktop), std::slice::from_ref(&cli));
        assert!(a.desktop[0].logged_in);
        assert_eq!(a.desktop[0].email, None);
        assert!(accounts_warning(&a).is_none());

        // Two accounts in one client folder (profile copies) warn.
        write(&desktop, "session.json", r#"{"email":"a@example.com"}"#);
        write(
            &desktop,
            "profiles/work/session.json",
            r#"{"email":"b@example.com"}"#,
        );
        let a = read_freecode_accounts_from(std::slice::from_ref(&desktop), &[dir.join("none")]);
        assert_eq!(a.desktop.len(), 2);
        let w = accounts_warning(&a).unwrap();
        assert!(w.contains("more than one account signed in on desktop"));
        assert!(!w.contains("example.com"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_signature_changes_with_files_and_candidates() {
        let dir = temp_dir("sig");
        let other = temp_dir("sig-other");
        let a = freecode_cache_sig(std::slice::from_ref(&dir));
        let b = freecode_cache_sig(std::slice::from_ref(&dir));
        assert_eq!(a, b);
        assert_ne!(a, freecode_cache_sig(std::slice::from_ref(&other)));
        write(&dir, "session.json", "{\"email\":\"a@example.com\"}");
        let c = freecode_cache_sig(std::slice::from_ref(&dir));
        assert_ne!(a, c);
        write(&dir, "data/opencode/opencode.db", "not-a-db");
        let d = freecode_cache_sig(std::slice::from_ref(&dir));
        assert_ne!(c, d);
        write(&dir, "data/opencode/opencode.db-wal", "wal");
        let e = freecode_cache_sig(std::slice::from_ref(&dir));
        assert_ne!(d, e);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&other);
    }

    #[test]
    fn home_candidates_cover_discovered_layout() {
        let c = home_candidates();
        assert!(!c.is_empty());
        let has = |suffix: &str| {
            c.iter()
                .any(|p| p.to_string_lossy().replace('\\', "/").ends_with(suffix))
        };
        assert!(has(".freecode/native/desktop"));
        assert!(has(".freecode/native/terminal"));
        assert!(has(".freecode/native"));
        if cfg!(windows) {
            assert!(has("freecode-desktop"));
        } else {
            assert!(has(".config/freecode"));
        }
        // cli_present must be a quiet, side-effect-free check.
        let _ = cli_present();
    }

    #[test]
    fn cli_binary_prefers_override_and_skips_desktop_binaries() {
        let none = |_: &Path| false;
        let override_p = Path::new("/tmp/fake/freecode");
        let only_override = |p: &Path| p == override_p;
        assert_eq!(
            cli_binary_in(Some(override_p), &[], None, false, only_override),
            Some(override_p.to_path_buf())
        );
        // A missing override is returned as None (never silently falls back).
        assert_eq!(
            cli_binary_in(
                Some(Path::new("/tmp/missing/freecode")),
                &[],
                None,
                false,
                only_override
            ),
            None
        );
        // On Unix only `freecode` on PATH counts.
        let dirs = vec![PathBuf::from("/usr/local/bin")];
        let on_path = |p: &Path| p == Path::new("/usr/local/bin/freecode");
        assert_eq!(
            cli_binary_in(None, &dirs, None, false, on_path),
            Some(PathBuf::from("/usr/local/bin/freecode"))
        );
        assert_eq!(
            cli_binary_in(None, &dirs, None, true, on_path)
                .map(|p| p.file_name().unwrap().to_owned()),
            Some("freecode".into())
        );
        // Windows: npm shim, then the npm folder, skipping the Desktop app.
        let win_dirs = vec![PathBuf::from(
            "C:\\Users\\x\\AppData\\Local\\Programs\\freecode",
        )];
        let desktop = |p: &Path| {
            p == Path::new("C:\\Users\\x\\AppData\\Local\\Programs\\freecode\\freecode.exe")
        };
        assert_eq!(cli_binary_in(None, &win_dirs, None, true, desktop), None);
        // Build the shim path with the same `join` the lookup uses so the test
        // also passes on Unix hosts (where `join` uses `/`, not `\`).
        let roaming = Path::new("C:\\Users\\x\\AppData\\Roaming");
        let npm_shim = roaming.join("npm").join("freecode.cmd");
        let win_env = |p: &Path| p == npm_shim || desktop(p);
        assert_eq!(
            cli_binary_in(None, &win_dirs, Some(roaming), true, win_env),
            Some(npm_shim)
        );
        // Nothing installed.
        assert_eq!(cli_binary_in(None, &dirs, None, false, none), None);
    }

    #[test]
    fn desktop_binaries_are_not_the_cli() {
        assert!(is_desktop_binary(Path::new("/opt/freecode/freecode")));
        assert!(is_desktop_binary(Path::new(
            "C:\\Users\\x\\AppData\\Local\\Programs\\freecode\\freecode.exe"
        )));
        assert!(!is_desktop_binary(Path::new(
            "C:\\Users\\x\\AppData\\Roaming\\npm\\freecode.cmd"
        )));
        assert!(!is_desktop_binary(Path::new("/usr/local/bin/freecode")));
        assert!(CLI_WARNING.contains("session-licensing"));
        assert!(CLI_WARNING.contains("no wrapper"));
    }
}
