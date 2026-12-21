//! In-app, opt-in computer-use agent ("Use this PC" in WORKBENCH).
//!
//! Runs the native tool loop on a background thread with explicit permission
//! switches, a roster of verified free vision+tool models with fallback, larger
//! caps than the CLI default, and a STOP control. Everything is OFF by default:
//! `allow_computer` must be switched on for a run to start. While PC ACCESS
//! is on, the agent may click and type on vendor desktop app windows
//! (Freebuff Desktop, freecode Desktop); Freebuff CLI terminal tabs stay
//! human-started. Screenshots go only to vision-capable free models and are
//! kept by the existing tool-loop limits (newest 2, 2 MB attach cap).

use crate::toolcall::{self, AgentConfig, AgentOutcome, ToolContext, ToolLogEntry, ToolTransport};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// Steps for one in-app computer-use run (the CLI default stays 6).
pub const DEFAULT_MAX_STEPS: usize = 24;
/// Hard ceiling for one in-app run.
pub const MAX_STEPS_LIMIT: usize = 40;
/// Wall time cap for one in-app run (10 minutes).
pub const RUN_TIME_CAP_MS: i64 = 600_000;
/// Longest task text accepted by the panel.
pub const TASK_MAX_CHARS: usize = 8_000;

/// Events sent from the background run to the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PcEvent {
    /// The run started; `label` is the chosen model or the AUTO label.
    Started { label: String },
    /// One tool call finished (streamed live to the activity list).
    Tool(ToolLogEntry),
    /// The model gave a final answer.
    Done { final_text: String, steps: usize },
    /// The run failed with a readable error.
    Failed(String),
    /// The user pressed STOP; the run halted at the next check point.
    Stopped,
}

/// UI state and run control for the in-app computer-use agent.
pub struct PcAgent {
    /// PC ACCESS switch: screenshots, mouse and keyboard. OFF by default.
    pub allow_computer: bool,
    /// Write files inside the project folder. OFF by default.
    pub allow_write: bool,
    /// Run shell commands in the project folder. OFF by default.
    pub allow_shell: bool,
    /// `""` = AUTO (the helper picks the first verified free vision+tool model).
    pub model: String,
    /// Verified zero-price vision+tool model ids for the picker.
    pub models: Vec<String>,
    /// Why the last model-list refresh failed (empty when it worked).
    pub models_error: String,
    /// True while a background catalog lookup is running.
    pub models_busy: bool,
    /// Tool activity for the current (or last) run.
    pub log: Vec<ToolLogEntry>,
    /// Final answer text when the run finished.
    pub answer: String,
    /// Readable error when the run failed.
    pub error: String,
    /// idle | running | stopping… | done in N steps | stopped | error | ended
    pub status: String,
    /// Steps the finished run took.
    pub steps: usize,
    /// Start time of the current (or last) run (unix ms).
    pub started_ms: i64,
    /// True from START until Done, Failed, Stopped or a dropped channel.
    pub busy: bool,
    /// STOP flag for the running thread.
    pub stop: Option<Arc<AtomicBool>>,
    rx: Option<Receiver<PcEvent>>,
    models_rx: Option<Receiver<Result<Vec<String>, String>>>,
}

impl Default for PcAgent {
    fn default() -> Self {
        Self {
            allow_computer: false,
            allow_write: false,
            allow_shell: false,
            model: String::new(),
            models: Vec::new(),
            models_error: String::new(),
            models_busy: false,
            log: Vec::new(),
            answer: String::new(),
            error: String::new(),
            status: "idle".to_string(),
            steps: 0,
            started_ms: 0,
            busy: false,
            stop: None,
            rx: None,
            models_rx: None,
        }
    }
}

impl PcAgent {
    /// Short model label for the panel: AUTO or the chosen model id.
    pub fn model_label(&self) -> String {
        if self.model.trim().is_empty() {
            "AUTO · first free vision+tool".to_string()
        } else {
            self.model.clone()
        }
    }

    /// Cycle AUTO -> each listed model -> AUTO. Ignored while a run is busy.
    pub fn cycle_model(&mut self) {
        if self.busy {
            return;
        }
        if self.model.trim().is_empty() {
            if let Some(first) = self.models.first() {
                self.model = first.clone();
            }
        } else if let Some(pos) = self.models.iter().position(|m| m == &self.model) {
            self.model = self.models.get(pos + 1).cloned().unwrap_or_default();
        } else {
            self.model.clear();
        }
    }

