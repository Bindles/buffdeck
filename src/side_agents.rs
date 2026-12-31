//! P5 SIDE AGENTS: `ctl agents start <lane> <job-file>` and
//! `ctl agents stop <name>`.
//!
//! A side agent is one real CLI run that BuffDeck starts for a job file,
//! hidden (no console window), and can stop again. Runs live in
//! `<loop>/side-agents.json` (`side-agents/<name>.run.json` is the runner
//! spec, `side-agents/<name>.log` the run output). The agent view shows each
//! run as one row (`kilo-1`, `kilo-2`, ...) and counts it in `working` while it
//! is up, `done` or `failed` when it ends, and drops it again when it is
//! stopped.
//!
//! The run is done by the same exe in runner mode (`buffdeck __side-run
//! <spec>`): it starts the CLI with no window, sends stdout and stderr to the
//! log, waits, and writes the exit code and state back to the registry. A stop
//! kills that process tree (`taskkill /F /T` on Windows).
//!
//! Only the free headless CLI lane is wired: `kilo` runs
//! `kilo run --model kilo/kilo-auto/free <prompt>` (no `--auto`, so the job
//! cannot change files without approval). Any other lane gets a plain reason.

use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// File name of the run registry in the loop folder.
pub const REGISTRY: &str = "side-agents.json";
/// Folder under the loop folder: runner specs and run logs.
pub const RUNS_DIR: &str = "side-agents";
/// The free model the Kilo lane runs.
pub const KILO_MODEL: &str = "kilo/kilo-auto/free";
/// The lanes that can be started on this PC, for plain error text.
pub const STARTABLE: &str = "kilo";

/// One side agent run.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SideRun {
    /// Row name in the agent view, for example `kilo-1`.
    pub name: String,
    /// Lane the run belongs to: CLI key, for example `kilo`.
    pub lane: String,
    /// CLI key the agent view knows (`CLI_AGENTS`), for example `kilo`.
    pub cli: String,
    /// Job title: first line of the job file, or its `title`.
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub job_file: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub prompt: String,
    /// PID of the runner process (the CLI is its child).
    #[serde(default)]
    pub pid: u32,
    #[serde(default)]
    pub log: String,
    /// `up`, `done` or `failed`.
    #[serde(default)]
    pub state: String,
    /// Exit code of the CLI when the run ended. `-1` means it did not start.
    #[serde(default)]
    pub exit: Option<i32>,
    #[serde(default)]
    pub started_ms: i64,
    #[serde(default)]
    pub ended_ms: Option<i64>,
}

/// Runner spec written by `start` and read by `__side-run`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RunSpec {
    pub dir: String,
    pub name: String,
    pub program: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub log: String,
}

pub fn registry_path(dir: &Path) -> PathBuf {
    dir.join(REGISTRY)
}

pub fn runs_dir(dir: &Path) -> PathBuf {
    dir.join(RUNS_DIR)
}

