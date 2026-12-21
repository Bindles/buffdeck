use super::git::{GitCtx, git_out, parse_status};
use super::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> TempDir {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "buffdeck-code-test-{}-{}-{}",
            std::process::id(),
            tag,
            n
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        TempDir { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn git(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_AUTHOR_NAME", "BuffDeck Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
        .env("GIT_COMMITTER_NAME", "BuffDeck Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
        .output()
        .expect("run git")
}

fn init_repo(dir: &Path) {
    assert!(git(dir, &["init", "-q"]).status.success());
    assert!(
        git(dir, &["config", "user.name", "BuffDeck Test"])
            .status
            .success()
    );
    assert!(
        git(dir, &["config", "user.email", "test@example.invalid"])
            .status
            .success()
    );
}

fn commit_all(dir: &Path, msg: &str) {
    assert!(git(dir, &["add", "-A"]).status.success());
    assert!(git(dir, &["commit", "-q", "-m", msg]).status.success());
}

#[test]
fn valid_worktree_name_rules() {
    assert!(valid_worktree_name("fix-1"));
    assert!(valid_worktree_name("a_b2"));
    assert!(valid_worktree_name("x"));
    assert!(!valid_worktree_name(""));
    assert!(!valid_worktree_name("   "));
    assert!(!valid_worktree_name("Bad"));
    assert!(!valid_worktree_name("has space"));
    assert!(!valid_worktree_name("a/b"));
    assert!(!valid_worktree_name("../x"));
    assert!(!valid_worktree_name(&"a".repeat(33)));
}

#[test]
fn scan_tree_sorts_skips_and_reports_errors() {
    let tmp = TempDir::new("tree");
    let root = tmp.path();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("node_modules")).unwrap();
    fs::create_dir_all(root.join("target")).unwrap();
    fs::write(root.join("README.md"), "hi").unwrap();
    fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();
    fs::write(root.join("src/lib.rs"), "pub fn x() {}").unwrap();
    fs::write(root.join("node_modules/pkg.js"), "x").unwrap();
    fs::write(root.join("target/out"), "x").unwrap();
    fs::write(root.join(".git"), "gitdir: /tmp/example\n").unwrap();
    #[cfg(unix)]
    {
        let _ = std::os::unix::fs::symlink(root.join("src"), root.join("loop"));
    }
    let (entries, err) = scan_tree(root);
    assert!(err.is_empty(), "err={}", err);
    let names: Vec<_> = entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(names, vec!["src", "src/lib.rs", "src/main.rs", "README.md"]);
    let src = entries.iter().find(|e| e.path == "src").unwrap();
    assert!(src.is_dir);
    assert_eq!(src.depth, 0);
    let main = entries.iter().find(|e| e.path == "src/main.rs").unwrap();
    assert!(!main.is_dir);
    assert_eq!(main.name, "main.rs");
    assert_eq!(main.depth, 1);
    assert!(!entries.iter().any(|e| e.path.contains("node_modules")));
    assert!(!entries.iter().any(|e| e.path.contains("target")));
    assert!(!entries.iter().any(|e| e.path == "loop"));
    assert!(!entries.iter().any(|e| e.path == ".git"));
    let (_, err) = scan_tree(&root.join("missing"));
    assert!(err.contains("does not exist"), "err={}", err);
    let (_, err) = scan_tree(&root.join("README.md"));
    assert!(err.contains("not a folder"), "err={}", err);
}

#[test]
fn read_preview_handles_text_binary_truncation_and_escape() {
    let tmp = TempDir::new("preview");
    let root = tmp.path();
    fs::write(root.join("notes.txt"), "one\ntwo\nthree\n").unwrap();
    let p = read_preview(root, "notes.txt");
    assert!(p.error.is_empty(), "err={}", p.error);
    assert_eq!(p.lines, 3);
    assert_eq!(p.text, "one\ntwo\nthree\n");
    assert!(!p.truncated);
    assert!(!p.binary);

    let mut big = "a".repeat(CODE_MAX_FILE_BYTES + 50);
    big.push('Z');
    fs::write(root.join("big.txt"), &big).unwrap();
    let p = read_preview(root, "big.txt");
    assert!(p.error.is_empty(), "err={}", p.error);
    assert!(p.truncated);
    assert!(p.text.len() <= CODE_MAX_FILE_BYTES);
    assert!(!p.text.contains('Z'));

    fs::write(root.join("blob.bin"), [b'a', 0, b'b']).unwrap();
    let p = read_preview(root, "blob.bin");
    assert!(p.binary);
    assert!(p.error.contains("binary"), "err={}", p.error);

    let p = read_preview(root, "../outside.txt");
    assert!(p.error.contains("inside the project"), "err={}", p.error);
    let abs = root.join("notes.txt");
    let p = read_preview(root, &abs.to_string_lossy());
    assert!(!p.error.is_empty());
    let p = read_preview(root, "src");
    assert!(p.error.contains("directory"), "err={}", p.error);
    let p = read_preview(root, "nope.txt");
    assert!(!p.error.is_empty());
    assert_eq!(p.lines, 0);
}

#[test]
fn git_status_and_diff_cover_modified_staged_and_untracked() {
    let tmp = TempDir::new("git");
    let root = tmp.path();
    init_repo(root);
    fs::write(root.join("tracked.txt"), "line1\nline2\n").unwrap();
    fs::write(root.join("staged.txt"), "old\n").unwrap();
    commit_all(root, "init");
    let branch = git_out(root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .unwrap()
        .trim()
        .to_string();

    let clean = git_status(root);
    assert!(clean.is_git, "err={}", clean.error);
    assert_eq!(clean.branch, branch);
    assert!(clean.files.is_empty());

    fs::write(root.join("tracked.txt"), "line1\nchanged\nline3\n").unwrap();
    fs::write(root.join("staged.txt"), "new\n").unwrap();
    assert!(git(root, &["add", "staged.txt"]).status.success());
    fs::write(root.join("new.txt"), "fresh\nfile\n").unwrap();

    let st = git_status(root);
    assert!(st.is_git, "err={}", st.error);
    let codes: Vec<_> = st
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.code.as_str()))
        .collect();
    assert!(codes.contains(&("tracked.txt", " M")), "codes={:?}", codes);
    assert!(codes.contains(&("staged.txt", "M ")), "codes={:?}", codes);
    assert!(codes.contains(&("new.txt", "??")), "codes={:?}", codes);

    let diff = git_diff(root, "tracked.txt");
    assert!(diff.error.is_empty(), "err={}", diff.error);
    assert!(diff.text.contains("+changed"), "diff={}", diff.text);
    assert!(diff.text.contains("-line2"), "diff={}", diff.text);
    assert_eq!(diff.added, 2, "diff={}", diff.text);
    assert_eq!(diff.removed, 1, "diff={}", diff.text);

    let staged = git_diff(root, "staged.txt");
    assert!(staged.error.is_empty(), "err={}", staged.error);
    assert!(staged.text.contains("+new"), "diff={}", staged.text);
    assert_eq!(staged.added, 1);
    assert_eq!(staged.removed, 1);

    let untracked = git_diff(root, "new.txt");
    assert!(untracked.error.is_empty(), "err={}", untracked.error);
    assert_eq!(untracked.text, "+fresh\n+file\n");
    assert_eq!(untracked.added, 2);
    assert_eq!(untracked.removed, 0);

    let bad = git_diff(root, "../escape");
    assert!(!bad.error.is_empty());

    let plain = TempDir::new("nogit");
    let st = git_status(plain.path());
    assert!(!st.is_git);
    assert!(
        st.error.contains("not a git repository"),
        "err={}",
        st.error
    );
}

#[test]
fn git_paths_cover_spaces_non_ascii_subfolders_renames_and_untracked_dirs() {
    let tmp = TempDir::new("gitpaths");
    let root = tmp.path();
    init_repo(root);
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::write(root.join("sub/main.rs"), "fn main() {}\n").unwrap();
    fs::write(root.join("my file.txt"), "base\n").unwrap();
    fs::write(root.join("caf\u{e9}.txt"), "one\n").unwrap();
    fs::write(root.join("old.txt"), "old\n").unwrap();
    commit_all(root, "init");

    fs::write(root.join("my file.txt"), "staged line\n").unwrap();
    assert!(git(root, &["add", "my file.txt"]).status.success());
    fs::write(
        root.join("my file.txt"),
        "base\nstaged line\nunstaged line\n",
    )
    .unwrap();
    fs::write(root.join("caf\u{e9}.txt"), "two\n").unwrap();
    fs::write(root.join("sub/main.rs"), "fn main() { work(); }\n").unwrap();
    fs::create_dir_all(root.join("ud/sub")).unwrap();
    fs::write(root.join("ud/sub/a.txt"), "fresh\n").unwrap();
    assert!(
        git(root, &["mv", "old.txt", "new name.txt"])
            .status
            .success()
    );
    fs::write(root.join("new name.txt"), "old\nchanged\n").unwrap();

    let st = git_status(root);
    assert!(st.is_git, "err={}", st.error);
    let get = |p: &str| st.files.iter().find(|f| f.path == p);
    assert_eq!(get("my file.txt").map(|f| f.code.as_str()), Some("MM"));
    assert_eq!(get("caf\u{e9}.txt").map(|f| f.code.as_str()), Some(" M"));
    assert_eq!(get("sub/main.rs").map(|f| f.code.as_str()), Some(" M"));
    assert_eq!(get("ud/sub/a.txt").map(|f| f.code.as_str()), Some("??"));
    let renamed = get("new name.txt").expect("rename target in status");
    assert!(renamed.code.starts_with('R'), "code={}", renamed.code);
    assert!(!st.files.iter().any(|f| f.path == "old.txt"));
    assert!(!st.files.iter().any(|f| f.path == "ud"));

    let both = git_diff(root, "my file.txt");
    assert!(both.error.is_empty(), "err={}", both.error);
    assert!(both.text.contains("+staged line"), "diff={}", both.text);
    assert!(both.text.contains("+unstaged line"), "diff={}", both.text);
    assert_eq!(both.added, 2, "diff={}", both.text);

    let accent = git_diff(root, "caf\u{e9}.txt");
    assert!(accent.error.is_empty(), "err={}", accent.error);
    assert!(accent.text.contains("+two"), "diff={}", accent.text);
    assert!(accent.text.contains("-one"), "diff={}", accent.text);

    let untracked = git_diff(root, "ud/sub/a.txt");
    assert!(untracked.error.is_empty(), "err={}", untracked.error);
    assert_eq!(untracked.text, "+fresh\n");
    assert_eq!(untracked.added, 1);

    let sub = root.join("sub");
    let sub_status = git_status(&sub);
    assert!(sub_status.is_git, "err={}", sub_status.error);
    let names: Vec<_> = sub_status.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(names, vec!["main.rs"]);
    let sub_diff = git_diff(&sub, "main.rs");
    assert!(sub_diff.error.is_empty(), "err={}", sub_diff.error);
    assert!(
        sub_diff.text.contains("+fn main() { work(); }"),
        "diff={}",
        sub_diff.text
    );
    assert!(!sub_diff.text.contains("staged line"));
    let dir = git_diff(&sub, "..");
    assert!(!dir.error.is_empty());
    let missing = git_diff(root, "nope.txt");
    assert!(!missing.error.is_empty());
}

#[test]
fn status_parser_handles_nul_renames_and_caps_rows() {
    let ctx = GitCtx {
        top: PathBuf::from("/repo"),
        prefix: String::new(),
    };
    let mut raw = String::from("## main\0RM new name.txt\0old.txt\0?? next.txt\0");
    for i in 0..(CODE_MAX_STATUS_FILES + 5) {
        raw.push_str(&format!("?? extra-{}.txt\0", i));
    }
    let st = parse_status(&raw, &ctx);
    assert_eq!(st.branch, "main");
    assert!(st.truncated);
    assert_eq!(st.files.len(), CODE_MAX_STATUS_FILES);
    assert_eq!(st.files[0].path, "new name.txt");
    assert_eq!(st.files[0].code, "RM");
    assert_eq!(st.files[1].path, "next.txt");
    assert_eq!(st.files[1].code, "??");

    let sub = GitCtx {
        top: PathBuf::from("/repo"),
        prefix: "pkg/sub".into(),
    };
    let raw = "## main\0 M pkg/sub/a.txt\0 M pkg/other.txt\0?? pkg/sub\0";
    let st = parse_status(raw, &sub);
    let names: Vec<_> = st.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(names, vec!["a.txt"]);
}

#[cfg(unix)]
#[test]
fn run_command_reports_exit_output_timeout_and_cap() {
    let tmp = TempDir::new("cmd");
    let root = tmp.path();
    let ok = run_command(root, "echo hello", 2_000);
    assert!(ok.error.is_empty(), "err={}", ok.error);
    assert_eq!(ok.exit_code, Some(0));
    assert!(ok.output.contains("hello"), "out={}", ok.output);
    assert!(!ok.timed_out);

    let fail = run_command(root, "echo bad >&2; exit 3", 2_000);
    assert_eq!(fail.exit_code, Some(3));
    assert!(fail.output.contains("bad"), "out={}", fail.output);
    assert!(!fail.timed_out);

    let empty = run_command(root, "   ", 2_000);
    assert!(
        empty.error.contains("enter a command"),
        "err={}",
        empty.error
    );

    let slow = run_command(root, "sleep 5", 150);
    assert!(slow.timed_out, "res={:?}", slow);
    assert!(slow.exit_code.is_none());
    assert!(slow.duration_ms < 3_000, "duration={}", slow.duration_ms);

    // A background child that keeps stdout open must not hang the runner.
    let bg = run_command(root, "sleep 5 & echo bg-started", 1_500);
    assert!(!bg.timed_out, "res={:?}", bg);
    assert_eq!(bg.exit_code, Some(0));
    assert!(bg.output.contains("bg-started"), "out={}", bg.output);
    assert!(bg.duration_ms < 2_000, "duration={}", bg.duration_ms);

    let big = run_command(root, "yes x | head -n 45000", 4_000);
    assert!(big.truncated, "len={}", big.output.len());
    assert!(big.output.len() <= CODE_MAX_OUTPUT_BYTES);
}

#[test]
fn worktrees_create_list_and_remove_safely() {
    let tmp = TempDir::new("wt");
    let root = tmp.path().join("repo");
    fs::create_dir_all(&root).unwrap();
    init_repo(&root);
    fs::write(root.join("README.md"), "hello\n").unwrap();
    commit_all(&root, "init");
    let base = tmp.path().join("worktrees");

    let list = worktree_list(&root).unwrap();
    assert_eq!(list.len(), 1);
    assert!(list[0].main);
    assert!(list[0].current);
    assert!(!list[0].detached);

    let wt = worktree_create(&root, "demo", &base).unwrap();
    assert_eq!(wt.branch, "buffdeck/demo");
    assert!(!wt.main);
    assert!(!wt.current);
    assert!(Path::new(&wt.path).is_dir());
    assert!(wt.path.ends_with("repo-demo"), "path={}", wt.path);
    let list = worktree_list(&root).unwrap();
    assert_eq!(list.len(), 2);
    assert!(list.iter().any(|w| w.branch == "buffdeck/demo"));
    assert!(list[0].main, "first entry stays main");

    let dup = worktree_create(&root, "demo", &base);
    assert!(dup.is_err());
    let bad = worktree_create(&root, "Bad Name", &base);
    assert!(bad.is_err());
    assert!(worktree_remove(&root, &list[0].path).is_err());

    // A subfolder of a linked worktree is still the current worktree.
    let sub = Path::new(&wt.path).join("sub");
    fs::create_dir_all(&sub).unwrap();
    let sub_list = worktree_list(&sub).unwrap();
    let linked = sub_list
        .iter()
        .find(|w| w.branch == "buffdeck/demo")
        .expect("linked worktree in subfolder list");
    assert!(linked.current, "subfolder must mark its worktree current");
    let in_use = worktree_remove(&sub, &wt.path).unwrap_err();
    assert!(in_use.contains("in use"), "err={}", in_use);
    fs::remove_dir(&sub).unwrap();

    // Dirty linked worktrees refuse removal without --force.
    fs::write(Path::new(&wt.path).join("dirty.txt"), "wip\n").unwrap();
    let err = worktree_remove(&root, &wt.path).unwrap_err();
    assert!(!err.is_empty());
    assert!(Path::new(&wt.path).is_dir(), "dirty worktree was removed");
    fs::remove_file(Path::new(&wt.path).join("dirty.txt")).unwrap();
    worktree_remove(&root, &wt.path).unwrap();
    assert!(!Path::new(&wt.path).exists());
    let list = worktree_list(&root).unwrap();
    assert_eq!(list.len(), 1);

    // Removal keeps the branch; a clear error tells the user to pick a
    // different name, and a new name works.
    let again = worktree_create(&root, "demo", &base).unwrap_err();
    assert!(again.contains("already exists"), "err={}", again);
    assert!(
        git(
            &root,
            &["rev-parse", "--verify", "refs/heads/buffdeck/demo"]
        )
        .status
        .success()
    );
    let wt2 = worktree_create(&root, "demo2", &base).unwrap();
    worktree_remove(&root, &wt2.path).unwrap();
    assert_eq!(worktree_list(&root).unwrap().len(), 1);
}

#[test]
fn search_tree_finds_hits_skips_noise_and_orders_paths() {
    let tmp = TempDir::new("search");
    let root = tmp.path();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("real")).unwrap();
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::create_dir_all(root.join("node_modules")).unwrap();
    fs::create_dir_all(root.join("target")).unwrap();
    fs::write(
        root.join("README.md"),
        "Hello from BuffDeck\nsecond BUFFDECK line\n",
    )
    .unwrap();
    fs::write(
        root.join("src/main.rs"),
        "fn main() {\n    println!(\"hello\");\n}\n",
    )
    .unwrap();
    fs::write(root.join("src/lib.rs"), "pub fn nothing() {}\n").unwrap();
    fs::write(root.join("real/a.txt"), "buffdeck lowercase\n").unwrap();
    fs::write(root.join("sub/.git"), "BuffDeck\n").unwrap();
    fs::write(root.join("node_modules/pkg.js"), "BuffDeck\n").unwrap();
    fs::write(root.join("target/out.txt"), "BuffDeck\n").unwrap();
    fs::write(root.join("blob.bin"), [b'a', 0, b'B', b'u', b'f', b'f']).unwrap();
    fs::write(root.join("bad.txt"), [0xff, 0xfe, b'B']).unwrap();
    let mut big = vec![b'a'; CODE_MAX_SEARCH_FILE_BYTES + 10];
    big.extend_from_slice(b"BuffDeck");
    fs::write(root.join("big.txt"), &big).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("real"), root.join("loop")).unwrap();

    let res = search_tree(root, "  buffDeck ", 0, 0);
    assert!(res.error.is_empty(), "err={}", res.error);
    assert_eq!(res.query, "buffDeck");
    let paths: Vec<&str> = res.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, vec!["README.md", "real/a.txt"]);
    assert_eq!(res.total_hits, 3);
    assert_eq!(res.scanned_files, 4);
    assert!(!res.truncated);
    let readme = &res.files[0];
    assert_eq!(readme.hit_count, 2);
    assert_eq!(readme.hits.len(), 2);
    assert_eq!(readme.hits[0].line, 1);
    assert_eq!(readme.hits[0].text, "Hello from BuffDeck");
    assert_eq!(readme.hits[1].line, 2);
    assert_eq!(res.files[1].hit_count, 1);

    let hello = search_tree(root, "HELLO", 0, 0);
    let hello_paths: Vec<&str> = hello.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(hello_paths, vec!["README.md", "src/main.rs"]);
    assert_eq!(hello.total_hits, 2);
}