    /// Fetch the verified free vision+tool models in the background (never
    /// blocks the UI thread). AUTO still works when this fails.
    pub fn refresh_models(&mut self) {
        if self.models_busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.models_rx = Some(rx);
        self.models_busy = true;
        std::thread::spawn(move || {
            let _ = tx.send(toolcall::list_free_vision_models());
        });
    }

    /// Ask the running agent to stop at the next check point.
    pub fn stop(&mut self) {
        if let Some(flag) = &self.stop {
            flag.store(true, Ordering::SeqCst);
            if self.busy {
                self.status = "stopping…".to_string();
            }
        }
    }

    /// Start one computer-use run. Refused unless PC ACCESS is on, the task is
    /// not empty, and the project folder exists.
    pub fn start(&mut self, task: &str, project: &str) -> Result<(), String> {
        if self.busy {
            return Err("Stop the current run first.".into());
        }
        if !self.allow_computer {
            return Err(
                "Turn on PC ACCESS first: the agent can see the screen and use the mouse and keyboard only while it is on."
                    .into(),
            );
        }
        let task = task.trim();
        if task.is_empty() {
            return Err("Enter a task first.".into());
        }
        if task.chars().count() > TASK_MAX_CHARS {
            return Err(format!("Split tasks over {} characters.", TASK_MAX_CHARS));
        }
        let dir = project.trim();
        if dir.is_empty() || !Path::new(dir).is_dir() {
            return Err("Select a project folder first.".into());
        }
        let cfg = AgentConfig {
            model: self.model.clone(),
            base_url: None,
            project: Path::new(dir).to_path_buf(),
            allow_write: self.allow_write,
            allow_shell: self.allow_shell,
            allow_computer: self.allow_computer,
            max_steps: DEFAULT_MAX_STEPS,
            max_output: toolcall::DEFAULT_MAX_OUTPUT,
            timeout_ms: toolcall::DEFAULT_TIMEOUT_MS,
        };
        let candidates = self.models.clone();
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = Some(stop.clone());
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.busy = true;
        self.log.clear();
        self.answer.clear();
        self.error.clear();
        self.steps = 0;
        self.started_ms = crate::util::now_ms();
        self.status = "running".to_string();
        let task = task.to_string();
        let label = self.model_label();
        std::thread::spawn(move || {
            let _ = tx.send(PcEvent::Started { label });
            match run_controlled(&cfg, &task, candidates, stop, &tx) {
                Ok(outcome) => {
                    let _ = tx.send(PcEvent::Done {
                        final_text: outcome.final_text,
                        steps: outcome.steps,
                    });
                }
                Err(e) if e.starts_with("Stopped by user") => {
                    let _ = tx.send(PcEvent::Stopped);
                }
                Err(e) => {
                    let _ = tx.send(PcEvent::Failed(e));
                }
            }
        });
        Ok(())
    }

    /// Drain background events. Returns true when the visible state changed.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        if let Some(rx) = &self.models_rx {
            match rx.try_recv() {
                Ok(Ok(ids)) => {
                    if !self.model.is_empty() && !ids.iter().any(|m| m == &self.model) {
                        self.model.clear();
                    }
                    self.models = ids;
                    self.models_error.clear();
                    self.models_busy = false;
                    self.models_rx = None;
                    changed = true;
                }
                Ok(Err(e)) => {
                    self.models_error = e;
                    self.models_busy = false;
                    self.models_rx = None;
                    changed = true;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.models_error = "Model list stopped.".to_string();
                    self.models_busy = false;
                    self.models_rx = None;
                    changed = true;
                }
            }
        }
        let mut finished = false;
        if let Some(rx) = &self.rx {
            loop {
                match rx.try_recv() {
                    Ok(PcEvent::Started { label }) => {
                        self.status = format!("running · {label}");
                        changed = true;
                    }
                    Ok(PcEvent::Tool(entry)) => {
                        self.log.push(entry);
                        changed = true;
                    }
                    Ok(PcEvent::Done { final_text, steps }) => {
                        self.answer = final_text;
                        self.steps = steps;
                        self.busy = false;
                        self.stop = None;
                        self.status = format!("done in {steps} steps");
                        finished = true;
                        changed = true;
                        break;
                    }
                    Ok(PcEvent::Failed(e)) => {
                        self.error = e;
                        self.busy = false;
                        self.stop = None;
                        self.status = "error".to_string();
                        finished = true;
                        changed = true;
                        break;
                    }
                    Ok(PcEvent::Stopped) => {
                        self.busy = false;
                        self.stop = None;
                        self.status = "stopped".to_string();
                        finished = true;
                        changed = true;
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        if self.busy {
                            self.busy = false;
                            self.status = "ended".to_string();
                        }
                        self.stop = None;
                        finished = true;
                        changed = true;
                        break;
                    }
                }
            }
        }
        if finished {
            self.rx = None;
        }
        changed
    }
}