fn clip(text: &str, max: usize) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() <= max {
        clean
    } else {
        let mut s: String = clean.chars().take(max.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

fn day_of(ms: i64) -> String {
    crate::agent_view::at_text(ms).chars().take(10).collect()
}

// ---------------------------------------------------------------------------
// Registry
// ---------------------------------------------------------------------------

/// Runs as stored in `<loop>/side-agents.json`. Missing or bad file: empty.
pub fn read_registry(dir: &Path) -> Vec<SideRun> {
    let Ok(text) = std::fs::read_to_string(registry_path(dir)) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<SideRun>>(&text).unwrap_or_default()
}

/// Write the registry (temp file then rename).
pub fn write_registry(dir: &Path, runs: &[SideRun]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {}", dir.display(), e))?;
    let text = serde_json::to_string_pretty(runs)
        .map_err(|e| format!("cannot encode {}: {}", REGISTRY, e))?
        + "\n";
    let target = registry_path(dir);
    let tmp = dir.join("side-agents.json.tmp");
    std::fs::write(&tmp, text.as_bytes())
        .map_err(|e| format!("cannot write {}: {}", REGISTRY, e))?;
    if std::fs::rename(&tmp, &target).is_err() {
        std::fs::copy(&tmp, &target).map_err(|e| format!("cannot replace {}: {}", REGISTRY, e))?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(())
}

/// Runs as they are right now: a run marked `up` whose runner is gone becomes
/// `failed` (`process gone`), and runs that ended on an earlier day are
/// dropped. Stopped runs are removed by `stop` itself.
pub fn live_runs(dir: &Path, now_ms: i64) -> Vec<SideRun> {
    let mut runs = read_registry(dir);
    for r in &mut runs {
        if r.state == "up" && (r.pid == 0 || !crate::instance::pid_running(r.pid)) {
            r.state = "failed".into();
            r.exit = None;
            r.ended_ms = Some(now_ms);
        }
    }
    runs.retain(|r| match r.ended_ms {
        None => true,
        Some(end) => day_of(end) == day_of(now_ms),
    });
    runs
}

/// How many side agents are up now.
pub fn up_count(runs: &[SideRun]) -> usize {
    runs.iter().filter(|r| r.state == "up").count()
}

fn up_text(runs: &[SideRun]) -> String {
    let up: Vec<String> = runs
        .iter()
        .filter(|r| r.state == "up")
        .map(|r| format!("{} (\"{}\")", r.name, clip(&r.title, 32)))
        .collect();
    if up.is_empty() {
        "none".to_string()
    } else {
        up.join(", ")
    }
}

// ---------------------------------------------------------------------------
// Lanes
// ---------------------------------------------------------------------------

/// True when `q` names a freecode lane (`j-22`, `j-23`, ...).
fn is_freecode_lane(q: &str) -> bool {
    q == "freecode"
        || q.starts_with("freecode-")
        || q.strip_prefix("j-")
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == '-'))
}

/// True when `q` names a PC agent lane (`asus`, `buffy-0`, ...).
fn is_pc_lane(q: &str) -> bool {
    q.starts_with("buffy")
        || matches!(
            q,
            "asus" | "aw" | "legion" | "chicken" | "legionpc" | "aurora13" | "this-pc" | "this pc"
        )
}

/// The CLI lane a start would run on, or a plain reason why it cannot start.
pub fn startable_lane(query: &str) -> Result<&'static crate::workers::CliDef, String> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Err(format!(
            "agents start needs a lane (example: buffdeck-msg ctl agents start kilo jobs/pong.md) · startable lanes on this PC: {}",
            STARTABLE
        ));
    }
    let def = crate::workers::CLI_DEFS.iter().find(|d| {
        d.id.eq_ignore_ascii_case(&q)
            || d.label.eq_ignore_ascii_case(&q)
            || d.aliases.iter().any(|a| a.eq_ignore_ascii_case(&q))
            || d.bins.iter().any(|b| b.eq_ignore_ascii_case(&q))
    });
    if let Some(d) = def {
        if d.id == "kilo" {
            return Ok(d);
        }
        return Err(format!(
            "lane {} has no free headless command wired on this PC · startable lanes: {}",
            d.label, STARTABLE
        ));
    }
    if is_freecode_lane(&q) {
        return Err(format!(
            "lane {} is a freecode lane · the freecode terminal is paused on this PC (the freecode shim prints a paused message), so no run was started · startable lanes: {}",
            q, STARTABLE
        ));
    }
    if is_pc_lane(&q) {
        return Err(format!(
            "lane {} is a PC agent lane · send it a job with: buffdeck-msg ctl workers send <pc> <job>",
            q
        ));
    }
    if q.starts_with("freebuff") || q.starts_with("chat") {
        return Err(format!(
            "{} is a Freebuff chat, not a lane · startable lanes on this PC: {}",
            q, STARTABLE
        ));
    }
    Err(format!(
        "unknown lane \"{}\" · startable lanes on this PC: {}",
        q, STARTABLE
    ))
}

/// Command line for one lane and prompt.
pub fn cli_args(cli: &str, prompt: &str) -> Vec<String> {
    match cli {
        "kilo" => vec![
            "run".to_string(),
            "--model".to_string(),
            KILO_MODEL.to_string(),
            prompt.to_string(),
        ],
        _ => vec![prompt.to_string()],
    }
}

/// `C:/Users/me` for a Git Bash / MSYS path `/c/Users/me`; `None` for paths
/// that are not drive paths (`/usr/bin`).
pub fn msys_to_windows(path: &str) -> Option<PathBuf> {
    let rest = path.strip_prefix('/')?;
    let mut chars = rest.chars();
    let drive = chars.next()?;
    let after = chars.as_str();
    if !drive.is_ascii_alphabetic() || !after.starts_with('/') {
        return None;
    }
    Some(PathBuf::from(format!(
        "{}:{}",
        drive.to_ascii_uppercase(),
        after
    )))
}