#[test]
fn search_tree_caps_results_per_file_and_total() {
    let tmp = TempDir::new("searchcaps");
    let root = tmp.path();
    for name in ["a.txt", "b.txt", "c.txt"] {
        fs::write(root.join(name), "match\nmatch\nmatch\n").unwrap();
    }
    let res = search_tree(root, "match", 2, 0);
    assert_eq!(res.files.len(), 2);
    assert!(res.truncated);
    assert_eq!(res.total_hits, 6);
    assert_eq!(res.files[0].path, "a.txt");

    let res = search_tree(root, "match", 0, 4);
    assert_eq!(res.total_hits, 4);
    assert!(res.truncated);
    assert_eq!(res.files.len(), 2);
    assert_eq!(res.files[1].hit_count, 1);

    let res = search_tree(root, "match", 0, 9);
    assert_eq!(res.total_hits, 9);
    assert!(!res.truncated);

    let many: String = (0..30).map(|i| format!("match line {}\n", i)).collect();
    fs::write(root.join("many.txt"), many).unwrap();
    let res = search_tree(root, "match", 10, 500);
    let f = res.files.iter().find(|f| f.path == "many.txt").unwrap();
    assert_eq!(f.hit_count, 30);
    assert_eq!(f.hits.len(), CODE_MAX_SEARCH_HITS_PER_FILE);
    assert_eq!(f.more_hits(), 10);
    assert_eq!(f.hits[19].line, 20);
}

