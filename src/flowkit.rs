//! Flowkit bridge: the standalone AI coding workflow kit (`flowkit/`).
//!
//! Flowkit is a separate, standalone setup: Markdown skills + templates + the
//! stdlib-only Python CLI `flowkit/flow.py`. It works without BuffDeck. This
//! module embeds the kit files so BuffDeck can find or unpack a runnable copy,
//! and runs the kit CLI for BuffDeck actions and `buffdeck-msg flow`.

use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Workflow step names; BuffDeck action ids are `flow-<step>`.
pub const FLOW_STEPS: [&str; 10] = [
    "init",
    "grill",
    "glossary",
    "adr",
    "spec",
    "tickets",
    "implement",
    "review",
    "retro",
    "arch",
];

/// Every runnable file in `flowkit/`, embedded so BuffDeck can unpack a
/// standalone copy when the source folder is not next to the binary.
pub const KIT_FILES: &[(&str, &str)] = &[
    ("README.md", include_str!("../flowkit/README.md")),
    ("flow.py", include_str!("../flowkit/flow.py")),
    ("flow", include_str!("../flowkit/flow")),
    ("flow.cmd", include_str!("../flowkit/flow.cmd")),
    (
        "skills/grill-with-docs/SKILL.md",
        include_str!("../flowkit/skills/grill-with-docs/SKILL.md"),
    ),
    (
        "skills/domain-modeling/SKILL.md",
        include_str!("../flowkit/skills/domain-modeling/SKILL.md"),
    ),
    (
        "skills/to-spec/SKILL.md",
        include_str!("../flowkit/skills/to-spec/SKILL.md"),
    ),
    (
        "skills/to-tickets/SKILL.md",
        include_str!("../flowkit/skills/to-tickets/SKILL.md"),
    ),
    (
        "skills/implement/SKILL.md",
        include_str!("../flowkit/skills/implement/SKILL.md"),
    ),
    (
        "skills/implement-spec/SKILL.md",
        include_str!("../flowkit/skills/implement-spec/SKILL.md"),
    ),
    (
        "skills/code-review/SKILL.md",
        include_str!("../flowkit/skills/code-review/SKILL.md"),
    ),
    (
        "skills/retro/SKILL.md",
        include_str!("../flowkit/skills/retro/SKILL.md"),
    ),
    (
        "skills/improve-architecture/SKILL.md",
        include_str!("../flowkit/skills/improve-architecture/SKILL.md"),
    ),
    (
        "templates/GLOSSARY.md",
        include_str!("../flowkit/templates/GLOSSARY.md"),
    ),
    (
        "templates/ADR.md",
        include_str!("../flowkit/templates/ADR.md"),
    ),
    (
        "templates/SPEC.md",
        include_str!("../flowkit/templates/SPEC.md"),
    ),
    (
        "templates/TICKET.md",
        include_str!("../flowkit/templates/TICKET.md"),
    ),
    (
        "templates/CODING_STANDARDS.md",
        include_str!("../flowkit/templates/CODING_STANDARDS.md"),
    ),
    (
        "templates/REVIEW.md",
        include_str!("../flowkit/templates/REVIEW.md"),
    ),
    (
        "templates/RETRO.md",
        include_str!("../flowkit/templates/RETRO.md"),
    ),
    (
        "templates/ARCH-REVIEW.md",
        include_str!("../flowkit/templates/ARCH-REVIEW.md"),
    ),
    (
        "templates/PR.md",
        include_str!("../flowkit/templates/PR.md"),
    ),
    (
        "templates/AGENTS-BLOCK.md",
        include_str!("../flowkit/templates/AGENTS-BLOCK.md"),
    ),
];

/// Parsed `flow.py --json` result. Unknown fields are ignored.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct FlowOut {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub step: String,
    #[serde(default)]
    pub feature: Option<String>,
    #[serde(default)]
    pub ticket: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub worktree: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub base: Option<String>,
    #[serde(default)]
    pub reused: bool,
}

