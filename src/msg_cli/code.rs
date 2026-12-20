//! `buffdeck-msg code|worktree ...`: local CODE workspace and git worktree helpers
//! that work with BuffDeck closed.

use std::path::PathBuf;

/// Resolve the project folder for a local code/worktree command.
fn local_code_root(folder: Option<&String>, usage: &str) -> Result<PathBuf, String> {
    match folder {
        Some(f) => {
            let t = f.trim();
            if t.is_empty() {
                return Err(format!("usage: {}", usage));
            }
            Ok(PathBuf::from(t))
        }
        None => std::env::current_dir().map_err(|e| format!("cannot read current folder: {}", e)),
    }
}

fn code_files_text(entries: &[crate::code::TreeEntry]) -> String {
    if entries.is_empty() {
        return "(empty)".into();
    }
    entries
        .iter()
        .map(|e| {
            format!(
                "{}{}",
                e.path.trim_end_matches('/'),
                if e.is_dir { "/" } else { "" }
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn code_status_text(st: &crate::code::GitStatus) -> Result<String, String> {
    if !st.is_git {
        return Err(if st.error.trim().is_empty() {
            "not a git repository".into()
        } else {
            st.error.trim().to_string()
        });
    }
    let mut lines = vec![format!(
        "branch: {}",
        if st.branch.trim().is_empty() {
            "(detached)"
        } else {
            st.branch.trim()
        }
    )];
    if st.files.is_empty() {
        lines.push("working tree clean".into());
    } else {
        for f in &st.files {
            lines.push(format!("{} {}", f.code, f.path));
        }
        if st.truncated {
            lines.push(format!("(showing first {} changes)", st.files.len()));
        }
    }
    Ok(lines.join("\n"))
}

fn worktree_text(list: &[crate::code::Worktree]) -> String {
    if list.is_empty() {
        return "(none)".into();
    }
    list.iter()
        .map(|w| {
            let mut line = format!("{}  {}", w.path, w.branch);
            if w.main {
                line.push_str("  [main]");
            }
            if w.current {
                line.push_str("  [current]");
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Build the output for `buffdeck-msg code status|files|diff`. Local only.
fn code_command(args: &[String]) -> Result<String, String> {
    let sub = args
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "status".into());
    let rest = if args.is_empty() { &[][..] } else { &args[1..] };
    match sub.as_str() {
        "status" | "show" => {
            if rest.len() > 1 {
                return Err("usage: buffdeck-msg code status [folder]".into());
            }
            let root = local_code_root(rest.first(), "buffdeck-msg code status [folder]")?;
            code_status_text(&crate::code::git_status(&root))
        }
        "files" | "ls" => {
            if rest.len() > 1 {
                return Err("usage: buffdeck-msg code files [folder]".into());
            }
            let root = local_code_root(rest.first(), "buffdeck-msg code files [folder]")?;
            let (entries, err) = crate::code::scan_tree(&root);
            if !err.trim().is_empty() {
                return Err(err.trim().to_string());
            }
            Ok(code_files_text(&entries))
        }
        "diff" => {
            if rest.is_empty() || rest.len() > 2 {
                return Err("usage: buffdeck-msg code diff <file> [folder]".into());
            }
            let file = rest[0].trim();
            if file.is_empty() {
                return Err("usage: buffdeck-msg code diff <file> [folder]".into());
            }
            let root = local_code_root(rest.get(1), "buffdeck-msg code diff <file> [folder]")?;
            let d = crate::code::git_diff(&root, file);
            if !d.error.trim().is_empty() {
                return Err(d.error.trim().to_string());
            }
            Ok(if d.text.trim().is_empty() {
                "(no diff)".into()
            } else {
                d.text.trim_end().to_string()
            })
        }
        other => Err(format!(
            "unknown code command '{}' (use status|files|diff)",
            other
        )),
    }
}

/// Build the output for `buffdeck-msg worktree list|new|rm`. Local only.
fn worktree_command(args: &[String]) -> Result<String, String> {
    let sub = args
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "list".into());
    let rest = if args.is_empty() { &[][..] } else { &args[1..] };
    match sub.as_str() {
        "list" | "ls" => {
            if rest.len() > 1 {
                return Err("usage: buffdeck-msg worktree list [folder]".into());
            }
            let root = local_code_root(rest.first(), "buffdeck-msg worktree list [folder]")?;
            let list = crate::code::worktree_list(&root)?;
            Ok(worktree_text(&list))
        }
        "new" | "add" => {
            if rest.is_empty() || rest.len() > 2 {
                return Err("usage: buffdeck-msg worktree new <name> [folder]".into());
            }
            let name = rest[0].trim();
            if name.is_empty() {
                return Err("usage: buffdeck-msg worktree new <name> [folder]".into());
            }
            let root = local_code_root(rest.get(1), "buffdeck-msg worktree new <name> [folder]")?;
            let base = crate::config::buffdeck_home().join("worktrees");
            let w = crate::code::worktree_create(&root, name, &base)?;
            Ok(format!("created worktree {}\nbranch: {}", w.path, w.branch))
        }
        "rm" | "remove" => {
            if rest.is_empty() || rest.len() > 2 {
                return Err("usage: buffdeck-msg worktree rm <path> [folder]".into());
            }
            let path = rest[0].trim();
            if path.is_empty() {
                return Err("usage: buffdeck-msg worktree rm <path> [folder]".into());
            }
            let root = local_code_root(rest.get(1), "buffdeck-msg worktree rm <path> [folder]")?;
            crate::code::worktree_remove(&root, path)?;
            Ok(format!("removed worktree {}", path))
        }
        other => Err(format!(
            "unknown worktree command '{}' (use list|new|rm)",
            other
        )),
    }
}

fn print_local_result(result: Result<String, String>) -> i32 {
    match result {
        Ok(text) => {
            if !text.is_empty() {
                println!("{}", text);
            }
            0
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}

pub(super) fn code_cli(args: &[String]) -> i32 {
    print_local_result(code_command(args))
}

pub(super) fn worktree_cli(args: &[String]) -> i32 {
    print_local_result(worktree_command(args))
}

#[cfg(test)]
mod code_cli_tests {
    use super::*;
    use crate::code::{GitFile, GitStatus, TreeEntry, Worktree};
    use crate::msg_cli::autonomy::parse_autonomy_goal_args;
    use crate::msg_cli::autonomy::parse_autonomy_limits_args;
    use crate::msg_cli::autonomy::parse_goal_template_save_args;
    use std::fs;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn code_and_worktree_args_are_validated() {
        for bad in [
            args(&["status", "a", "b"]),
            args(&["files", "a", "b"]),
            args(&["diff"]),
            args(&["diff", "a", "b", "c"]),
        ] {
            let e = code_command(&bad).unwrap_err();
            assert!(e.contains("usage"), "{}", e);
        }
        assert!(
            code_command(&args(&["bogus"]))
                .unwrap_err()
                .contains("unknown code command")
        );
        for bad in [
            args(&["list", "a", "b"]),
            args(&["new"]),
            args(&["new", "a", "b", "c"]),
            args(&["rm"]),
            args(&["rm", "a", "b", "c"]),
        ] {
            let e = worktree_command(&bad).unwrap_err();
            assert!(e.contains("usage"), "{}", e);
        }
        assert!(
            worktree_command(&args(&["bogus"]))
                .unwrap_err()
                .contains("unknown worktree command")
        );
    }

    #[test]
    fn code_text_formatters_are_plain() {
        let entries = vec![
            TreeEntry {
                path: "src".into(),
                name: "src".into(),
                depth: 0,
                is_dir: true,
            },
            TreeEntry {
                path: "src/main.rs".into(),
                name: "main.rs".into(),
                depth: 1,
                is_dir: false,
            },
        ];
        assert_eq!(code_files_text(&entries), "src/\nsrc/main.rs");
        assert_eq!(code_files_text(&[]), "(empty)");

        let main = Worktree {
            path: "/repo".into(),
            branch: "main".into(),
            head: "abc".into(),
            main: true,
            current: true,
            ..Default::default()
        };
        let side = Worktree {
            path: "/wt/demo".into(),
            branch: "buffdeck/demo".into(),
            ..Default::default()
        };
        assert_eq!(
            worktree_text(&[main, side]),
            "/repo  main  [main]  [current]\n/wt/demo  buffdeck/demo"
        );
        assert_eq!(worktree_text(&[]), "(none)");

        let changed = GitStatus {
            is_git: true,
            branch: "main".into(),
            files: vec![GitFile {
                path: "a.txt".into(),
                code: " M".into(),
            }],
            ..Default::default()
        };
        assert_eq!(
            code_status_text(&changed).unwrap(),
            "branch: main\n M a.txt"
        );
        let clean = GitStatus {
            is_git: true,
            branch: "dev".into(),
            ..Default::default()
        };
        assert_eq!(
            code_status_text(&clean).unwrap(),
            "branch: dev\nworking tree clean"
        );
        let nongit = GitStatus {
            is_git: false,
            ..Default::default()
        };
        assert_eq!(
            code_status_text(&nongit).unwrap_err(),
            "not a git repository"
        );
    }

    #[test]
    fn code_status_outside_git_is_an_error() {
        let dir = std::env::temp_dir().join(format!("buffdeck-code-cli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let err = code_command(&args(&["status", &dir.to_string_lossy()])).unwrap_err();
        assert!(!err.trim().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn autonomy_limits_args_parse_and_validate_ranges() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            parse_autonomy_limits_args(&args(&["--parallel", "2"])).unwrap(),
            (Some(2), None)
        );
        assert_eq!(
            parse_autonomy_limits_args(&args(&["--daily=250"])).unwrap(),
            (None, Some(250))
        );
        assert_eq!(
            parse_autonomy_limits_args(&args(&["--parallel", "4", "--daily", "999"])).unwrap(),
            (Some(4), Some(999))
        );
        assert_eq!(
            parse_autonomy_limits_args(&args(&["-p", "1", "-d", "1"])).unwrap(),
            (Some(1), Some(1))
        );
        assert!(parse_autonomy_limits_args(&args(&[])).is_err());
        assert!(parse_autonomy_limits_args(&args(&["--parallel", "0"])).is_err());
        assert!(parse_autonomy_limits_args(&args(&["--parallel", "5"])).is_err());
        assert!(parse_autonomy_limits_args(&args(&["--daily", "0"])).is_err());
        assert!(parse_autonomy_limits_args(&args(&["--daily", "1000"])).is_err());
        assert!(parse_autonomy_limits_args(&args(&["--daily", "abc"])).is_err());
        assert!(parse_autonomy_limits_args(&args(&["--parallel"])).is_err());
        assert!(parse_autonomy_limits_args(&args(&["--nope", "1"])).is_err());
    }

    #[test]
    fn autonomy_goal_args_parse_name_and_idea() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            parse_autonomy_goal_args(&args(&["goal-demo", "--idea", "build a notes app"])).unwrap(),
            (
                "goal-demo".to_string(),
                "build a notes app".to_string(),
                None
            )
        );
        assert_eq!(
            parse_autonomy_goal_args(&args(&["--name", " demo ", "--goal=make a page"])).unwrap(),
            ("demo".to_string(), "make a page".to_string(), None)
        );
        assert_eq!(
            parse_autonomy_goal_args(&args(&["-n", "demo", "-g", "idea text"])).unwrap(),
            ("demo".to_string(), "idea text".to_string(), None)
        );
        assert_eq!(
            parse_autonomy_goal_args(&args(&["demo", "build", "a", "page"])).unwrap(),
            ("demo".to_string(), "build a page".to_string(), None)
        );
        assert_eq!(
            parse_autonomy_goal_args(&args(&["demo", "--template", "Notes-App"])).unwrap(),
            ("demo".to_string(), String::new(), Some("notes-app".into()))
        );
        assert_eq!(
            parse_autonomy_goal_args(&args(&[
                "--name=demo",
                "--template=notes",
                "--idea",
                "override"
            ]))
            .unwrap(),
            (
                "demo".to_string(),
                "override".to_string(),
                Some("notes".into())
            )
        );
        for bad in [
            vec![],
            vec!["demo"],
            vec!["demo", "--idea"],
            vec!["demo", "--idea", "x", "extra"],
            vec![".hidden", "--idea", "x"],
            vec!["../escape", "--idea", "x"],
            vec!["demo", "--nope", "x"],
            vec!["demo", "--template"],
            vec!["demo", "--template", "../bad"],
            vec!["demo", "--template", "notes", "--template", "other"],
            vec!["demo", "--template", "notes", "extra words"],
        ] {
            assert!(parse_autonomy_goal_args(&args(&bad)).is_err(), "{bad:?}");
        }
        let long = "x".repeat(crate::project::GOAL_MAX_CHARS + 1);
        assert!(parse_autonomy_goal_args(&args(&["demo", "--idea", &long])).is_err());
    }

    #[test]
    fn goal_template_save_args_parse_and_validate() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            parse_goal_template_save_args(&args(&[
                "notes",
                "--name",
                "Notes App",
                "--goal",
                "make a notes app",
                "--task",
                "Add list",
                "--task=Add save"
            ]))
            .unwrap(),
            (
                "notes".to_string(),
                "Notes App".to_string(),
                "make a notes app".to_string(),
                vec!["Add list".to_string(), "Add save".to_string()]
            )
        );
        assert_eq!(
            parse_goal_template_save_args(&args(&["--goal=ship it", "-n", "Ship", "fast"]))
                .unwrap(),
            (
                "fast".to_string(),
                "Ship".to_string(),
                "ship it".to_string(),
                Vec::<String>::new()
            )
        );
        for bad in [
            vec![],
            vec!["notes"],
            vec!["notes", "--goal"],
            vec!["notes", "--goal", "x", "extra"],
            vec!["../bad", "--goal", "x"],
            vec!["notes", "--goal", "x", "--task"],
            vec![
                "notes", "--goal", "x", "--task", "a", "--task", "b", "extra",
            ],
            vec!["notes", "--goal", "x", "--nope", "y"],
            vec!["notes", "--goal", "x", "--goal", "y"],
            vec!["notes", "--goal", "x", "--name", "a", "--name", "b"],
        ] {
            assert!(
                parse_goal_template_save_args(&args(&bad)).is_err(),
                "{bad:?}"
            );
        }
    }
}
