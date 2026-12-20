//! Hosted, anonymous inference. No terminal, shell, user API key, or automatic tool calls.
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
};

pub(crate) mod builds;
pub const MODELS: [(&str, &str, &str); 9] = [
    ("Ultra", "Nemotron 3 Ultra", "18/18"),
    ("Super", "Nemotron 3.5 Super VL", "18/18"),
    ("Lightning", "Nemotron 3.5 Lightning", "17/18"),
    ("Nano", "Nemotron 3 Nano Omni", "17/18"),
    ("Qwen", "Qwen3-Coder-Next", "12/18"),
    ("Flint", "Recursive Flint 1.1", "Live"),
    ("Solar", "Solar Mini 4.5", "12/18"),
    ("Glyph", "Glyph Cluster", "16/18"),
    ("Liquid", "Liquid LFM 3", "Live"),
];
const RUNNER: &str = concat!(
    include_str!("../hosted/providers.mjs"),
    r#"
let raw='';
process.stdin.setEncoding('utf8');
for await (const chunk of process.stdin) raw+=chunk;
try{
 const {model,messages,max_tokens}=JSON.parse(raw);
 const content=await ask(model,messages,new AbortController().signal,()=>{},{maxTokens:max_tokens});
 process.stdout.write(JSON.stringify({content}));
}catch(e){process.stdout.write(JSON.stringify({error:e.message}));}
"#
);

/// Default response cap for Studio replies.
const MAX_TOKENS_CHAT: usize = 2048;
/// Response cap for the review pass of a reviewed reply.
const MAX_TOKENS_REVIEW: usize = 3072;
/// Studio context budget: newest turns kept, per-turn cap, total cap.
const MAX_HISTORY_TURNS: usize = 8;
const MAX_CHARS_PER_TURN: usize = 4000;
const MAX_TOTAL_CHARS: usize = 24000;
const TRIM_MARKER: &str = "…[trimmed]";

