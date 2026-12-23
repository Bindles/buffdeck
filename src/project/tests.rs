use super::*;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "buffdeck-project-{tag}-{}-{}",
        std::process::id(),
        now_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn git_available() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[test]
fn root_prefers_projmap_root_env() {
    let home = Path::new("/home/tester");
    assert_eq!(
        projects_root_in(None, home),
        PathBuf::from("/home/tester/Projects")
    );
    assert_eq!(
        projects_root_in(Some("   "), home),
        PathBuf::from("/home/tester/Projects")
    );
    assert_eq!(
        projects_root_in(Some("/data/projects"), home),
        PathBuf::from("/data/projects")
    );
}

#[test]
fn validate_name_matches_projmap() {
    assert_eq!(validate_name("  ").unwrap_err(), "Type a project name.");
    assert_eq!(
        validate_name(&"a".repeat(49)).unwrap_err(),
        "Name is too long (max 48 characters)."
    );
    assert_eq!(
        validate_name(".hidden").unwrap_err(),
        "Name cannot start with a dot."
    );
    for bad in ["a/b", "a b", "a@b", "a+b", "caf\u{e9}"] {
        assert_eq!(
            validate_name(bad).unwrap_err(),
            "Use only letters, digits, '-', '_' or '.'.",
            "{bad}"
        );
    }
    assert_eq!(validate_name("  Good_name-1.2  ").unwrap(), "Good_name-1.2");
}

#[test]
fn uuid_is_v4_shaped() {
    let a = new_uuid_v4();
    let b = new_uuid_v4();
    assert_eq!(a.len(), 36);
    assert_ne!(a, b);
    let parts: Vec<&str> = a.split('-').collect();
    assert_eq!(
        parts.iter().map(|p| p.len()).collect::<Vec<_>>(),
        vec![8, 4, 4, 4, 12]
    );
    assert!(parts.iter().all(|p| {
        p.chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    }));
    assert!(a.chars().nth(14).unwrap() == '4');
    assert!(matches!(a.chars().nth(19).unwrap(), '8' | '9' | 'a' | 'b'));
}