fn build_ctx(cfg: &AgentConfig) -> Result<ToolContext, String> {
    let project = std::fs::canonicalize(&cfg.project).map_err(|e| {
        format!(
            "project folder '{}' is not accessible: {e}",
            cfg.project.display()
        )
    })?;
    let project = crate::platform::strip_win_prefix(project);
    let mut ctx = ToolContext::new(project);
    ctx.allow_write = cfg.allow_write;
    ctx.allow_shell = cfg.allow_shell;
    ctx.allow_computer = cfg.allow_computer;
    ctx.max_output = if cfg.max_output == 0 {
        toolcall::DEFAULT_MAX_OUTPUT
    } else {
        cfg.max_output
    };
    ctx.timeout_ms = if cfg.timeout_ms == 0 {
        toolcall::DEFAULT_TIMEOUT_MS
    } else {
        cfg.timeout_ms
    };
    Ok(ctx)
}

/// Controlled loop wrapper: STOP flag and wall deadline are checked before
/// every model call and every tool call. Split out so tests can inject a fake
/// transport (no network, no real input).
fn run_with_transport(
    ctx: &ToolContext,
    task: &str,
    max_steps: usize,
    stop: &AtomicBool,
    deadline_ms: i64,
    transport: &mut ToolTransport<'_>,
    on_log: &mut dyn FnMut(&ToolLogEntry),
) -> Result<AgentOutcome, String> {
    let mut should_stop = || -> Option<String> {
        if stop.load(Ordering::SeqCst) {
            return Some("Stopped by user.".to_string());
        }
        if crate::util::now_ms() >= deadline_ms {
            return Some(format!(
                "Time cap reached: this run stops after {} minutes.",
                RUN_TIME_CAP_MS / 60_000
            ));
        }
        None
    };
    toolcall::run_loop_with(
        transport,
        ctx,
        task,
        max_steps.clamp(1, MAX_STEPS_LIMIT),
        &mut should_stop,
        on_log,
    )
}