/// Build a command that never flashes a console window on Windows.
fn hidden_command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Join a `/`-separated relative kit path onto `dir`.
fn kit_path(dir: &Path, rel: &str) -> PathBuf {
    rel.split('/')
        .fold(dir.to_path_buf(), |p, part| p.join(part))
}

/// True when `dir` looks like a runnable kit folder.
fn has_flow_py(dir: &Path) -> bool {
    dir.join("flow.py").is_file()
}

/// Locate a runnable kit folder (`flow.py` inside) or unpack the embedded copy.
///
/// Order: `FLOWKIT_DIR`, the source checkout next to `Cargo.toml`, installs
/// next to the binary (`flowkit/` or `../share/buffdeck/flowkit`), then the
/// embedded copy under `<buffdeck_home>/flowkit`.
pub fn kit_dir() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("FLOWKIT_DIR") {
        let dir = PathBuf::from(dir);
        if !dir.as_os_str().is_empty() && has_flow_py(&dir) {
            return Ok(dir);
        }
    }
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("flowkit");
    if has_flow_py(&source) {
        return Ok(source);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(bin_dir) = exe.parent()
    {
        let candidates = [
            bin_dir.join("flowkit"),
            bin_dir
                .join("..")
                .join("share")
                .join("buffdeck")
                .join("flowkit"),
            bin_dir.join("..").join("share").join("flowkit"),
        ];
        for dir in candidates {
            if has_flow_py(&dir) {
                return Ok(dir);
            }
        }
    }
    install_kit_to(&crate::config::buffdeck_home().join("flowkit"))
}

/// Write every embedded kit file into `dir`, refreshing files whose content
/// differs. Returns the folder path.
pub fn install_kit_to(dir: &Path) -> Result<PathBuf, String> {
    if dir.as_os_str().is_empty() {
        return Err("Flowkit folder is empty.".into());
    }
    for (rel, content) in KIT_FILES {
        let path = kit_path(dir, rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {}", parent.display(), e))?;
        }
        let same = std::fs::read(&path)
            .map(|old| old.as_slice() == content.as_bytes())
            .unwrap_or(false);
        if !same {
            std::fs::write(&path, content)
                .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
        }
        // The launchers and flow.py should be runnable directly on Unix.
        #[cfg(unix)]
        if *rel == "flow" || *rel == "flow.py" {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
        }
    }
    Ok(dir.to_path_buf())
}

/// True when a Python 3 interpreter starts for `program` + `lead`.
fn python_works(program: &str, lead: &[String]) -> bool {
    let mut cmd = hidden_command(program);
    cmd.args(lead).args([
        "-c",
        "import sys; raise SystemExit(0 if sys.version_info[0] == 3 else 1)",
    ]);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.status().map(|s| s.success()).unwrap_or(false)
}

/// Find a Python 3 interpreter. Returns the program and leading arguments
/// (for example `("py", ["-3"])` on Windows).
///
/// Order: `FLOWKIT_PYTHON`, `python3`, `python`, and `py -3` on Windows.
pub fn python_command() -> Result<(String, Vec<String>), String> {
    let mut candidates: Vec<(String, Vec<String>)> = Vec::new();
    if let Ok(raw) = std::env::var("FLOWKIT_PYTHON") {
        let raw = raw.trim();
        if !raw.is_empty() {
            if Path::new(raw).is_file() {
                candidates.push((raw.to_string(), Vec::new()));
            } else {
                let parts: Vec<String> = raw.split_whitespace().map(str::to_string).collect();
                if let Some((program, lead)) = parts.split_first() {
                    candidates.push((program.clone(), lead.to_vec()));
                }
            }
        }
    }
    candidates.push(("python3".into(), Vec::new()));
    candidates.push(("python".into(), Vec::new()));
    #[cfg(windows)]
    candidates.push(("py".into(), vec!["-3".to_string()]));
    for (program, lead) in &candidates {
        if python_works(program, lead) {
            return Ok((program.clone(), lead.clone()));
        }
    }
    Err("Python 3 is required for Flowkit. Install Python 3 or set FLOWKIT_PYTHON.".into())
}