#[test]
fn create_writes_structure_id_and_map() {
    let root = temp_root("create");
    let existing = MapFile {
        version: 1,
        root: root.to_string_lossy().to_string(),
        projects: vec![MapProject {
            name: "zeta".into(),
            path: root.join("zeta").to_string_lossy().to_string(),
            created_unix: 111,
            visits: 7,
            last_opened_unix: 222,
        }],
        archived: vec![MapProject {
            name: "old".into(),
            path: "/tmp/old".into(),
            created_unix: 5,
            visits: 1,
            last_opened_unix: 6,
        }],
    };
    fs::write(
        root.join(MAP_FILE_NAME),
        serde_json::to_string_pretty(&existing).unwrap() + "\n",
    )
    .unwrap();

    let dir = create_project(&root, "  Demo-App  ").unwrap();
    assert_eq!(dir, root.join("Demo-App"));
    assert_eq!(
        fs::read_to_string(dir.join("README.md")).unwrap(),
        "# Demo-App\n\nWhat it is:\n\nHow to run it:\n\nGitHub:\n"
    );
    assert_eq!(
        fs::read_to_string(dir.join("AGENTS.md")).unwrap(),
        AGENTS_STUB
    );
    assert_eq!(
        fs::read_to_string(dir.join("TODO.md")).unwrap(),
        "# TODO\n\n- [ ] First task\n"
    );
    assert_eq!(
        fs::read_to_string(dir.join(".freebuff").join(".gitignore")).unwrap(),
        FREEBUFF_GITIGNORE
    );
    let id = fs::read_to_string(dir.join(".freebuff").join("project-id")).unwrap();
    let id = id.trim();
    assert_eq!(id.len(), 36);
    assert_eq!(id.split('-').count(), 5);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(dir.join(".freebuff").join("project-id"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    if git_available() {
        assert!(dir.join(".git").exists());
        let count = run_git(&dir, &["rev-list", "--count", "HEAD"]).unwrap_or_default();
        if !count.trim().is_empty() {
            assert_eq!(count.trim(), "1");
        }
    }

    let map: Value =
        serde_json::from_str(&fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()).unwrap();
    assert_eq!(map["version"], 1);
    assert_eq!(map["root"], root.to_string_lossy().as_ref());
    let names: Vec<&str> = map["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["Demo-App", "zeta"]);
    let demo = &map["projects"][0];
    assert_eq!(demo["path"], dir.to_string_lossy().as_ref());
    assert_eq!(demo["visits"], 0);
    assert_eq!(demo["last_opened_unix"], 0);
    assert!(demo["created_unix"].as_u64().unwrap() > 0);
    let zeta = &map["projects"][1];
    assert_eq!(zeta["visits"], 7);
    assert_eq!(zeta["last_opened_unix"], 222);
    assert_eq!(map["archived"][0]["name"], "old");
    assert!(root.join(format!("{MAP_FILE_NAME}.bak")).is_file());
    assert_eq!(
        fs::read_to_string(root.join(format!("{MAP_FILE_NAME}.bak"))).unwrap(),
        fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()
    );

    // Second project appends, sorts, and keeps the first one.
    let second = create_project(&root, "alpha").unwrap();
    let map2: Value =
        serde_json::from_str(&fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()).unwrap();
    let names: Vec<&str> = map2["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["alpha", "Demo-App", "zeta"]);
    assert!(second.join("README.md").is_file());

    // Duplicate folder is rejected and leaves the existing project intact.
    let dup = create_project(&root, "alpha").unwrap_err();
    assert!(dup.contains("Folder already exists"), "{dup}");
    assert_eq!(
        fs::read_to_string(second.join("README.md")).unwrap(),
        "# alpha\n\nWhat it is:\n\nHow to run it:\n\nGitHub:\n"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn create_starts_fresh_map_and_recovers_bad_map() {
    let root = temp_root("fresh");
    let dir = create_project(&root, "demo").unwrap();
    let map: Value =
        serde_json::from_str(&fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()).unwrap();
    assert_eq!(map["version"], 1);
    assert_eq!(map["root"], root.to_string_lossy().as_ref());
    assert_eq!(map["projects"].as_array().unwrap().len(), 1);
    assert_eq!(map["projects"][0]["path"], dir.to_string_lossy().as_ref());
    assert_eq!(map["archived"].as_array().unwrap().len(), 0);

    // A corrupt map is replaced by a valid one with the new project.
    fs::write(root.join(MAP_FILE_NAME), "not json").unwrap();
    let dir2 = create_project(&root, "second").unwrap();
    let map2: Value =
        serde_json::from_str(&fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()).unwrap();
    let paths: Vec<&str> = map2["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["path"].as_str().unwrap())
        .collect();
    assert!(paths.contains(&dir.to_string_lossy().as_ref()));
    assert!(paths.contains(&dir2.to_string_lossy().as_ref()));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn register_merges_backup_entries() {
    let root = temp_root("merge");
    fs::create_dir_all(&root).unwrap();
    let old_path = root.join("Old");
    let backup = serde_json::json!({
        "version": 1,
        "root": root.to_string_lossy(),
        "projects": [{
            "name": "Old",
            "path": old_path.to_string_lossy(),
            "created_unix": 1,
            "visits": 0,
            "last_opened_unix": 0
        }],
        "archived": []
    });
    fs::write(
        format!("{}.bak", root.join(MAP_FILE_NAME).to_string_lossy()),
        backup.to_string(),
    )
    .unwrap();
    let main = serde_json::json!({
        "version": 1,
        "root": root.to_string_lossy(),
        "projects": [],
        "archived": []
    });
    fs::write(root.join(MAP_FILE_NAME), main.to_string()).unwrap();
    let dir = create_project(&root, "newone").unwrap();
    let map: Value =
        serde_json::from_str(&fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()).unwrap();
    let paths: Vec<&str> = map["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["path"].as_str().unwrap())
        .collect();
    assert!(paths.contains(&old_path.to_string_lossy().as_ref()));
    assert!(paths.contains(&dir.to_string_lossy().as_ref()));
    let _ = fs::remove_dir_all(&root);
}

#[cfg(unix)]
fn write_script(path: &Path, body: &str) {
    fs::write(path, body).unwrap();
    crate::platform::make_executable(path);
}

#[test]
fn simple_create_makes_only_a_folder_and_map_entry() {
    let root = temp_root("simple");
    let dir = create_project_simple(&root, " plain ").unwrap();
    assert_eq!(dir, root.join("plain"));
    assert!(dir.is_dir());
    let entries: Vec<_> = fs::read_dir(&dir).unwrap().flatten().collect();
    assert!(entries.is_empty(), "simple project folder must be empty");
    let map: Value =
        serde_json::from_str(&fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()).unwrap();
    assert_eq!(map["projects"][0]["name"], "plain");
    assert_eq!(map["projects"][0]["path"], dir.to_string_lossy().as_ref());
    let dup = create_project_simple(&root, "plain").unwrap_err();
    assert!(dup.contains("Folder already exists"), "{dup}");
    let bad = create_project_simple(&root, ".bad").unwrap_err();
    assert!(bad.contains("dot"), "{bad}");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn preflight_finds_overlapping_project_by_readme() {
    let root = temp_root("preflight");
    let old = root.join("projmap-notes");
    fs::create_dir_all(&old).unwrap();
    fs::write(
        old.join("README.md"),
        "# ProjMap Notes\n\nA note taking app for projects with markdown notes and checklists.\n",
    )
    .unwrap();
    let pf = preflight(
        &root,
        "notes-app",
        "project notes app with markdown checklists",
    );
    assert!(pf.valid, "{:?}", pf.error);
    assert_eq!(pf.similar.len(), 1, "{:?}", pf.similar);
    assert_eq!(pf.similar[0].name, "projmap-notes");
    assert!(pf.similar[0].shared.iter().any(|w| w == "notes"));
    assert!(pf.similar[0].score >= 2);

    let unrelated = preflight(
        &root,
        "tomato-planner",
        "garden watering schedule for tomatoes",
    );
    assert!(unrelated.similar.is_empty(), "{:?}", unrelated.similar);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn preflight_checks_machine_fit() {
    let root = temp_root("machine");
    let win = preflight(
        &root,
        "win-tool",
        "windows desktop app using powershell and visual studio",
    );
    assert_eq!(win.machine.fit, "windows");
    assert!(
        win.machine.label.contains("Windows PC"),
        "{}",
        win.machine.label
    );
    assert!(win.machine.tools.contains(&"powershell".to_string()));

    let linux = preflight(&root, "deck-thing", "hyprland systemd helper in bash");
    assert_eq!(linux.machine.fit, "here");
    assert!(linux.machine.label.contains("Fits this Linux PC"));

    let split = preflight(
        &root,
        "mixed",
        "powershell client with a linux systemd service",
    );
    assert_eq!(split.machine.fit, "split");
    assert!(split.machine.label.contains("Windows PC") && split.machine.label.contains("Linux PC"));

    let mac = preflight(&root, "mac-tool", "swift app for macos using xcode");
    assert_eq!(mac.machine.fit, "other");
    assert!(mac.machine.label.contains("Mac"));

    let hw = preflight(&root, "vision", "gpu inference with cuda on nvidia cards");
    assert_eq!(hw.machine.fit, "check");
    assert!(hw.machine.label.contains("hardware"));

    let plain = preflight(&root, "plain-notes", "plain text notes");
    assert_eq!(plain.machine.fit, "here");
    assert!(plain.machine.fit == "here");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn preflight_flags_invalid_name_and_existing_folder() {
    let root = temp_root("flags");
    fs::create_dir_all(root.join("taken")).unwrap();
    let bad = preflight(&root, ".hidden", "anything");
    assert!(!bad.valid);
    assert!(bad.error.unwrap_or_default().contains("dot"));
    let exists = preflight(&root, "taken", "anything");
    assert!(exists.valid);
    assert!(exists.folder_exists);
    assert!(exists.notes.iter().any(|n| n.contains("already exists")));
    let v = preflight_json(&root, "fresh", "notes");
    assert_eq!(v["ok"], true);
    assert_eq!(v["valid"], true);
    assert!(v["machine"]["label"].is_string());
    let _ = fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn projmap_bin_and_running_helpers() {
    let root = temp_root("projmap");
    let home = root.join("home");
    let rel = home.join("Projects/projmap/target/release/projmap");
    fs::create_dir_all(rel.parent().unwrap()).unwrap();
    write_script(&rel, "#!/bin/sh\nexit 0\n");
    assert_eq!(projmap_bin_in(None, &home, None), Some(rel.clone()));
    let env_bin = root.join("custom-projmap");
    write_script(&env_bin, "#!/bin/sh\nexit 0\n");
    assert_eq!(
        projmap_bin_in(Some(env_bin.to_string_lossy().as_ref()), &home, None),
        Some(env_bin.clone())
    );
    let empty = root.join("nohome");
    fs::create_dir_all(&empty).unwrap();
    assert_eq!(projmap_bin_in(None, &empty, None), None);

    // Fake /proc: one projmap process, one other process, plus our own pid.
    let proc_root = root.join("proc");
    let pd = proc_root.join("4242");
    fs::create_dir_all(&pd).unwrap();
    fs::write(pd.join("comm"), "projmap\n").unwrap();
    let other = proc_root.join("4243");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("comm"), "bash\n").unwrap();
    let own = proc_root.join("77");
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join("comm"), "projmap\n").unwrap();
    let cmd = proc_root.join("500");
    fs::create_dir_all(&cmd).unwrap();
    fs::write(cmd.join("comm"), "sh\n").unwrap();
    fs::write(cmd.join("cmdline"), b"/opt/bin/projmap\0--flag\0").unwrap();
    assert_eq!(projmap_running_pids_in(&proc_root, 77), vec![500, 4242]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn parse_tasklist_csv_reads_pids() {
    let sample = "\"projmap.exe\",\"4242\",\"Console\",\"1\",\"12,345 K\"\r\n\"projmap.exe\",\"500\",\"Console\",\"1\",\"1,024 K\"\r\nINFO: No tasks are running which match the specified criteria.\r\n";
    assert_eq!(parse_tasklist_csv(sample), vec![4242, 500]);
    assert!(parse_tasklist_csv("").is_empty());
    assert!(
        parse_tasklist_csv("INFO: No tasks are running which match the specified criteria.")
            .is_empty()
    );
    // A localized header without a numeric PID column is ignored.
    assert!(parse_tasklist_csv("\"Image Name\",\"PID\"").is_empty());
}

#[test]
fn parse_tasklist_csv_skips_malformed_lines() {
    let sample = "\"projmap.exe\",\"abc\",\"Console\"\n\"projmap.exe\"\n\nnot,a,pid\n\"projmap.exe\",\"77\",\"Console\"";
    assert_eq!(parse_tasklist_csv(sample), vec![77]);
}

#[test]
fn projmap_window_rank_skips_consoles_and_prefers_exact_title() {
    assert_eq!(projmap_window_rank("ProjMap", "GPUI"), Some(0));
    assert_eq!(projmap_window_rank("projmap", "GPUI"), Some(0));
    assert_eq!(projmap_window_rank("ProjMap - 3 projects", "GPUI"), Some(1));
    assert_eq!(projmap_window_rank("Notes", "GPUI"), Some(2));
    assert_eq!(projmap_window_rank("   ", "GPUI"), None);
    // A console window that carries projmap.exe in its title must not win.
    assert_eq!(
        projmap_window_rank("C:\\dev\\projmap.exe", "ConsoleWindowClass"),
        None
    );
    assert_eq!(projmap_window_rank("ProjMap", "PseudoConsoleWindow"), None);
}

#[test]
fn ps_focus_script_activates_by_pid() {
    let script = ps_focus_script(4242);
    assert!(script.contains("AppActivate(4242)"), "{script}");
    assert!(!script.contains("'ProjMap'"), "{script}");
    assert!(
        script.contains("exit 0") && script.contains("exit 1"),
        "{script}"
    );
}

#[test]
fn projmap_env_override_prefers_primary_then_secondary() {
    assert_eq!(
        projmap_env_override(Some(r"C:\a\projmap.exe"), Some(r"C:\b\projmap.exe")),
        Some(r"C:\a\projmap.exe")
    );
    assert_eq!(
        projmap_env_override(Some("   "), Some(r"C:\b\projmap.exe")),
        Some(r"C:\b\projmap.exe")
    );
    assert_eq!(
        projmap_env_override(None, Some(r"C:\b\projmap.exe")),
        Some(r"C:\b\projmap.exe")
    );
    assert_eq!(projmap_env_override(Some(""), None), None);
    assert_eq!(projmap_env_override(None, None), None);
}

#[cfg(windows)]
#[test]
fn projmap_bin_missing_env_file_falls_through_to_next_candidate() {
    let root = temp_root("projmap-env-fall");
    let home = root.join("home");
    let path_dir = root.join("onpath");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&path_dir).unwrap();
    let missing = root.join("missing").join("projmap.exe");
    let on_path = path_dir.join("projmap.exe");
    fs::write(&on_path, b"MZ").unwrap();
    let path_var = path_dir.to_string_lossy().to_string();
    assert_eq!(
        projmap_bin_in_dirs(
            Some(missing.to_string_lossy().as_ref()),
            &home,
            Some(&path_var),
            None
        ),
        Some(on_path.clone())
    );
    // A missing env file with no PATH match falls through to the last fallback,
    // and returns None when no candidate exists there either.
    assert_eq!(
        projmap_bin_in_dirs(Some(missing.to_string_lossy().as_ref()), &home, None, None),
        None
    );
    let home_bin = home
        .join("Projects")
        .join("projmap")
        .join("target")
        .join("release")
        .join("projmap.exe");
    fs::create_dir_all(home_bin.parent().unwrap()).unwrap();
    fs::write(&home_bin, b"MZ").unwrap();
    assert_eq!(
        projmap_bin_in_dirs(Some(missing.to_string_lossy().as_ref()), &home, None, None),
        Some(home_bin)
    );
    let _ = fs::remove_dir_all(&root);
}

#[cfg(windows)]
#[test]
fn projmap_bin_finds_windows_candidates() {
    let root = temp_root("projmap-win");
    let exe_dir = root.join("bin");
    let empty_home = root.join("nohome");
    fs::create_dir_all(&exe_dir).unwrap();
    fs::create_dir_all(&empty_home).unwrap();
    assert_eq!(
        projmap_bin_in_dirs(None, &empty_home, None, Some(&exe_dir)),
        None
    );
    // 1. Next to buffdeck.exe wins.
    let beside = exe_dir.join("projmap.exe");
    fs::write(&beside, b"MZ").unwrap();
    assert_eq!(
        projmap_bin_in_dirs(None, &empty_home, None, Some(&exe_dir)),
        Some(beside.clone())
    );
    // 2. Dev layout: buffdeck.exe in <repo>/target/debug finds
    //    <repo>/projmap-win/target/debug/projmap.exe by walking up folders.
    fs::remove_file(&beside).unwrap();
    let dev_exe_dir = root.join("target/debug");
    fs::create_dir_all(&dev_exe_dir).unwrap();
    fs::write(dev_exe_dir.join("buffdeck.exe"), b"MZ").unwrap();
    let repo_bin = root.join("projmap-win/target/debug/projmap.exe");
    fs::create_dir_all(repo_bin.parent().unwrap()).unwrap();
    fs::write(&repo_bin, b"MZ").unwrap();
    assert_eq!(
        projmap_bin_in_dirs(None, &empty_home, None, Some(&dev_exe_dir)),
        Some(repo_bin.clone())
    );
    // 3. Profile checkout: <home>/Projects/projmap-win/target/release/projmap.exe
    fs::remove_file(&repo_bin).unwrap();
    let home = root.join("home");
    let home_bin = home.join("Projects/projmap-win/target/release/projmap.exe");
    fs::create_dir_all(home_bin.parent().unwrap()).unwrap();
    fs::write(&home_bin, b"MZ").unwrap();
    let other = root.join("other");
    assert_eq!(
        projmap_bin_in_dirs(None, &home, None, Some(&other)),
        Some(home_bin.clone())
    );
    // 4. PATH lookup: projmap.exe
    let path_dir = root.join("onpath");
    fs::create_dir_all(&path_dir).unwrap();
    let on_path = path_dir.join("projmap.exe");
    fs::write(&on_path, b"MZ").unwrap();
    let path_var = path_dir.to_string_lossy().to_string();
    assert_eq!(
        projmap_bin_in_dirs(None, &home, Some(&path_var), Some(&other)),
        Some(on_path.clone())
    );
    // 5. Env override (BUFFDECK_PROJMAP_BIN / PROJMAP_BIN) comes first.
    assert_eq!(
        projmap_bin_in_dirs(
            Some(home_bin.to_string_lossy().as_ref()),
            &home,
            Some(&path_var),
            None
        ),
        Some(home_bin)
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn uri_list_encodes_spaces_and_unicode() {
    let root = temp_root("uri");
    let file = root.join("my app 100% caf\u{e9}.txt");
    fs::write(&file, "hi").unwrap();
    let uri = uri_list_for(&file).unwrap();
    assert!(uri.starts_with("file:///"), "{uri}");
    assert!(uri.ends_with('\n'), "{uri}");
    assert!(uri.contains("my%20app%20100%25%20caf%C3%A9.txt"), "{uri}");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn lan_status_parser_covers_connected_and_off_states() {
    let ok = r#"{"schema":1,"transfer":{"enabled":true,"clipboard":true,"files":true},"peer":{"name":"ASUS-TUF-Z790","ip":"10.0.0.184","connected":true}}"#;
    let peer = parse_lan_status(ok).unwrap();
    assert_eq!(peer.name, "ASUS-TUF-Z790");
    assert_eq!(peer.ip, "10.0.0.184");

    let off = r#"{"transfer":{"enabled":true,"clipboard":true,"files":false},"peer":{"name":"PC","ip":"10.0.0.2","connected":true}}"#;
    assert!(
        parse_lan_status(off)
            .unwrap_err()
            .contains("file sharing is off")
    );

    let no_peer = r#"{"transfer":{"enabled":true,"clipboard":true,"files":true},"peer":{"name":"PC","ip":"10.0.0.2","connected":false}}"#;
    assert!(
        parse_lan_status(no_peer)
            .unwrap_err()
            .contains("No connected Lan Mouse peer")
    );
    assert!(parse_lan_status("not json").is_err());
}

#[cfg(unix)]
#[test]
fn send_to_pc_puts_uri_list_on_shared_clipboard() {
    let root = temp_root("send");
    let file = root.join("my app.txt");
    fs::write(&file, "hello").unwrap();
    let args_capture = root.join("args.txt");
    let stdin_capture = root.join("stdin.txt");
    let lan = root.join("fake-lan-mouse");
    write_script(
        &lan,
        "#!/bin/sh\ncat <<'JSON'\n{\"transfer\":{\"enabled\":true,\"clipboard\":true,\"files\":true},\"peer\":{\"name\":\"TEST-PC\",\"ip\":\"10.0.0.9\",\"connected\":true}}\nJSON\n",
    );
    let wl = root.join("fake-wl-copy");
    write_script(
        &wl,
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\ncat > '{}'\n",
            args_capture.display(),
            stdin_capture.display()
        ),
    );
    let msg = send_to_pc_with(&file, &lan, &wl).unwrap();
    assert!(msg.contains("TEST-PC"), "{msg}");
    let args = fs::read_to_string(&args_capture).unwrap();
    assert!(
        args.contains("--type") && args.contains("text/uri-list"),
        "{args}"
    );
    let stdin = fs::read_to_string(&stdin_capture).unwrap();
    assert!(stdin.starts_with("file:///"), "{stdin}");
    assert!(stdin.contains("my%20app.txt"), "{stdin}");

    let missing = send_to_pc_with(&root.join("nope"), &lan, &wl).unwrap_err();
    assert!(missing.contains("Path not found"), "{missing}");

    // A disconnected peer is refused before wl-copy runs.
    let off = root.join("fake-lan-off");
    write_script(
        &off,
        "#!/bin/sh\necho '{\"transfer\":{\"enabled\":true,\"clipboard\":true,\"files\":true},\"peer\":{\"name\":\"PC\",\"connected\":false}}'\n",
    );
    let err = send_to_pc_with(&file, &off, &wl).unwrap_err();
    assert!(err.contains("No connected Lan Mouse peer"), "{err}");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn goal_project_validates_creates_and_rolls_back() {
    let base = temp_root("goal");
    let root = base.join("projects");
    fs::create_dir_all(&root).unwrap();

    let made = prepare_goal_project(&root, " goal-demo ", "  Build   a small notes app  ")
        .expect("valid goal project");
    assert_eq!(made.name, "goal-demo");
    assert_eq!(made.goal, "Build a small notes app");
    assert_eq!(made.path, root.join("goal-demo"));
    assert!(made.path.is_dir());
    assert!(fs::read_dir(&made.path).unwrap().next().is_none());
    let map: Value =
        serde_json::from_str(&fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()).unwrap();
    assert_eq!(map["projects"][0]["name"], "goal-demo");
    assert_eq!(
        map["projects"][0]["path"],
        made.path.to_string_lossy().as_ref()
    );

    // Existing folder, bad names, traversal, empty/oversized goals: all
    // refused before any new folder is made.
    let dup = prepare_goal_project(&root, "goal-demo", "another goal").unwrap_err();
    assert!(dup.contains("already exists"), "{dup}");
    for bad in [".hidden", "../escape", "a/b", "", "bad name"] {
        let err = prepare_goal_project(&root, bad, "a goal").unwrap_err();
        assert!(!err.is_empty(), "{bad}");
    }
    assert!(prepare_goal_project(&root, "fresh", "   ").is_err());
    let long = "x".repeat(GOAL_MAX_CHARS + 1);
    let err = prepare_goal_project(&root, "fresh", &long).unwrap_err();
    assert!(err.contains("too long"), "{err}");
    assert!(!root.join("fresh").exists());
    assert!(!base.join("escape").exists());

    // A missing projects root whose parent exists is created; a root with
    // a missing parent is refused and nothing above the root is made.
    let fresh_root = base.join("fresh-root");
    let made2 = prepare_goal_project(&fresh_root, "inside", "a short goal")
        .expect("root with an existing parent");
    assert!(made2.path.is_dir());
    assert!(fresh_root.is_dir());
    let deep_root = base.join("no-parent").join("projects");
    let err = prepare_goal_project(&deep_root, "escape-root", "a goal").unwrap_err();
    assert!(err.contains("parent"), "{err}");
    assert!(!base.join("no-parent").exists());

    // Rollback removes the folder and its map entry (build failure path).
    rollback_created_project(&root, &made.path);
    assert!(!made.path.exists());
    let map: Value =
        serde_json::from_str(&fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()).unwrap();
    assert!(
        map["projects"]
            .as_array()
            .is_some_and(|a| a.iter().all(|p| p["name"] != "goal-demo")),
        "{map}"
    );
    let _ = fs::remove_dir_all(&base);
}