#[test]
fn search_tree_file_cap_counts_only_matching_files() {
    let tmp = TempDir::new("searchfilecap");
    let root = tmp.path();
    fs::write(
        root.join("a.txt"),
        "needle
",
    )
    .unwrap();
    fs::write(
        root.join("b.txt"),
        "other
",
    )
    .unwrap();
    let res = search_tree(root, "needle", 1, 0);
    assert_eq!(res.files.len(), 1);
    assert_eq!(res.files[0].path, "a.txt");
    assert_eq!(res.total_hits, 1);
    assert_eq!(res.scanned_files, 2);
    assert!(!res.truncated);
}

#[test]
fn search_tree_preview_keeps_match_on_long_lines() {
    let tmp = TempDir::new("searchlong");
    let root = tmp.path();
    let line = format!("{}needle{}", "a".repeat(300), "b".repeat(300));
    fs::write(
        root.join("long.txt"),
        format!(
            "{line}
"
        ),
    )
    .unwrap();
    let res = search_tree(root, "needle", 0, 0);
    assert_eq!(res.files.len(), 1);
    let text = &res.files[0].hits[0].text;
    assert!(text.contains("needle"), "text={}", text);
    assert!(text.starts_with('…'), "text={}", text);
    assert!(text.ends_with('…'), "text={}", text);
}