/// First `<cli>.exe` / `<cli>.cmd` / `<cli>` found on this process PATH. On
/// Windows the usual bun, npm and pnpm bin folders are checked too, so a lane
/// starts the same way from Explorer and from a Git Bash shell.
pub fn find_program(bins: &[&str]) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        for d in crate::workers::path_dirs_from(&path) {
            let text = d.to_string_lossy().to_string();
            if cfg!(windows) && text.starts_with('/') {
                if let Some(fixed) = msys_to_windows(&text) {
                    dirs.push(fixed);
                }
                continue;
            }
            dirs.push(d);
        }
    }
    if cfg!(windows) {
        if let Some(home) = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
        {
            dirs.push(home.join(".bun").join("bin"));
            dirs.push(home.join(".local").join("bin"));
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(appdata).join("npm"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("pnpm").join("bin"));
        }
    }
    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ""]
    } else {
        &[""]
    };
    for bin in bins {
        for dir in &dirs {
            if dir.as_os_str().is_empty() {
                continue;
            }
            for ext in exts {
                let p = dir.join(format!("{}{}", bin, ext));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn next_name(runs: &[SideRun], lane: &str) -> String {
    let prefix = format!("{}-", lane);
    let mut used: Vec<u32> = Vec::new();
    for r in runs {
        if let Some(rest) = r.name.strip_prefix(&prefix)
            && let Ok(n) = rest.parse::<u32>()
        {
            used.push(n);
        }
    }
    let mut n = 1;
    while used.contains(&n) {
        n += 1;
    }
    format!("{}-{}", lane, n)
}

// ---------------------------------------------------------------------------
// Start
// ---------------------------------------------------------------------------

/// Start one hidden side agent for `job_file` on `lane`. Returns the answer
/// line, or the plain reason it did not start.
pub fn start(dir: &Path, lane_query: &str, job_file: &str, now_ms: i64) -> Result<String, String> {
    let def = startable_lane(lane_query)?;
    let job_path = job_file.trim().trim_matches('"');
    if job_path.is_empty() {
        return Err(format!(
            "agents start needs a job file after the lane (example: buffdeck-msg ctl agents start kilo jobs/pong.md) · startable lanes on this PC: {}",
            STARTABLE
        ));
    }
    let job = crate::workers::parse_job_file(Path::new(job_path))?;
    let folder = if job.folder.trim().is_empty() {
        Path::new(&job.path)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default()
    } else {
        let f = PathBuf::from(job.folder.trim());
        if !f.is_dir() {
            return Err(format!("job folder not found: {}", f.display()));
        }
        f.to_string_lossy().to_string()
    };
    let prompt = job.prompt.trim().to_string();
    if prompt.is_empty() {
        return Err(format!("job file has no prompt: {}", job.path));
    }

    let mut runs = live_runs(dir, now_ms);
    if let Some(up) = runs.iter().find(|r| r.state == "up" && r.lane == def.id) {
        return Err(format!(
            "lane {} is busy: side agent {} is up (\"{}\") · stop it first: buffdeck-msg ctl agents stop {}",
            def.label,
            up.name,
            clip(&up.title, 40),
            up.name
        ));
    }
    let before = up_count(&runs);
    let name = next_name(&runs, def.id);
    let runs_path = runs_dir(dir);
    std::fs::create_dir_all(&runs_path)
        .map_err(|e| format!("cannot create {}: {}", runs_path.display(), e))?;
    let log = runs_path.join(format!("{}.log", name));
    let spec_path = runs_path.join(format!("{}.run.json", name));
    let Some(program_path) = find_program(def.bins) else {
        return Err(format!(
            "lane {} is not installed on this PC: no {} found on PATH or in the bun, npm and pnpm bin folders · nothing was started",
            def.label,
            def.bins.join(" / ")
        ));
    };
    let program = program_path.to_string_lossy().to_string();
    let spec = RunSpec {
        dir: dir.to_string_lossy().to_string(),
        name: name.clone(),
        program: program.clone(),
        args: cli_args(def.id, &prompt),
        cwd: folder.clone(),
        log: log.to_string_lossy().to_string(),
    };
    std::fs::write(
        &spec_path,
        serde_json::to_string_pretty(&spec).unwrap_or_default() + "\n",
    )
    .map_err(|e| format!("cannot write {}: {}", spec_path.display(), e))?;

    let run = SideRun {
        name: name.clone(),
        lane: def.id.to_string(),
        cli: def.id.to_string(),
        title: job.title.trim().to_string(),
        job_file: job.path.clone(),
        folder: folder.clone(),
        prompt,
        pid: 0,
        log: log.to_string_lossy().to_string(),
        state: "up".into(),
        exit: None,
        started_ms: now_ms,
        ended_ms: None,
    };
    runs.push(run);
    write_registry(dir, &runs)?;

    let exe = std::env::current_exe()
        .map_err(|e| format!("cannot find the BuffDeck exe to start the run: {}", e))?;
    // The hidden runner outlives this CLI call. Keep it from inheriting our
    // stdout and stderr, or a caller that captures the answer waits for the
    // whole side agent instead of getting the result line at once.
    crate::platform::detach_std_handles();
    let spawned = crate::platform::hidden_command(exe.as_os_str())
        .arg("__side-run")
        .arg(&spec_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let child = match spawned {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&spec_path);
            let mut left = read_registry(dir);
            left.retain(|r| r.name != name);
            let _ = write_registry(dir, &left);
            return Err(format!("could not start {}: {}", def.label, e));
        }
    };
    let pid = child.id();
    // Put the pid on the run unless the runner already finished it.
    let mut reg = read_registry(dir);
    if let Some(r) = reg.iter_mut().find(|r| r.name == name)
        && r.state == "up"
        && r.pid == 0
    {
        r.pid = pid;
        let _ = write_registry(dir, &reg);
    }
    Ok(format!(
        "ok: started {} · {} · \"{}\" · pid {} · hidden · side agents up: {} -> {} · log {}",
        name,
        def.label,
        clip(&job.title, 48),
        pid,
        before,
        before + 1,
        log.display()
    ))
}

// ---------------------------------------------------------------------------
// Stop
// ---------------------------------------------------------------------------

/// Stop one side agent (by run name, or by lane name when one run is up on
/// that lane). Kills the runner and its CLI child, removes the run and says so.
pub fn stop(dir: &Path, name_query: &str, now_ms: i64) -> Result<String, String> {
    let q = name_query.trim().to_ascii_lowercase();
    let mut runs = live_runs(dir, now_ms);
    if q.is_empty() {
        return Err(format!(
            "agents stop needs a side agent name (example: buffdeck-msg ctl agents stop kilo-1) · up now: {}",
            up_text(&runs)
        ));
    }
    let idx = if let Some(i) = runs.iter().position(|r| r.name.to_ascii_lowercase() == q) {
        i
    } else {
        let on_lane: Vec<usize> = runs
            .iter()
            .enumerate()
            .filter(|(_, r)| r.state == "up" && r.lane.eq_ignore_ascii_case(&q))
            .map(|(i, _)| i)
            .collect();
        match on_lane.len() {
            1 => on_lane[0],
            0 => {
                return Err(format!(
                    "no side agent named {} is up · up now: {}",
                    name_query.trim(),
                    up_text(&runs)
                ));
            }
            _ => {
                let names: Vec<String> = on_lane.iter().map(|&i| runs[i].name.clone()).collect();
                return Err(format!(
                    "{} side agents are up on lane {}: {} · give the full name: buffdeck-msg ctl agents stop <name>",
                    names.len(),
                    q,
                    names.join(", ")
                ));
            }
        }
    };
    let run = runs[idx].clone();
    if run.state != "up" {
        return Err(format!(
            "side agent {} is not up: it already {} · up now: {}",
            run.name,
            if run.state == "done" {
                "finished"
            } else {
                "failed"
            },
            up_text(&runs)
        ));
    }
    if run.pid == 0 {
        runs[idx].state = "failed".into();
        runs[idx].ended_ms = Some(now_ms);
        write_registry(dir, &runs)?;
        return Err(format!(
            "side agent {} never got a process id · marked failed · up now: {}",
            run.name,
            up_text(&runs)
        ));
    }
    let before = up_count(&runs);
    crate::platform::kill_pid(run.pid);
    let mut gone = false;
    for _ in 0..25 {
        if !crate::instance::pid_running(run.pid) {
            gone = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    if !gone {
        return Err(format!(
            "side agent {} did not stop: pid {} is still running · try again or use: taskkill /F /PID {} /T",
            run.name, run.pid, run.pid
        ));
    }
    let secs = ((now_ms - run.started_ms).max(0)) / 1000;
    let ran = if secs == 0 {
        "under 1 s".to_string()
    } else {
        format!("{} s", secs)
    };
    let _ = std::fs::remove_file(runs_dir(dir).join(format!("{}.run.json", run.name)));
    runs.remove(idx);
    write_registry(dir, &runs)?;
    Ok(format!(
        "ok: stopped {} · {} · \"{}\" · ran {} · pid {} stopped · side agents up: {} -> {}",
        run.name,
        run.lane,
        clip(&run.title, 48),
        ran,
        run.pid,
        before,
        before.saturating_sub(1)
    ))
}

// ---------------------------------------------------------------------------
// Runner mode: `buffdeck __side-run <spec>`
// ---------------------------------------------------------------------------

/// CLI entry of the hidden runner. Returns the process exit code.
pub fn runner_cli(args: &[String]) -> i32 {
    match args.first() {
        Some(spec) => runner_main(Path::new(spec)),
        None => 2,
    }
}

/// Run the CLI named in `spec_path` hidden, log its output and write the exit
/// code and state back to the registry.
pub fn runner_main(spec_path: &Path) -> i32 {
    let Ok(text) = std::fs::read_to_string(spec_path) else {
        return 2;
    };
    let Ok(spec) = serde_json::from_str::<RunSpec>(&text) else {
        return 2;
    };
    let dir = PathBuf::from(&spec.dir);
    let _ = std::fs::create_dir_all(runs_dir(&dir));
    let log_path = PathBuf::from(&spec.log);
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(mut log) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
    else {
        return 2;
    };
    let _ = writeln!(
        log,
        "# side agent {} · {} {} · started {}",
        spec.name,
        spec.program,
        spec.args.join(" "),
        crate::agent_view::at_text(crate::util::now_ms())
    );
    let _ = log.flush();
    let out: Stdio = match log.try_clone() {
        Ok(f) => Stdio::from(f),
        Err(_) => Stdio::null(),
    };
    let err: Stdio = match log.try_clone() {
        Ok(f) => Stdio::from(f),
        Err(_) => Stdio::null(),
    };
    let mut cmd = crate::platform::hidden_command(OsStr::new(&spec.program));
    cmd.args(&spec.args)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err);
    if !spec.cwd.is_empty() && Path::new(&spec.cwd).is_dir() {
        cmd.current_dir(&spec.cwd);
    }
    let (state, exit) = match cmd.status() {
        Ok(st) => (if st.success() { "done" } else { "failed" }, st.code()),
        Err(e) => {
            let _ = writeln!(log, "could not start {}: {}", spec.program, e);
            let _ = log.flush();
            ("failed", Some(-1))
        }
    };
    let _ = writeln!(
        log,
        "# side agent {} {} · exit {} · ended {}",
        spec.name,
        state,
        exit.map(|c| c.to_string()).unwrap_or_else(|| "?".into()),
        crate::agent_view::at_text(crate::util::now_ms())
    );
    let _ = log.flush();
    let now = crate::util::now_ms();
    let mut runs = read_registry(&dir);
    if let Some(r) = runs.iter_mut().find(|r| r.name == spec.name) {
        if r.state == "up" {
            r.state = state.to_string();
            r.exit = exit;
            r.ended_ms = Some(now);
            let _ = write_registry(&dir, &runs);
        }
    } else {
        runs.push(SideRun {
            name: spec.name.clone(),
            lane: "kilo".into(),
            cli: "kilo".into(),
            pid: 0,
            log: spec.log.clone(),
            state: state.to_string(),
            exit,
            started_ms: now,
            ended_ms: Some(now),
            ..Default::default()
        });
        let _ = write_registry(&dir, &runs);
    }
    let _ = std::fs::remove_file(spec_path);
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-side-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn job_file(dir: &Path, name: &str, text: &str) -> String {
        let p = dir.join(name);
        std::fs::write(&p, text).unwrap();
        p.to_string_lossy().to_string()
    }

    #[test]
    fn msys_paths_become_windows_paths() {
        assert_eq!(
            msys_to_windows("/c/Users/B1NDL/.bun/bin"),
            Some(PathBuf::from("C:/Users/B1NDL/.bun/bin"))
        );
        assert_eq!(msys_to_windows("/usr/bin"), None);
        assert_eq!(msys_to_windows("C:/already/win"), None);
    }

    #[test]
    fn startable_lane_rules_are_plain() {
        for ok in ["kilo", "Kilo", "kilocode", "kilo-code"] {
            assert_eq!(startable_lane(ok).unwrap().id, "kilo", "{}", ok);
        }
        let err = startable_lane("opencode").unwrap_err();
        assert!(
            err.contains("OpenCode") && err.contains("no free headless"),
            "{}",
            err
        );
        let err = startable_lane("j-22").unwrap_err();
        assert!(
            err.contains("freecode lane") && err.contains("paused"),
            "{}",
            err
        );
        let err = startable_lane("asus").unwrap_err();
        assert!(
            err.contains("PC agent lane") && err.contains("workers send"),
            "{}",
            err
        );
        let err = startable_lane("freebuff:abc").unwrap_err();
        assert!(err.contains("Freebuff chat"), "{}", err);
        let err = startable_lane("zzz").unwrap_err();
        assert!(
            err.contains("unknown lane \"zzz\"") && err.contains("kilo"),
            "{}",
            err
        );
        assert!(startable_lane("").unwrap_err().contains("needs a lane"));
    }

    #[test]
    fn start_fails_loud_without_starting_anything() {
        let dir = temp_dir("fail");
        let now = crate::util::now_ms();
        let job = job_file(&dir, "pong.md", "Reply with the single word: pong\n");
        // Not a startable lane: no run is written.
        let err = start(&dir, "j-22", &job, now).unwrap_err();
        assert!(err.contains("paused"), "{}", err);
        assert!(!registry_path(&dir).exists());
        // Missing job file.
        let err = start(&dir, "kilo", &format!("{}/nope.md", dir.display()), now).unwrap_err();
        assert!(err.contains("job file not found"), "{}", err);
        // Missing job folder named in the job file.
        let bad = job_file(
            &dir,
            "bad.json",
            r#"{"title":"Bad folder","folder":"Z:/no/such/folder","prompt":"hi"}"#,
        );
        let err = start(&dir, "kilo", &bad, now).unwrap_err();
        assert!(err.contains("job folder not found"), "{}", err);
        assert!(read_registry(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn registry_prunes_old_runs_and_marks_dead_ones_failed() {
        let dir = temp_dir("prune");
        let now = crate::util::now_ms();
        let day = 24 * 60 * 60 * 1000_i64;
        let runs = vec![
            SideRun {
                name: "kilo-1".into(),
                lane: "kilo".into(),
                cli: "kilo".into(),
                title: "dead".into(),
                pid: 4_000_000,
                state: "up".into(),
                started_ms: now - 5000,
                ..Default::default()
            },
            SideRun {
                name: "kilo-2".into(),
                lane: "kilo".into(),
                cli: "kilo".into(),
                title: "old".into(),
                state: "done".into(),
                exit: Some(0),
                started_ms: now - 2 * day,
                ended_ms: Some(now - 2 * day),
                ..Default::default()
            },
        ];
        write_registry(&dir, &runs).unwrap();
        let live = live_runs(&dir, now);
        assert_eq!(live.len(), 1, "yesterday's finished run is dropped");
        assert_eq!(live[0].name, "kilo-1");
        assert_eq!(live[0].state, "failed");
        assert_eq!(live[0].exit, None);
        assert_eq!(up_count(&live), 0);
        assert_eq!(next_name(&live, "kilo"), "kilo-2");
        assert_eq!(next_name(&[live[0].clone()], "kilo"), "kilo-2");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    fn spawn_sleeper() -> u32 {
        let child = crate::platform::hidden_command(OsStr::new("cmd"))
            .args(["/C", "ping", "-n", "60", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let id = child.id();
        // The test kills the sleeper by pid; do not wait for it.
        std::mem::forget(child);
        id
    }

    #[cfg(not(windows))]
    fn spawn_sleeper() -> u32 {
        let child = crate::platform::hidden_command(OsStr::new("sleep"))
            .arg("60")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let id = child.id();
        // The test kills the sleeper by pid; do not wait for it.
        std::mem::forget(child);
        id
    }

    #[test]
    fn stop_kills_the_run_and_fails_loud_when_empty() {
        let dir = temp_dir("stop");
        let now = crate::util::now_ms();
        let pid = spawn_sleeper();
        assert!(crate::instance::pid_running(pid));
        let runs = vec![SideRun {
            name: "kilo-1".into(),
            lane: "kilo".into(),
            cli: "kilo".into(),
            title: "Sleep a while".into(),
            pid,
            state: "up".into(),
            started_ms: now - 3000,
            ..Default::default()
        }];
        write_registry(&dir, &runs).unwrap();
        assert_eq!(up_count(&live_runs(&dir, now)), 1);
        // Lane name resolves when exactly one run is up on that lane.
        let ok = stop(&dir, "kilo", now).unwrap();
        assert!(
            ok.starts_with("ok: stopped kilo-1 · kilo · \"Sleep a while\""),
            "{}",
            ok
        );
        assert!(ok.contains("side agents up: 1 -> 0"), "{}", ok);
        assert!(!crate::instance::pid_running(pid), "process tree is gone");
        assert!(read_registry(&dir).is_empty(), "stopped run is removed");
        // Nothing left to stop: plain reason.
        let err = stop(&dir, "kilo-1", now).unwrap_err();
        assert!(
            err.contains("no side agent named kilo-1 is up") && err.contains("up now: none"),
            "{}",
            err
        );
        assert!(
            stop(&dir, "", now)
                .unwrap_err()
                .contains("needs a side agent name")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stop_refuses_a_finished_run_and_a_busy_lane() {
        let dir = temp_dir("busy");
        let now = crate::util::now_ms();
        let job = job_file(&dir, "pong.md", "Reply pong\n");
        let runs = vec![SideRun {
            name: "kilo-1".into(),
            lane: "kilo".into(),
            cli: "kilo".into(),
            title: "Finished job".into(),
            state: "done".into(),
            exit: Some(0),
            started_ms: now - 5000,
            ended_ms: Some(now - 1000),
            ..Default::default()
        }];
        write_registry(&dir, &runs).unwrap();
        let err = stop(&dir, "kilo-1", now).unwrap_err();
        assert!(
            err.contains("is not up") && err.contains("already finished"),
            "{}",
            err
        );
        // A live run blocks its lane; start says so before doing anything.
        let live = temp_dir("busy-live");
        let pid = spawn_sleeper();
        write_registry(
            &live,
            &[SideRun {
                name: "kilo-7".into(),
                lane: "kilo".into(),
                cli: "kilo".into(),
                title: "Long job".into(),
                pid,
                state: "up".into(),
                started_ms: now - 1000,
                ..Default::default()
            }],
        )
        .unwrap();
        let err = start(&live, "kilo", &job, now).unwrap_err();
        assert!(
            err.contains("lane Kilo is busy: side agent kilo-7 is up"),
            "{}",
            err
        );
        assert!(err.contains("ctl agents stop kilo-7"), "{}", err);
        crate::platform::kill_pid(pid);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&live);
    }

    #[test]
    fn runner_records_exit_code_and_log() {
        let dir = temp_dir("runner");
        let now = crate::util::now_ms();
        let log = runs_dir(&dir).join("kilo-7.log");
        let spec = runs_dir(&dir).join("kilo-7.run.json");
        write_registry(
            &dir,
            &[SideRun {
                name: "kilo-7".into(),
                lane: "kilo".into(),
                cli: "kilo".into(),
                title: "Say hi".into(),
                pid: 0,
                log: log.to_string_lossy().to_string(),
                state: "up".into(),
                started_ms: now,
                ..Default::default()
            }],
        )
        .unwrap();
        #[cfg(windows)]
        let (program, args) = (
            "cmd",
            vec!["/C".to_string(), "echo hi && exit 3".to_string()],
        );
        #[cfg(not(windows))]
        let (program, args) = ("sh", vec!["-c".to_string(), "echo hi; exit 3".to_string()]);
        let spec_value = RunSpec {
            dir: dir.to_string_lossy().to_string(),
            name: "kilo-7".into(),
            program: program.into(),
            args,
            cwd: dir.to_string_lossy().to_string(),
            log: log.to_string_lossy().to_string(),
        };
        std::fs::create_dir_all(runs_dir(&dir)).unwrap();
        std::fs::write(&spec, serde_json::to_string(&spec_value).unwrap()).unwrap();
        assert_eq!(runner_main(&spec), 0);
        let runs = read_registry(&dir);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].state, "failed");
        assert_eq!(runs[0].exit, Some(3));
        assert!(runs[0].ended_ms.is_some());
        assert!(!spec.exists(), "spec is cleaned up after the run");
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(text.contains("# side agent kilo-7"), "{}", text);
        assert!(text.contains("hi"), "{}", text);
        assert!(text.contains("exit 3"), "{}", text);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