#[derive(Clone, Serialize, Deserialize)]
pub struct Turn {
    pub role: String,
    pub content: String,
    pub label: String,
}
fn open(home: &Path) -> Result<Connection, String> {
    std::fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let file = home.join("studio.sqlite3");
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&file)
            .map_err(|e| e.to_string())?;
    }
    let db = Connection::open(file).map_err(|e| e.to_string())?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS turns(id INTEGER PRIMARY KEY, project TEXT NOT NULL, label TEXT NOT NULL, role TEXT NOT NULL, content TEXT NOT NULL);CREATE INDEX IF NOT EXISTS turns_project ON turns(project,id)").map_err(|e|e.to_string())?;
    Ok(db)
}
fn record(home: &Path, project: &str, turn: &Turn) -> Result<(), String> {
    open(home)?
        .execute(
            "INSERT INTO turns(project,label,role,content) VALUES (?,?,?,?)",
            params![project, turn.label, turn.role, turn.content],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}
fn read(home: &Path, project: &str) -> Result<Vec<Turn>, String> {
    let db = open(home)?;
    let mut stmt = db
        .prepare("SELECT label,role,content FROM turns WHERE project=? ORDER BY id DESC LIMIT 60")
        .map_err(|e| e.to_string())?;
    let mut turns = stmt
        .query_map([project], |r| {
            Ok(Turn {
                label: r.get(0)?,
                role: r.get(1)?,
                content: r.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    turns.reverse();
    Ok(turns)
}
/// Pick the Node executable: standard install folders on Windows, the WSL
/// Windows path elsewhere when present, else `node` from PATH.
fn pick_node(is_windows: bool, exists: impl Fn(&str) -> bool) -> String {
    let candidates: &[&str] = if is_windows {
        &[
            r"C:\Program Files\nodejs\node.exe",
            r"C:\Program Files (x86)\nodejs\node.exe",
        ]
    } else {
        &["/mnt/c/Program Files/nodejs/node.exe"]
    };
    for c in candidates {
        if exists(c) {
            return (*c).to_string();
        }
    }
    "node".to_string()
}

fn node_command() -> String {
    pick_node(cfg!(windows), |p| Path::new(p).is_file())
}

fn clip_chars(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let marker_len = TRIM_MARKER.chars().count();
    if limit <= marker_len {
        return text.chars().take(limit).collect();
    }
    let mut out: String = text.chars().take(limit - marker_len).collect();
    out.push_str(TRIM_MARKER);
    out
}

/// Keep the newest Studio turns inside the context budget: at most
/// `max_turns` turns, each clipped to `max_chars_per_turn`, newest first while
/// the running total stays within `max_total_chars`. The newest (last user)
/// turn is always kept, clipped to the total budget when it is the only one
/// that fits. Returned in chronological order.
fn trim_history(
    history: &[Turn],
    max_turns: usize,
    max_chars_per_turn: usize,
    max_total_chars: usize,
) -> Vec<Turn> {
    if max_turns == 0 || history.is_empty() {
        return Vec::new();
    }
    let recent = &history[history.len().saturating_sub(max_turns)..];
    let mut kept: Vec<Turn> = Vec::new();
    let mut total = 0usize;
    for turn in recent.iter().rev() {
        let content = clip_chars(&turn.content, max_chars_per_turn);
        let len = content.chars().count();
        if total + len > max_total_chars {
            if kept.is_empty() {
                kept.push(Turn {
                    label: turn.label.clone(),
                    role: turn.role.clone(),
                    content: clip_chars(&content, max_total_chars),
                });
            }
            break;
        }
        total += len;
        kept.push(Turn {
            label: turn.label.clone(),
            role: turn.role.clone(),
            content,
        });
    }
    kept.reverse();
    kept
}

fn request(model: usize, history: &[Turn]) -> Result<String, String> {
    request_capped(model, history, MAX_TOKENS_CHAT)
}

fn request_capped(model: usize, history: &[Turn], max_tokens: usize) -> Result<String, String> {
    if model >= MODELS.len() {
        return Err("Unknown model".into());
    }
    let trimmed = trim_history(
        history,
        MAX_HISTORY_TURNS,
        MAX_CHARS_PER_TURN,
        MAX_TOTAL_CHARS,
    );
    let messages: Vec<_> = trimmed
        .iter()
        .map(|t| serde_json::json!({"role":t.role,"content":t.content}))
        .collect();
    let data = serde_json::to_vec(&serde_json::json!({
        "model": model,
        "messages": messages,
        "max_tokens": max_tokens
    }))
    .map_err(|e| e.to_string())?;
    let node = node_command();
    let mut child = Command::new(&node)
        .args(["--input-type=module", "-e", RUNNER])
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_USE_ENV_PROXY")
        .env_remove("NODE_TLS_REJECT_UNAUTHORIZED")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Node 22+ is required: {e}"))?;
    let sent = child.stdin.take().unwrap().write_all(&data);
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    sent.map_err(|e| e.to_string())?;
    let result: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| "Provider helper failed. Check Node 22+ and network access.")?;
    result["content"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| result["error"].as_str().unwrap_or("No reply").to_string())
}
fn review_model(index: usize) -> usize {
    if index == 0 { 1 } else { 0 }
}
pub fn cli(args: &[String]) -> i32 {
    let Some(i) = MODELS
        .iter()
        .position(|m| args.first().is_some_and(|a| a.eq_ignore_ascii_case(m.0)))
    else {
        eprintln!("Use buffdeck msg ask-free ultra|super|lightning|nano|qwen <text>");
        return 1;
    };
    let content = args[1..].join(" ");
    if content.trim().is_empty() {
        eprintln!("Missing prompt");
        return 1;
    }
    match request(
        i,
        &[Turn {
            label: "You".into(),
            role: "user".into(),
            content,
        }],
    ) {
        Ok(s) => {
            println!("{s}");
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}
#[derive(Default)]
pub struct Studio {
    pub night: bool,
    pub team: Option<[usize; 3]>,
    pub queued: usize,
    pub jobs: Vec<(i64, String, String)>,
    pub stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    pub model: usize,
    pub review: bool,
    pub project: String,
    pub turns: Vec<Turn>,
    pub status: String,
    pub busy: bool,
    pub follow: bool,
    rx: Option<mpsc::Receiver<Event>>,
}
enum Event {
    Team([usize; 3]),
    Reply(String, Turn),
    Progress(String),
    Done(String),
}
impl Studio {
    pub fn select(&mut self, path: String) {
        if path == self.project {
            return;
        }
        self.project = path;
        if !self.busy {
            self.team = None;
            self.status.clear();
        }
        self.refresh_queue();
        self.turns = read(&crate::config::buffdeck_home(), &self.project).unwrap_or_else(|e| {
            self.status = e;
            Vec::new()
        });
        self.follow = false;
    }
    pub fn submit(&mut self, text: String) -> Result<(), String> {
        if self.busy {
            return Err("Wait for the current reply.".into());
        }
        if text.trim().is_empty() {
            return Err("Enter a task first.".into());
        }
        if text.chars().count() > 16000 {
            return Err("Split requests over 16,000 characters.".into());
        }
        let home = crate::config::buffdeck_home();
        let project = self.project.clone();
        let user = Turn {
            role: "user".into(),
            label: "You".into(),
            content: text,
        };
        record(&home, &project, &user)?;
        let mut context = if self.follow {
            self.turns.iter().rev().take(4).cloned().collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        context.reverse();
        context.push(user.clone());
        self.turns.push(user);
        let model = self.model;
        self.team = None;
        let review = self.review;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.busy = true;
        self.status = format!("{} is working…", MODELS[model].1);
        std::thread::spawn(move || {
            let mut run = || -> Result<(), String> {
                for i in 0..if review { 2 } else { 1 } {
                    let idx = if i == 0 { model } else { review_model(model) };
                    let label = MODELS[idx].1;
                    if i == 1 {
                        let _ = tx.send(Event::Progress(format!("{label} is reviewing…")));
                        context.push(Turn{role:"user".into(),label:String::new(),content:"Review the draft for mistakes. Return a corrected, complete final answer to the original task.".into()});
                    }
                    let cap = if i == 1 {
                        MAX_TOKENS_REVIEW
                    } else {
                        MAX_TOKENS_CHAT
                    };
                    let reply = Turn {
                        label: format!("{}{}", label, if i == 1 { " · Review" } else { "" }),
                        role: "assistant".into(),
                        content: request_capped(idx, &context, cap)?,
                    };
                    let saved = record(&home, &project, &reply);
                    let _ = tx.send(Event::Reply(project.clone(), reply.clone()));
                    saved.map_err(|e| format!("Copy this reply. Save failed: {e}"))?;
                    context.push(reply);
                }
                Ok(())
            };
            let _ = tx.send(Event::Done(run().err().unwrap_or_default()));
        });
        Ok(())
    }
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.rx else { return false };
        match rx.try_recv() {
            Ok(Event::Reply(path, t)) => {
                if path == self.project {
                    self.turns.push(t)
                }
            }
            Ok(Event::Team(team)) => self.team = Some(team),
            Ok(Event::Progress(s)) => {
                self.status = s;
                self.refresh_queue();
            }
            Ok(Event::Done(s)) => {
                self.status = s;
                self.rx = None;
                self.stop = None;
                self.night = false;
                self.refresh_queue();
                self.busy = false
            }
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => {
                self.status = "Request stopped. Your prompt is saved.".into();
                self.rx = None;
                self.stop = None;
                self.night = false;
                self.refresh_queue();
                self.busy = false
            }
        }
        true
    }
    pub fn note(&mut self, text: String) {
        if self.busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.busy = true;
        self.status = "Sending through Lan Mouse…".into();
        std::thread::spawn(move || {
            let win = PathBuf::from("/mnt/c/Apps/Lan Mouse/lan-mouse.exe");
            let bin = if win.is_file() {
                win
            } else {
                PathBuf::from("lan-mouse")
            };
            let ok = Command::new(bin)
                .args(["note", "--", &text])
                .output()
                .is_ok_and(|o| o.status.success());
            let _ = tx.send(Event::Done(
                if ok {
                    "Note sent to linked PC."
                } else {
                    "Lan Mouse could not deliver the note."
                }
                .into(),
            ));
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_project_history() {
        let home = std::env::temp_dir().join(format!("bd-studio-{}", std::process::id()));
        let t = Turn {
            label: "You".into(),
            role: "user".into(),
            content: "first\nsecond".into(),
        };
        record(&home, "a", &t).unwrap();
        assert_eq!(read(&home, "a").unwrap()[0].content, t.content);
        assert!(read(&home, "b").unwrap().is_empty());
        std::fs::remove_dir_all(home).unwrap();
    }
    #[test]
    #[ignore = "live public inference, run with a temporary BUFFDECK_HOME"]
    fn live_review() {
        let home = crate::config::buffdeck_home();
        assert!(home.starts_with(std::env::temp_dir()) && !home.join("studio.sqlite3").exists());
        let mut s = Studio::default();
        s.select("proof".into());
        s.review = true;
        s.submit("Reply with only the number equal to 13 plus 8.".into())
            .unwrap();
        let start = std::time::Instant::now();
        while s.busy && start.elapsed().as_secs() < 330 {
            s.poll();
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(!s.busy && s.status.is_empty(), "{}", s.status);
        let history = read(&home, "proof").unwrap();
        assert_eq!(history.len(), 3);
        assert!(history[1].content.contains("21"));
        assert!(history[2].content.contains("21"));
        assert_ne!(history[1].label, history[2].label);
    }
    #[test]
    fn distinct_reviewer() {
        for i in 0..MODELS.len() {
            assert_ne!(review_model(i), i)
        }
    }

    fn turn(role: &str, content: &str) -> Turn {
        Turn {
            label: "L".into(),
            role: role.into(),
            content: content.into(),
        }
    }

    #[test]
    fn token_caps_are_cost_bounded() {
        assert_eq!(MAX_TOKENS_CHAT, 2048);
        assert_eq!(MAX_TOKENS_REVIEW, 3072);
        const { assert!(MAX_TOKENS_REVIEW <= 4096) };
        assert_eq!(MAX_HISTORY_TURNS, 8);
        assert_eq!(MAX_CHARS_PER_TURN, 4000);
        assert_eq!(MAX_TOTAL_CHARS, 24000);
    }

    #[test]
    fn trim_history_keeps_newest_turns_in_order() {
        let history: Vec<Turn> = (0..10)
            .map(|i| {
                turn(
                    if i % 2 == 0 { "user" } else { "assistant" },
                    &format!("m{i}"),
                )
            })
            .collect();
        let kept = trim_history(&history, 8, 4000, 24000);
        assert_eq!(kept.len(), 8);
        assert_eq!(kept.first().unwrap().content, "m2");
        assert_eq!(kept.last().unwrap().content, "m9");
        assert!(trim_history(&[], 8, 4000, 24000).is_empty());
        assert!(trim_history(&history, 0, 4000, 24000).is_empty());
    }

    #[test]
    fn trim_history_clips_each_turn_and_total_but_keeps_last_user() {
        let big = "x".repeat(5000);
        let kept = trim_history(&[turn("user", &big)], 8, 4000, 24000);
        assert_eq!(kept.len(), 1);
        let n = kept[0].content.chars().count();
        assert_eq!(n, 4000);
        assert!(kept[0].content.ends_with(TRIM_MARKER));

        // Four 4000-char turns do not fit 10,000 total: only the newest two stay.
        let history: Vec<Turn> = (0..4)
            .map(|i| turn("user", &format!("{i}{}", "y".repeat(3999))))
            .collect();
        let kept = trim_history(&history, 8, 4000, 10000);
        assert_eq!(kept.len(), 2);
        assert!(kept[0].content.starts_with('2'));
        assert!(kept[1].content.starts_with('3'));
        assert_eq!(
            kept.iter()
                .map(|t| t.content.chars().count())
                .sum::<usize>(),
            8000
        );

        // A single turn larger than the total budget is still kept, clipped to the budget.
        let kept = trim_history(&[turn("user", &"z".repeat(500))], 8, 400, 100);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].content.chars().count(), 100);
    }

    #[test]
    fn pick_node_prefers_standard_install_and_falls_back_to_path() {
        assert_eq!(
            pick_node(true, |p| p == r"C:\Program Files\nodejs\node.exe"),
            r"C:\Program Files\nodejs\node.exe"
        );
        assert_eq!(
            pick_node(true, |p| p == r"C:\Program Files (x86)\nodejs\node.exe"),
            r"C:\Program Files (x86)\nodejs\node.exe"
        );
        assert_eq!(pick_node(true, |_| false), "node");
        assert_eq!(pick_node(false, |_| false), "node");
        assert_eq!(
            pick_node(false, |p| p == "/mnt/c/Program Files/nodejs/node.exe"),
            "/mnt/c/Program Files/nodejs/node.exe"
        );
        assert!(!node_command().is_empty());
    }
}