/// Run one task with the real Node transport: free vision+tool models only,
/// with fallback across the candidate list on a failed call.
fn run_controlled(
    cfg: &AgentConfig,
    task: &str,
    candidates: Vec<String>,
    stop: Arc<AtomicBool>,
    tx: &mpsc::Sender<PcEvent>,
) -> Result<AgentOutcome, String> {
    let ctx = build_ctx(cfg)?;
    let deadline = crate::util::now_ms().saturating_add(RUN_TIME_CAP_MS);
    let mut transport = toolcall::node_transport_candidates(
        cfg.model.clone(),
        candidates,
        cfg.base_url.clone(),
        cfg.allow_computer,
    );
    let mut on_log = |entry: &ToolLogEntry| {
        let _ = tx.send(PcEvent::Tool(entry.clone()));
    };
    run_with_transport(
        &ctx,
        task,
        cfg.max_steps,
        stop.as_ref(),
        deadline,
        &mut transport,
        &mut on_log,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    struct TempDir {
        dir: std::path::PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "bd-usepc-{}-{}-{}",
                tag,
                std::process::id(),
                crate::util::now_ms()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("sub")).unwrap();
            std::fs::write(dir.join("a.txt"), "hello\nworld\n").unwrap();
            Self { dir }
        }
        fn ctx(&self) -> ToolContext {
            let mut ctx = ToolContext::new(&self.dir);
            ctx.shots_dir = self.dir.join("shots");
            ctx
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn response_with_call(id: &str, name: &str, args: Value) -> Value {
        json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{
                        "id": id,
                        "type": "function",
                        "function": {"name": name, "arguments": args.to_string()}
                    }]
                }
            }]
        })
    }

    fn response_text(text: &str) -> Value {
        json!({"choices": [{"message": {"role": "assistant", "content": text}}]})
    }

    fn entry(step: usize, tool: &str) -> ToolLogEntry {
        ToolLogEntry {
            step,
            tool: tool.to_string(),
            ok: true,
            preview: "ok".to_string(),
        }
    }

    #[test]
    fn defaults_are_off_and_caps_are_larger_than_cli() {
        let a = PcAgent::default();
        assert!(!a.allow_computer);
        assert!(!a.allow_write);
        assert!(!a.allow_shell);
        assert!(!a.busy);
        assert!(a.model.is_empty());
        assert!(a.models.is_empty());
        assert_eq!(a.status, "idle");
        assert_eq!(DEFAULT_MAX_STEPS, 24);
        assert_eq!(MAX_STEPS_LIMIT, 40);
        assert_eq!(RUN_TIME_CAP_MS, 600_000);
    }

    #[test]
    fn start_requires_computer_access_task_and_folder() {
        let p = TempDir::new("start");
        let mut a = PcAgent::default();
        let err = a
            .start("do something", p.dir.to_str().unwrap())
            .unwrap_err();
        assert!(err.contains("PC ACCESS"), "{err}");
        assert!(!a.busy);
        a.allow_computer = true;
        let err = a.start("   ", p.dir.to_str().unwrap()).unwrap_err();
        assert!(err.contains("Enter a task"), "{err}");
        let err = a.start("x", "").unwrap_err();
        assert!(err.contains("project folder"), "{err}");
        let err = a
            .start("x", p.dir.join("missing").to_str().unwrap())
            .unwrap_err();
        assert!(err.contains("project folder"), "{err}");
        let err = a
            .start(&"x".repeat(TASK_MAX_CHARS + 1), p.dir.to_str().unwrap())
            .unwrap_err();
        assert!(err.contains("characters"), "{err}");
        assert!(!a.busy);
        // A write/shell flag alone never unlocks computer use.
        let mut b = PcAgent {
            allow_write: true,
            allow_shell: true,
            ..Default::default()
        };
        assert!(b.start("x", p.dir.to_str().unwrap()).is_err());
    }

    #[test]
    fn stop_flag_before_work_and_time_cap_stop_everything() {
        let p = TempDir::new("stop");
        let ctx = p.ctx();
        let mut calls = 0;

        // STOP already set: the model is never called.
        let stop = AtomicBool::new(true);
        let mut transport = |_m: &[Value], _t: &[toolcall::ToolSpec]| -> Result<Value, String> {
            calls += 1;
            Ok(response_text("no"))
        };
        let err = run_with_transport(
            &ctx,
            "x",
            5,
            &stop,
            crate::util::now_ms() + 60_000,
            &mut transport,
            &mut |_| {},
        )
        .unwrap_err();
        assert_eq!(err, "Stopped by user.");
        assert_eq!(calls, 0);

        // Time cap already reached: the model is never called.
        let stop = AtomicBool::new(false);
        let mut timed = |_m: &[Value], _t: &[toolcall::ToolSpec]| -> Result<Value, String> {
            calls += 1;
            Ok(response_text("no"))
        };
        let err = run_with_transport(
            &ctx,
            "x",
            5,
            &stop,
            crate::util::now_ms().saturating_sub(1),
            &mut timed,
            &mut |_| {},
        )
        .unwrap_err();
        assert!(err.contains("Time cap reached"), "{err}");
        assert_eq!(calls, 0);
    }

    #[test]
    fn stop_after_first_tool_halts_before_next_model_call() {
        let p = TempDir::new("midstop");
        let ctx = p.ctx();
        let mut runs = 0;
        let mut transport = |_m: &[Value], _t: &[toolcall::ToolSpec]| -> Result<Value, String> {
            runs += 1;
            Ok(response_with_call("call_1", "list_dir", json!({})))
        };
        let stop = AtomicBool::new(false);
        let seen = std::cell::Cell::new(0usize);
        let err = run_with_transport(
            &ctx,
            "list files",
            5,
            &stop,
            crate::util::now_ms() + 60_000,
            &mut transport,
            &mut |e| {
                assert_eq!(e.tool, "list_dir");
                seen.set(seen.get() + 1);
                stop.store(true, Ordering::SeqCst);
            },
        )
        .unwrap_err();
        assert_eq!(err, "Stopped by user.");
        assert_eq!(runs, 1);
        assert_eq!(seen.get(), 1);
    }

    #[test]
    fn successful_run_streams_log_and_returns_answer() {
        let p = TempDir::new("ok");
        let ctx = p.ctx();
        let mut calls = 0;
        let mut transport = |_m: &[Value], _t: &[toolcall::ToolSpec]| -> Result<Value, String> {
            calls += 1;
            if calls == 1 {
                Ok(response_with_call(
                    "call_1",
                    "read_file",
                    json!({"path": "a.txt"}),
                ))
            } else {
                Ok(response_text("All done."))
            }
        };
        let stop = AtomicBool::new(false);
        let mut streamed: Vec<ToolLogEntry> = Vec::new();
        let out = run_with_transport(
            &ctx,
            "read a.txt",
            5,
            &stop,
            crate::util::now_ms() + 60_000,
            &mut transport,
            &mut |e| streamed.push(e.clone()),
        )
        .unwrap();
        assert_eq!(out.final_text, "All done.");
        assert_eq!(out.steps, 2);
        assert_eq!(streamed.len(), 1);
        assert_eq!(streamed[0].tool, "read_file");
        assert_eq!(streamed[0].step, 1);
        assert!(
            streamed[0].preview.contains("1: hello"),
            "{:?}",
            streamed[0]
        );
        assert_eq!(out.tool_log, streamed);
    }

    #[test]
    fn poll_applies_started_tool_done_failed_and_stopped_events() {
        // Done path: Started + Tool + Done.
        let mut a = PcAgent::default();
        let (tx, rx) = mpsc::channel();
        a.rx = Some(rx);
        a.busy = true;
        a.stop = Some(Arc::new(AtomicBool::new(false)));
        tx.send(PcEvent::Started {
            label: "AUTO".into(),
        })
        .unwrap();
        tx.send(PcEvent::Tool(entry(1, "computer_screenshot")))
            .unwrap();
        tx.send(PcEvent::Done {
            final_text: "finished".into(),
            steps: 3,
        })
        .unwrap();
        assert!(a.poll());
        assert!(!a.busy);
        assert!(a.rx.is_none());
        assert!(a.stop.is_none());
        assert_eq!(a.answer, "finished");
        assert_eq!(a.steps, 3);
        assert_eq!(a.log.len(), 1);
        assert_eq!(a.log[0].tool, "computer_screenshot");
        assert_eq!(a.status, "done in 3 steps");
        assert!(a.error.is_empty());

        // Failed path.
        let mut b = PcAgent::default();
        let (tx, rx) = mpsc::channel();
        b.rx = Some(rx);
        b.busy = true;
        tx.send(PcEvent::Failed("network down".into())).unwrap();
        assert!(b.poll());
        assert!(!b.busy);
        assert_eq!(b.error, "network down");
        assert_eq!(b.status, "error");

        // Stopped path.
        let mut c = PcAgent::default();
        let (tx, rx) = mpsc::channel();
        c.rx = Some(rx);
        c.busy = true;
        c.stop = Some(Arc::new(AtomicBool::new(false)));
        tx.send(PcEvent::Stopped).unwrap();
        assert!(c.poll());
        assert!(!c.busy);
        assert_eq!(c.status, "stopped");
        assert!(c.stop.is_none());

        // A dropped channel while busy ends the run instead of hanging.
        let mut d = PcAgent::default();
        let (tx, rx) = mpsc::channel::<PcEvent>();
        d.rx = Some(rx);
        d.busy = true;
        drop(tx);
        assert!(d.poll());
        assert!(!d.busy);
        assert_eq!(d.status, "ended");
        assert!(!d.poll());
    }

    #[test]
    fn stop_sets_flag_and_cycle_model_rotates_auto_and_candidates() {
        let mut a = PcAgent {
            models: vec!["one:free".into(), "two:free".into()],
            ..Default::default()
        };
        assert!(a.model_label().starts_with("AUTO"));
        a.cycle_model();
        assert_eq!(a.model, "one:free");
        a.cycle_model();
        assert_eq!(a.model, "two:free");
        a.cycle_model();
        assert!(a.model.is_empty());
        assert!(a.model_label().starts_with("AUTO"));
        let flag = Arc::new(AtomicBool::new(false));
        a.stop = Some(flag.clone());
        a.busy = true;
        a.stop();
        assert!(flag.load(Ordering::SeqCst));
        assert_eq!(a.status, "stopping…");
        a.busy = false;
        a.status = "idle".into();
        a.stop();
        assert_eq!(a.status, "idle");
    }

    #[test]
    fn poll_collects_model_list_and_clears_a_removed_choice() {
        let mut a = PcAgent {
            model: "gone:free".into(),
            ..Default::default()
        };
        let (tx, rx) = mpsc::channel();
        a.models_rx = Some(rx);
        a.models_busy = true;
        tx.send(Ok(vec!["new:free".into()])).unwrap();
        assert!(a.poll());
        assert_eq!(a.models, vec!["new:free".to_string()]);
        assert!(a.model.is_empty());
        assert!(!a.models_busy);
        assert!(a.models_error.is_empty());

        let (tx, rx) = mpsc::channel();
        a.models_rx = Some(rx);
        a.models_busy = true;
        tx.send(Err("offline".into())).unwrap();
        assert!(a.poll());
        assert_eq!(a.models_error, "offline");
        assert!(!a.models_busy);
        // The previous list is kept on error so the picker still works.
        assert_eq!(a.models, vec!["new:free".to_string()]);
    }
}
