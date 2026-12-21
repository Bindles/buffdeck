use super::capture::capture_in_limits;
use super::finalize::finalize_in;
use super::limits::Limits;
use super::store::{list_manifests, load_manifest, save_manifest};
use super::undo::undo_in;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::*;
use std::collections::BTreeMap;

struct TempDir(PathBuf);
impl TempDir {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!(
            "bd_snap_{}_{}_{}",
            tag,
            std::process::id(),
            crate::util::now_ms()
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git_repo(tag: &str) -> TempDir {
    let t = TempDir::new(tag);
    let st = Command::new("git")
        .args(["init", "-q"])
        .arg(t.path())
        .status()
        .expect("git init");
    assert!(st.success());
    t
}

fn small_limits(max_files: usize, max_file_bytes: u64, max_total: u64, max_snaps: usize) -> Limits {
    Limits {
        max_files,
        max_file_bytes,
        max_total_bytes: max_total,
        max_snapshots: max_snaps,
    }
}

#[test]
fn capture_respects_caps_skip_rules_and_binary() {
    let repo = git_repo("caps");
    let store = TempDir::new("caps_store");
    let root = repo.path();
    fs::write(root.join("a.txt"), "alpha\n").unwrap();
    fs::write(root.join("b.txt"), "beta\n").unwrap();
    fs::write(root.join("c.txt"), "gamma\n").unwrap();
    fs::write(root.join("big.txt"), "0123456789\n").unwrap();
    fs::write(root.join("bin.dat"), [0u8, 1, 2, 3]).unwrap();
    fs::create_dir_all(root.join("target")).unwrap();
    fs::write(root.join("target/out.txt"), "build output\n").unwrap();
    let lim = small_limits(1, 8, 1024, 5);
    let rep = capture_in_limits(root, store.path(), lim).unwrap().unwrap();
    assert_eq!(
        rep.baseline_count, 1,
        "a.txt fits; the rest hit the file count cap"
    );
    let paths: Vec<&str> = rep.skipped.iter().map(|s| s.path.as_str()).collect();
    assert!(
        paths.contains(&"target/out.txt"),
        "skipped folder recorded: {:?}",
        paths
    );
    assert!(paths.contains(&"bin.dat"));
    assert!(paths.contains(&"big.txt"));
    assert!(paths.contains(&"b.txt"));
    assert!(paths.contains(&"c.txt"));
    let m = load_manifest(store.path(), &rep.id).unwrap();
    assert_eq!(m.baseline.len(), 1);
    assert_eq!(m.baseline[0].path, "a.txt");
}

#[test]
fn non_git_folder_returns_none_and_symlink_skipped() {
    let plain = TempDir::new("plain");
    let store = TempDir::new("plain_store");
    assert!(
        capture_in_limits(plain.path(), store.path(), Limits::default())
            .unwrap()
            .is_none()
    );

    let repo = git_repo("sym");
    let root = repo.path();
    fs::write(root.join("real.txt"), "real\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(root.join("real.txt"), root.join("link.txt")).unwrap();
    }
    let rep = capture_in_limits(root, store.path(), Limits::default())
        .unwrap()
        .unwrap();
    #[cfg(unix)]
    {
        assert_eq!(rep.baseline_count, 1);
        assert!(rep.skipped.iter().any(|s| s.path == "link.txt"));
    }
    #[cfg(not(unix))]
    let _ = rep;
}

#[test]
fn finalize_lists_changes_and_undo_restores_original_files() {
    let repo = git_repo("undo");
    let store = TempDir::new("undo_store");
    let root = repo.path();
    fs::write(root.join("note.txt"), "hello\n").unwrap();
    fs::write(root.join("gone.txt"), "remove me\n").unwrap();
    let cap = capture_in_limits(root, store.path(), Limits::default())
        .unwrap()
        .unwrap();
    fs::write(root.join("note.txt"), "changed\n").unwrap();
    fs::write(root.join("new.txt"), "new file\n").unwrap();
    fs::remove_file(root.join("gone.txt")).unwrap();
    let fin = finalize_in(store.path(), &cap.id).unwrap();
    assert_eq!(fin.state, SnapshotState::Completed);
    let kinds: BTreeMap<String, String> = fin
        .changed
        .iter()
        .map(|c| (c.path.clone(), c.kind.clone()))
        .collect();
    assert_eq!(kinds.get("note.txt").map(String::as_str), Some("modified"));
    assert_eq!(kinds.get("new.txt").map(String::as_str), Some("created"));
    assert_eq!(kinds.get("gone.txt").map(String::as_str), Some("deleted"));
    assert_eq!(kinds.len(), 3);

    let undo = undo_in(store.path(), &cap.id).unwrap();
    assert_eq!(undo.failed.len(), 0, "failed: {:?}", undo.failed);
    assert_eq!(undo.skipped.len(), 0, "skipped: {:?}", undo.skipped);
    assert_eq!(undo.restored.len(), 3);
    assert_eq!(
        fs::read_to_string(root.join("note.txt")).unwrap(),
        "hello\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("gone.txt")).unwrap(),
        "remove me\n"
    );
    assert!(!root.join("new.txt").exists());
    assert_eq!(undo.report.state, SnapshotState::Undone);
    assert!(!root.join(".git/index.lock").exists());
    // A second undo is refused, not forced.
    assert!(undo_in(store.path(), &cap.id).is_err());
}

#[test]
fn undo_skips_manually_changed_files_and_reports_them() {
    let repo = git_repo("manual");
    let store = TempDir::new("manual_store");
    let root = repo.path();
    fs::write(root.join("a.txt"), "a-before\n").unwrap();
    fs::write(root.join("b.txt"), "b-before\n").unwrap();
    let cap = capture_in_limits(root, store.path(), Limits::default())
        .unwrap()
        .unwrap();
    fs::write(root.join("a.txt"), "a-after\n").unwrap();
    fs::write(root.join("b.txt"), "b-after\n").unwrap();
    let fin = finalize_in(store.path(), &cap.id).unwrap();
    assert_eq!(fin.changed.len(), 2);
    // The user edits b.txt by hand after the turn.
    fs::write(root.join("b.txt"), "b-manual\n").unwrap();
    let undo = undo_in(store.path(), &cap.id).unwrap();
    assert_eq!(undo.restored, vec!["a.txt".to_string()]);
    assert_eq!(undo.skipped.len(), 1);
    assert_eq!(undo.skipped[0].path, "b.txt");
    assert_eq!(undo.skipped[0].reason, "changed since the turn");
    assert_eq!(
        fs::read_to_string(root.join("a.txt")).unwrap(),
        "a-before\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("b.txt")).unwrap(),
        "b-manual\n"
    );
    assert_eq!(undo.report.state, SnapshotState::Undone);
    assert_eq!(undo.report.undo_skipped.len(), 1);
}

#[test]
fn no_change_turn_has_empty_list_and_corrupt_inputs_are_tolerated() {
    let repo = git_repo("nochange");
    let store = TempDir::new("nochange_store");
    let root = repo.path();
    fs::write(root.join("same.txt"), "same\n").unwrap();
    let cap = capture_in_limits(root, store.path(), Limits::default())
        .unwrap()
        .unwrap();
    let fin = finalize_in(store.path(), &cap.id).unwrap();
    assert!(fin.changed.is_empty());
    assert_eq!(fin.state, SnapshotState::Completed);

    // Corrupt manifest and unknown ids return errors, never panic.
    let bad_dir = store.path().join("turn-bad");
    fs::create_dir_all(&bad_dir).unwrap();
    fs::write(bad_dir.join("manifest.json"), "{not json").unwrap();
    assert!(load_manifest(store.path(), "turn-bad").is_err());
    assert!(finalize_in(store.path(), "turn-missing").is_err());
    assert!(undo_in(store.path(), "turn-missing").is_err());
    assert!(capture_in_limits(root, store.path(), Limits::default()).is_ok());
}

#[test]
fn snapshots_prune_old_entries_and_keep_newest() {
    let repo = git_repo("prune");
    let store = TempDir::new("prune_store");
    let root = repo.path();
    fs::write(root.join("f.txt"), "one\n").unwrap();
    let lim = small_limits(10, 1024, 4096, 2);
    let mut ids = Vec::new();
    for i in 0..3 {
        let rep = capture_in_limits(root, store.path(), lim).unwrap().unwrap();
        ids.push(rep.id);
        // Make created_ms distinct even on a fast clock.
        std::thread::sleep(std::time::Duration::from_millis(2));
        fs::write(root.join("f.txt"), format!("v{}\n", i)).unwrap();
    }
    assert_eq!(list_manifests(store.path()).len(), 2);
    assert!(
        !store.path().join(&ids[0]).exists(),
        "oldest snapshot pruned"
    );
    assert!(store.path().join(&ids[1]).exists());
    assert!(store.path().join(&ids[2]).exists());
}

#[test]
fn undo_refuses_traversal_and_bad_manifest_paths() {
    let repo = git_repo("trav");
    let store = TempDir::new("trav_store");
    let root = repo.path();
    fs::write(root.join("ok.txt"), "ok\n").unwrap();
    let cap = capture_in_limits(root, store.path(), Limits::default())
        .unwrap()
        .unwrap();
    // Tamper with the manifest to add an escaping changed path.
    let mut m = load_manifest(store.path(), &cap.id).unwrap();
    m.state = SnapshotState::Completed;
    m.changed.push(ChangedFile {
        path: "../escape.txt".into(),
        kind: "created".into(),
        baseline_blob: None,
        baseline_hash: None,
        baseline_size: 0,
        result_blob: None,
        result_hash: None,
        result_size: 0,
    });
    save_manifest(store.path(), &m).unwrap();
    let out = root.parent().unwrap().join("escape.txt");
    let _ = fs::remove_file(&out);
    let undo = undo_in(store.path(), &cap.id).unwrap();
    assert!(!out.exists());
    assert!(undo.skipped.iter().any(|s| s.path == "../escape.txt"));
    assert!(undo.failed.is_empty());
}

#[test]
fn skipped_baseline_files_are_not_reported_as_created_or_removed() {
    let repo = git_repo("skipped_base");
    let store = TempDir::new("skipped_base_store");
    let root = repo.path();
    fs::write(root.join("a.txt"), "alpha\n").unwrap();
    fs::write(root.join("big.txt"), "0123456789\n").unwrap();
    fs::write(root.join("bin.dat"), [0u8, 1, 2, 3]).unwrap();
    let lim = small_limits(10, 8, 1024, 5);
    let cap = capture_in_limits(root, store.path(), lim).unwrap().unwrap();
    assert_eq!(cap.baseline_count, 1);
    let m = load_manifest(store.path(), &cap.id).unwrap();
    assert!(m.baseline_paths.contains(&"big.txt".to_string()));
    assert!(m.baseline_paths.contains(&"bin.dat".to_string()));

    // The turn changes skipped baseline files into small text files.
    fs::write(root.join("big.txt"), "small\n").unwrap();
    fs::write(root.join("bin.dat"), "text\n").unwrap();
    fs::write(root.join("new.txt"), "new\n").unwrap();
    let fin = finalize_in(store.path(), &cap.id).unwrap();
    let kinds: BTreeMap<String, String> = fin
        .changed
        .iter()
        .map(|c| (c.path.clone(), c.kind.clone()))
        .collect();
    assert_eq!(kinds.len(), 1, "{kinds:?}");
    assert_eq!(kinds.get("new.txt").map(String::as_str), Some("created"));

    let undo = undo_in(store.path(), &cap.id).unwrap();
    assert_eq!(undo.restored, vec!["new.txt".to_string()]);
    assert!(!root.join("new.txt").exists());
    assert_eq!(fs::read_to_string(root.join("big.txt")).unwrap(), "small\n");
    assert_eq!(fs::read_to_string(root.join("bin.dat")).unwrap(), "text\n");
}

#[test]
fn finalize_enforces_changed_total_caps_and_bounds_undo_reads() {
    let repo = git_repo("result_caps");
    let store = TempDir::new("result_caps_store");
    let root = repo.path();
    fs::write(root.join("a.txt"), "a\n").unwrap();

    // baseline 2 bytes + result budget 100: a.txt (60) fits, n1.txt (30)
    // fits (92), n2.txt (30) would exceed 100 and is skipped.
    let lim = small_limits(10, 100, 100, 5);
    let cap = capture_in_limits(root, store.path(), lim).unwrap().unwrap();
    fs::write(root.join("a.txt"), "a".repeat(60)).unwrap();
    fs::write(root.join("n1.txt"), "b".repeat(30)).unwrap();
    fs::write(root.join("n2.txt"), "c".repeat(30)).unwrap();
    let fin = finalize_in(store.path(), &cap.id).unwrap();
    let kinds: BTreeMap<String, String> = fin
        .changed
        .iter()
        .map(|c| (c.path.clone(), c.kind.clone()))
        .collect();
    assert_eq!(kinds.get("a.txt").map(String::as_str), Some("modified"));
    assert_eq!(kinds.get("n1.txt").map(String::as_str), Some("created"));
    assert!(!kinds.contains_key("n2.txt"), "{kinds:?}");
    assert!(
        fin.skipped
            .iter()
            .any(|s| s.path == "n2.txt" && s.reason == "total size cap"),
        "skipped: {:?}",
        fin.skipped
    );
    let undo = undo_in(store.path(), &cap.id).unwrap();
    assert_eq!(undo.failed.len(), 0, "failed: {:?}", undo.failed);
    assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "a\n");
    assert!(!root.join("n1.txt").exists());
    assert_eq!(
        fs::read_to_string(root.join("n2.txt")).unwrap(),
        "c".repeat(30)
    );

    // Changed-file count cap: only max_files entries are kept.
    let lim2 = small_limits(2, 100, 1000, 5);
    let cap2 = capture_in_limits(root, store.path(), lim2)
        .unwrap()
        .unwrap();
    fs::write(root.join("c1.txt"), "one\n").unwrap();
    fs::write(root.join("c2.txt"), "two\n").unwrap();
    fs::write(root.join("c3.txt"), "three\n").unwrap();
    let fin2 = finalize_in(store.path(), &cap2.id).unwrap();
    let created: Vec<&str> = fin2
        .changed
        .iter()
        .filter(|c| c.kind == "created")
        .map(|c| c.path.as_str())
        .collect();
    assert_eq!(created, vec!["c1.txt", "c2.txt"]);
    assert!(
        fin2.skipped
            .iter()
            .any(|s| s.path == "c3.txt" && s.reason == "changed file cap"),
        "skipped: {:?}",
        fin2.skipped
    );

    // A manually replaced much larger file is skipped without reading it
    // as a changed result (size check comes before the read).
    let repo2 = git_repo("big_manual");
    let store2 = TempDir::new("big_manual_store");
    fs::write(repo2.path().join("m.txt"), "before\n").unwrap();
    let lim3 = small_limits(10, 8, 1024, 5);
    let cap3 = capture_in_limits(repo2.path(), store2.path(), lim3)
        .unwrap()
        .unwrap();
    fs::write(repo2.path().join("m.txt"), "after\n").unwrap();
    finalize_in(store2.path(), &cap3.id).unwrap();
    fs::write(repo2.path().join("m.txt"), "z".repeat(1024 * 1024)).unwrap();
    let undo3 = undo_in(store2.path(), &cap3.id).unwrap();
    assert!(undo3.restored.is_empty());
    assert!(
        undo3
            .skipped
            .iter()
            .any(|s| s.path == "m.txt" && s.reason == "changed since the turn"),
        "skipped: {:?}",
        undo3.skipped
    );
    assert_eq!(
        fs::metadata(repo2.path().join("m.txt")).unwrap().len(),
        1024 * 1024
    );
}

#[test]
fn send_while_working_keeps_the_active_baseline() {
    assert_eq!(
        send_snapshot_action(false, false),
        SendSnapshotAction::Capture
    );
    assert_eq!(
        send_snapshot_action(false, true),
        SendSnapshotAction::Capture
    );
    assert_eq!(
        send_snapshot_action(true, true),
        SendSnapshotAction::KeepActive
    );
    assert_eq!(
        send_snapshot_action(true, false),
        SendSnapshotAction::FinalizeThenCapture
    );
}