#[test]
fn search_tree_handles_empty_query_no_matches_and_bad_root() {
    let tmp = TempDir::new("searchmisc");
    let root = tmp.path();
    fs::write(root.join("a.txt"), "alpha\nbeta\n").unwrap();
    let res = search_tree(root, "   ", 0, 0);
    assert!(res.error.is_empty());
    assert!(res.files.is_empty());
    assert_eq!(res.total_hits, 0);
    assert_eq!(res.scanned_files, 0);

    let res = search_tree(root, "zzz", 0, 0);
    assert!(res.error.is_empty());
    assert!(res.files.is_empty());
    assert_eq!(res.total_hits, 0);
    assert_eq!(res.scanned_files, 1);
    assert!(!res.truncated);

    let res = search_tree(&root.join("missing"), "x", 0, 0);
    assert!(res.error.contains("does not exist"), "err={}", res.error);
    let res = search_tree(&root.join("a.txt"), "x", 0, 0);
    assert!(res.error.contains("not a folder"), "err={}", res.error);

    let res = search_tree(root, "ALPHA", 0, 0);
    assert_eq!(res.total_hits, 1);
    assert_eq!(res.files[0].hits[0].line, 1);
}

#[test]
fn edit_load_save_roundtrip_refreshes_snapshot() {
    let tmp = TempDir::new("editrt");
    let root = tmp.path();
    fs::write(root.join("note.txt"), "hello\nworld\n").unwrap();
    let snap = load_edit(root, "note.txt").unwrap();
    assert_eq!(snap.path, "note.txt");
    assert_eq!(snap.text, "hello\nworld\n");
    assert_eq!(snap.bytes, b"hello\nworld\n");
    let next = save_edit(root, &snap, "hello\nchanged\n").unwrap();
    assert_eq!(next.text, "hello\nchanged\n");
    assert_eq!(
        fs::read_to_string(root.join("note.txt")).unwrap(),
        "hello\nchanged\n"
    );
    // The returned snapshot is fresh, so a second save works without reload.
    let third = save_edit(root, &next, "third\n").unwrap();
    assert_eq!(third.text, "third\n");
    assert_eq!(
        fs::read_to_string(root.join("note.txt")).unwrap(),
        "third\n"
    );
    // Loading an empty file is allowed for editing.
    fs::write(root.join("empty.txt"), "").unwrap();
    let empty = load_edit(root, "empty.txt").unwrap();
    assert_eq!(empty.text, "");
    let created = save_edit(root, &empty, "filled\n").unwrap();
    assert_eq!(created.text, "filled\n");
}