/// Trimmed, length-capped message text for errors shown in a toast.
fn error_text(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.chars().take(400).collect())
    }
}

/// Run `flow.py <args> --project <project> --json` and parse the JSON result.
///
/// `Err` carries the kit's own `error` message when it reports `ok: false`,
/// otherwise stderr/stdout text or the exit status.
pub fn run_flow(project: &Path, args: &[&str]) -> Result<FlowOut, String> {
    if !project.is_dir() {
        return Err(format!("Project folder not found: {}", project.display()));
    }
    let kit = kit_dir()?;
    let (program, lead) = python_command()?;
    let mut cmd = hidden_command(&program);
    cmd.args(&lead)
        .arg(kit.join("flow.py"))
        .args(args)
        .arg("--project")
        .arg(project)
        .arg("--json")
        .current_dir(project)
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .stdin(Stdio::null());
    let out = cmd
        .output()
        .map_err(|e| format!("cannot start Flowkit: {}", e))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = stdout.trim();
    let stderr = stderr.trim();
    if let Ok(parsed) = serde_json::from_str::<FlowOut>(stdout) {
        if !parsed.ok {
            return Err(error_text(&parsed.error).unwrap_or_else(|| "flowkit failed".into()));
        }
        if !out.status.success() {
            return Err(format!(
                "flowkit exited with status {}",
                out.status.code().unwrap_or(-1)
            ));
        }
        return Ok(parsed);
    }
    Err(error_text(stderr)
        .or_else(|| error_text(stdout))
        .unwrap_or_else(|| {
            format!(
                "flowkit exited with status {}",
                out.status.code().unwrap_or(-1)
            )
        }))
}

/// Run `flow.py <args>` verbatim in the current folder. Returns
/// `(success, stdout, stderr)` so callers can keep `--json` errors on stdout.
/// Keeps working when BuffDeck is closed.
pub fn run_flow_cli_status(args: &[&str]) -> Result<(bool, String, String), String> {
    let kit = kit_dir()?;
    let (program, lead) = python_command()?;
    let mut cmd = hidden_command(&program);
    cmd.args(&lead)
        .arg(kit.join("flow.py"))
        .args(args)
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .stdin(Stdio::null());
    let out = cmd
        .output()
        .map_err(|e| format!("cannot start Flowkit: {}", e))?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    ))
}

/// File name for the readable copy of a Flowkit prompt saved for the human.
pub fn prompt_copy_name(project: &Path, step: &str) -> String {
    let raw = project
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("project");
    let slug: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(48)
        .collect();
    let slug = if slug.is_empty() {
        "project".to_string()
    } else {
        slug
    };
    format!("{}-{}.md", slug, step)
}

/// Save a readable copy of a step prompt in `dir` (see [`save_prompt_copy`]).
pub fn save_prompt_copy_in(
    dir: &Path,
    project: &Path,
    step: &str,
    prompt: &str,
) -> Option<PathBuf> {
    std::fs::create_dir_all(dir).ok()?;
    let path = dir.join(prompt_copy_name(project, step));
    std::fs::write(&path, prompt).ok()?;
    Some(path)
}