#[test]
fn save_edit_refuses_external_change_and_keeps_disk() {
    let tmp = TempDir::new("editstale");
    let root = tmp.path();
    fs::write(root.join("note.txt"), "hello\nworld\n").unwrap();
    let snap = load_edit(root, "note.txt").unwrap();
    // External rewrite with different bytes.
    fs::write(root.join("note.txt"), "someone else\n").unwrap();
    let err = save_edit(root, &snap, "mine\n").unwrap_err();
    assert_eq!(err, EDIT_CHANGED_MSG);
    assert_eq!(
        fs::read_to_string(root.join("note.txt")).unwrap(),
        "someone else\n"
    );
    // Same-length external rewrite must also be refused.
    fs::write(root.join("same.txt"), "abcd\n").unwrap();
    let snap = load_edit(root, "same.txt").unwrap();
    fs::write(root.join("same.txt"), "wxyz\n").unwrap();
    let err = save_edit(root, &snap, "mine\n").unwrap_err();
    assert_eq!(err, EDIT_CHANGED_MSG);
    assert_eq!(fs::read_to_string(root.join("same.txt")).unwrap(), "wxyz\n");
    // Removed file: refused and not recreated.
    fs::write(root.join("gone.txt"), "one\n").unwrap();
    let snap = load_edit(root, "gone.txt").unwrap();
    fs::remove_file(root.join("gone.txt")).unwrap();
    let err = save_edit(root, &snap, "two\n").unwrap_err();
    assert_eq!(err, EDIT_MISSING_MSG);
    assert!(!root.join("gone.txt").exists());
    // Oversized replacement text is refused before writing.
    fs::write(root.join("small.txt"), "one\n").unwrap();
    let snap = load_edit(root, "small.txt").unwrap();
    let err = save_edit(root, &snap, &"a".repeat(CODE_MAX_EDIT_BYTES + 1)).unwrap_err();
    assert!(err.contains("edit limit"), "err={}", err);
    assert_eq!(fs::read_to_string(root.join("small.txt")).unwrap(), "one\n");
}

#[test]
fn load_edit_rejects_bad_paths_and_unsafe_files() {
    let tmp = TempDir::new("editbad");
    let root = tmp.path();
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::create_dir_all(root.join("node_modules")).unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join(".git/config"), "x\n").unwrap();
    fs::write(root.join("node_modules/x.js"), "x\n").unwrap();
    fs::write(root.join("src/ok.txt"), "ok\n").unwrap();
    fs::write(root.join("bin.dat"), [0u8, 1, 2, 3]).unwrap();
    fs::write(root.join("latin.txt"), [0xffu8, 0xfe, 0xfd]).unwrap();
    fs::write(root.join("big.txt"), "a".repeat(CODE_MAX_EDIT_BYTES + 1)).unwrap();
    assert!(load_edit(root, "src/ok.txt").is_ok());
    assert!(load_edit(root, "").is_err());
    assert!(load_edit(root, "../outside.txt").is_err());
    assert!(load_edit(root, &root.join("src/ok.txt").to_string_lossy()).is_err());
    assert!(load_edit(root, ".git/config").is_err());
    assert!(load_edit(root, ".GIT/config").is_err());
    assert!(load_edit(root, "src/.Git/config").is_err());
    assert!(load_edit(root, "node_modules/x.js").is_err());
    assert!(load_edit(root, "Node_Modules/x.js").is_err());
    assert!(load_edit(root, "src").is_err());
    assert!(load_edit(root, "missing.txt").is_err());
    assert!(load_edit(root, "bin.dat").unwrap_err().contains("binary"));
    assert!(load_edit(root, "latin.txt").unwrap_err().contains("UTF-8"));
    assert!(
        load_edit(root, "big.txt")
            .unwrap_err()
            .contains("edit limit")
    );
    // Oversized replacement text is refused before writing.
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        fs::write(root.join("real.txt"), "real\n").unwrap();
        symlink(root.join("real.txt"), root.join("alias.txt")).unwrap();
        let err = load_edit(root, "alias.txt").unwrap_err();
        assert!(err.contains("symbolic link"), "err={}", err);
        symlink(root.join("src"), root.join("linkdir")).unwrap();
        let err = load_edit(root, "linkdir/ok.txt").unwrap_err();
        assert!(err.contains("symbolic link"), "err={}", err);
    }
}