/// Save a copy of a step prompt under `<buffdeck home>/flow-prompts/` so the
/// human can read the whole prompt before pressing Enter in the chat composer
/// (the single-line composer shows only the start of a long prompt).
pub fn save_prompt_copy(project: &Path, step: &str, prompt: &str) -> Option<PathBuf> {
    let dir = crate::config::buffdeck_home().join("flow-prompts");
    save_prompt_copy_in(&dir, project, step, prompt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TMP: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = NEXT_TMP.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "bd_flowkit_{}_{}_{}_{}",
            tag,
            std::process::id(),
            crate::util::now_ms(),
            n
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn flow_out_parses_prompt_worktree_and_error_json() {
        let ok: FlowOut = serde_json::from_str(
            r##"{
                "ok": true,
                "summary": "Worktree ready for teleprompter/01",
                "step": "implement",
                "feature": "teleprompter",
                "ticket": "teleprompter/01",
                "worktree": "/tmp/wt",
                "branch": "flow/teleprompter-01",
                "status": "in-progress",
                "reused": true,
                "prompt": "# Flowkit: implement",
                "unknown_future_field": 7
            }"##,
        )
        .unwrap();
        assert!(ok.ok);
        assert_eq!(ok.ticket.as_deref(), Some("teleprompter/01"));
        assert_eq!(ok.worktree.as_deref(), Some("/tmp/wt"));
        assert_eq!(ok.branch.as_deref(), Some("flow/teleprompter-01"));
        assert_eq!(ok.status.as_deref(), Some("in-progress"));
        assert!(ok.reused);
        assert!(ok.prompt.contains("implement"));
        assert_eq!(ok.title, None);
        assert_eq!(ok.base, None);
        assert!(ok.error.is_empty());

        let err: FlowOut =
            serde_json::from_str(r#"{"ok": false, "error": "Ticket is blocked"}"#).unwrap();
        assert!(!err.ok);
        assert_eq!(err.error, "Ticket is blocked");
        assert!(err.summary.is_empty());
        assert!(err.prompt.is_empty());
    }

    #[test]
    fn kit_files_cover_flow_py_skills_and_templates() {
        assert_eq!(KIT_FILES.len(), 23);
        for want in [
            "README.md",
            "flow.py",
            "flow",
            "flow.cmd",
            "skills/grill-with-docs/SKILL.md",
            "skills/domain-modeling/SKILL.md",
            "skills/to-spec/SKILL.md",
            "skills/to-tickets/SKILL.md",
            "skills/implement/SKILL.md",
            "skills/implement-spec/SKILL.md",
            "skills/code-review/SKILL.md",
            "skills/retro/SKILL.md",
            "skills/improve-architecture/SKILL.md",
            "templates/GLOSSARY.md",
            "templates/ADR.md",
            "templates/SPEC.md",
            "templates/TICKET.md",
            "templates/CODING_STANDARDS.md",
            "templates/REVIEW.md",
            "templates/RETRO.md",
            "templates/ARCH-REVIEW.md",
            "templates/PR.md",
            "templates/AGENTS-BLOCK.md",
        ] {
            assert!(
                KIT_FILES.iter().any(|(rel, _)| *rel == want),
                "missing kit file {want}"
            );
        }
        for step in [
            "grill",
            "glossary",
            "adr",
            "spec",
            "tickets",
            "implement",
            "review",
            "retro",
            "arch",
        ] {
            assert!(FLOW_STEPS.contains(&step), "missing step {step}");
        }
    }

    #[test]
    fn kit_files_match_the_source_flowkit_folder() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("flowkit");
        assert!(root.is_dir(), "source flowkit/ folder is missing");
        fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, base, out);
                } else {
                    out.push(
                        path.strip_prefix(base)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                    );
                }
            }
        }
        let mut on_disk = Vec::new();
        walk(&root, &root, &mut on_disk);
        // test_flow.py is the kit's own test suite and is not unpacked.
        on_disk.retain(|rel| rel != "test_flow.py");
        on_disk.sort();
        let mut embedded: Vec<String> = KIT_FILES.iter().map(|(rel, _)| rel.to_string()).collect();
        embedded.sort();
        assert_eq!(
            embedded, on_disk,
            "KIT_FILES must list every runnable file in flowkit/"
        );
    }

    #[test]
    fn install_kit_to_writes_every_embedded_file_and_is_idempotent() {
        let dir = temp_dir("install");
        let nested = dir.join("nested").join("flowkit");
        let returned = install_kit_to(&nested).unwrap();
        assert_eq!(returned, nested);
        for (rel, content) in KIT_FILES {
            let path = kit_path(&nested, rel);
            let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {}", rel, e));
            assert_eq!(
                bytes.as_slice(),
                content.as_bytes(),
                "{rel} content mismatch"
            );
            assert!(!bytes.is_empty(), "{rel} is empty");
        }
        assert!(nested.join("flow.py").is_file());
        assert!(
            nested
                .join("skills")
                .join("retro")
                .join("SKILL.md")
                .is_file()
        );
        // A second run refreshes nothing and still succeeds.
        let again = install_kit_to(&nested).unwrap();
        assert_eq!(again, nested);
        // A stale byte is replaced instead of kept.
        std::fs::write(nested.join("flow.py"), "stale").unwrap();
        install_kit_to(&nested).unwrap();
        let fixed = std::fs::read_to_string(nested.join("flow.py")).unwrap();
        assert_eq!(
            fixed.as_bytes(),
            KIT_FILES
                .iter()
                .find(|(rel, _)| *rel == "flow.py")
                .unwrap()
                .1
                .as_bytes()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prompt_copy_name_is_a_safe_file_name_and_copy_is_written() {
        let dir = temp_dir("copy");
        let project = Path::new("/tmp/work/My App: v2!");
        assert_eq!(prompt_copy_name(project, "grill"), "My-App--v2--grill.md");
        assert_eq!(
            prompt_copy_name(Path::new("/"), "retro"),
            "project-retro.md"
        );
        let path = save_prompt_copy_in(
            &dir.join("flow-prompts"),
            project,
            "grill",
            "# prompt\nbody",
        )
        .unwrap();
        assert!(path.ends_with("My-App--v2--grill.md"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "# prompt\nbody");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_flow_init_and_prompt_on_temp_project() {
        if python_command().is_err() {
            return; // No Python 3 on this machine; kit tests skip.
        }
        // Only run against the real kit, never the placeholder text.
        let ready = KIT_FILES
            .iter()
            .any(|(rel, text)| *rel == "flow.py" && text.contains("def build_prompt"));
        if !ready {
            return;
        }
        let dir = temp_dir("run");
        let init = run_flow(&dir, &["init", "--install"]).unwrap();
        assert!(init.ok);
        assert!(init.summary.contains("Flowkit"), "{}", init.summary);
        assert!(dir.join("GLOSSARY.md").is_file());
        assert!(dir.join("docs/CODING_STANDARDS.md").is_file());
        assert!(
            dir.join(".agents/skills/flow-grill-with-docs/SKILL.md")
                .is_file()
        );
        let grill = run_flow(&dir, &["prompt", "grill", "--idea", "demo idea"]).unwrap();
        assert_eq!(grill.step, "grill");
        assert!(
            grill.prompt.contains("## Skill:"),
            "{}",
            &grill.prompt[..80.min(grill.prompt.len())]
        );
        assert!(grill.prompt.contains("demo idea"));
        let err = run_flow(&dir, &["prompt", "spec"]).unwrap_err();
        assert!(!err.is_empty());
        let (ok, stdout, _) = run_flow_cli_status(&["--help"]).unwrap();
        assert!(ok && stdout.contains("usage:"), "{stdout}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn kit_dir_honors_flowkit_dir_env() {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = temp_dir("kitdir");
        std::fs::write(
            dir.join("flow.py"),
            "# dummy kit for the env override test\n",
        )
        .unwrap();
        let prev = std::env::var_os("FLOWKIT_DIR");
        // SAFETY: serialized by TEST_ENV_LOCK and restored below.
        unsafe { std::env::set_var("FLOWKIT_DIR", &dir) };
        let found = kit_dir().unwrap();
        match prev {
            Some(v) => unsafe { std::env::set_var("FLOWKIT_DIR", v) },
            None => unsafe { std::env::remove_var("FLOWKIT_DIR") },
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(found, dir);
    }
}