#[test]
fn create_file_is_safe_and_refuses_existing_or_escape() {
    let tmp = TempDir::new("editnew");
    let root = tmp.path();
    fs::write(root.join("existing.txt"), "keep\n").unwrap();
    let made = create_file(root, "notes/todo.md", "first\n").unwrap();
    assert_eq!(made.path, "notes/todo.md");
    assert_eq!(made.text, "first\n");
    assert_eq!(
        fs::read_to_string(root.join("notes/todo.md")).unwrap(),
        "first\n"
    );
    // Second create refuses and does not overwrite.
    let err = create_file(root, "existing.txt", "overwrite\n").unwrap_err();
    assert!(err.contains("already exists"), "err={}", err);
    assert_eq!(
        fs::read_to_string(root.join("existing.txt")).unwrap(),
        "keep\n"
    );
    let err = create_file(root, "notes/todo.md", "again\n").unwrap_err();
    assert!(err.contains("already exists"), "err={}", err);
    // Bad paths stay inside the root.
    assert!(create_file(root, "../escape.txt", "x").is_err());
    assert!(!tmp.path().parent().unwrap().join("escape.txt").exists());
    assert!(create_file(root, &root.join("abs.txt").to_string_lossy(), "x").is_err());
    assert!(create_file(root, ".git/hooks/x", "x").is_err());
    assert!(create_file(root, ".GIT/hooks/pre-commit", "x").is_err());
    assert!(create_file(root, "node_modules/x.js", "x").is_err());
    assert!(create_file(root, "target/new/x", "x").is_err());
    assert!(create_file(root, "Target/new/x", "x").is_err());
    assert!(create_file(root, "target./new/x", "x").is_err());
    assert!(!root.join(".git").exists());
    assert!(create_file(root, "", "x").is_err());
    assert!(create_file(root, "   ", "x").is_err());
    // Text limits.
    let err = create_file(root, "big.txt", &"a".repeat(CODE_MAX_EDIT_BYTES + 1)).unwrap_err();
    assert!(err.contains("edit limit"), "err={}", err);
    assert!(!root.join("big.txt").exists());
    let err = create_file(root, "nul.txt", "a\0b").unwrap_err();
    assert!(err.contains("NUL"), "err={}", err);
    assert!(!root.join("nul.txt").exists());
    // Symlink parent escapes are refused and nothing lands outside the root.
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let outside = TempDir::new("editoutside");
        symlink(outside.path(), root.join("linkdir")).unwrap();
        let err = create_file(root, "linkdir/x.txt", "x").unwrap_err();
        assert!(err.contains("symbolic link"), "err={}", err);
        assert!(!outside.path().join("x.txt").exists());
        fs::write(root.join("file.txt"), "x\n").unwrap();
        let err = create_file(root, "file.txt/child.txt", "x").unwrap_err();
        assert!(!err.is_empty());
    }
}
