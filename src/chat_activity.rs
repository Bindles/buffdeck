//! Read-only live chat activity feed from the buffy-voice speaker.
//!
//! Reads `speaker.log` in the buffy-voice folder (newest lines first) plus the
//! state files `read.json`, `active_persona.json` and `speaker.pid`. It never
//! writes to that folder and makes no network or model calls.
//!
//! The folder is `BUFFY_VOICE_DIR` when set, else `<home>/Work/buffy-voice`.

use std::path::{Path, PathBuf};

/// Most rows the feed shows.
pub const MAX_ROWS: usize = 20;
/// How often the panel refreshes (milliseconds).
pub const REFRESH_MS: i64 = 12_000;
/// Spoken text shown per row, in characters.
pub const DETAIL_CHARS: usize = 72;

/// One line of the feed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActivityEvent {
    /// Time of day, `HH:MM:SS`.
    pub time: String,
    /// Project name, or `Buffy thread`.
    pub project: String,
    /// Chat title the event belongs to.
    pub chat: String,
    /// What happened, in a few words.
    pub what: String,
    /// Short extra text (spoken words, voice, reply count).
    pub detail: String,
}

/// The whole panel model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActivityFeed {
    /// Newest first, at most [`MAX_ROWS`].
    pub events: Vec<ActivityEvent>,
    /// One plain line: speaker state, read mode, voice.
    pub status: String,
    /// Folder the log came from.
    pub source: String,
    /// Shown when there are no rows.
    pub empty_line: String,
}

/// The buffy-voice folder.
pub fn voice_dir() -> PathBuf {
    if let Some(v) = std::env::var_os("BUFFY_VOICE_DIR")
        && !v.is_empty()
    {
        return PathBuf::from(v);
    }
    crate::config::home_dir().join("Work").join("buffy-voice")
}

fn read_text(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// First string value of `"key"` in a small JSON text.
pub fn json_str(text: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key);
    let at = text.find(&needle)?;
    let rest = &text[at + needle.len()..];
    let colon = rest.find(':')?;
    let rest = rest[colon + 1..].trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// Cut a text to `max` characters without breaking a word.
pub fn cut_words(text: &str, max: usize) -> String {
    let clean = crate::util::one_line(text, max + 1);
    if clean.chars().count() <= max {
        return clean;
    }
    let mut out = String::new();
    for word in clean.split(' ') {
        let next = if out.is_empty() {
            word.len()
        } else {
            out.len() + 1 + word.len()
        };
        if next > max {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if out.is_empty() {
        clean.chars().take(max).collect()
    } else {
        out
    }
}

/// Split a log line into (`HH:MM:SS`, rest). Lines without a full
/// `YYYY-MM-DD HH:MM:SS ` stamp return `None`.
fn split_stamp(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_end_matches('\r');
    let b = line.as_bytes();
    if b.len() < 20 {
        return None;
    }
    let ok = b[0..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..10].iter().all(u8::is_ascii_digit)
        && b[10] == b' '
        && b[11..13].iter().all(u8::is_ascii_digit)
        && b[13] == b':'
        && b[14..16].iter().all(u8::is_ascii_digit)
        && b[16] == b':'
        && b[17..19].iter().all(u8::is_ascii_digit)
        && b[19] == b' ';
    if !ok {
        return None;
    }
    Some((&line[11..19], line[20..].trim()))
}

/// Text between the first `'` and the next `'`.
fn quoted(text: &str) -> Option<(&str, &str)> {
    let start = text.find('\'')?;
    let after = &text[start + 1..];
    let end = after.find('\'')?;
    Some((&after[..end], &after[end + 1..]))
}

/// Project name for a chat title: `Buffy` is the Buffy thread, other titles
/// use the known project name when there is one.
pub fn project_for(chat: &str, projects: &[(String, String)]) -> String {
    if chat.is_empty() || chat.eq_ignore_ascii_case("Buffy") {
        return "Buffy thread".to_string();
    }
    for (title, project) in projects {
        if title.eq_ignore_ascii_case(chat) && !project.trim().is_empty() {
            return project.trim().to_string();
        }
    }
    "Freebuff chat".to_string()
}

/// Parse the speaker log (oldest first) into feed rows (newest first).
pub fn parse_events(log_text: &str, projects: &[(String, String)]) -> Vec<ActivityEvent> {
    let mut rows: Vec<ActivityEvent> = Vec::new();
    let mut chat_now = String::new();
    for line in log_text.lines() {
        let Some((time, rest)) = split_stamp(line) else {
            continue;
        };
        let mut event = ActivityEvent {
            time: time.to_string(),
            ..Default::default()
        };
        if let Some(r) = rest.strip_prefix("read: ") {
            if let Some(after) = r.strip_prefix("speak (") {
                if let Some((chat, text)) = after.split_once("): ") {
                    chat_now = chat.trim().to_string();
                    event.chat = chat_now.clone();
                    event.what = "reply read aloud".to_string();
                    event.detail = cut_words(text, DETAIL_CHARS);
                } else {
                    event.what = "speaker".to_string();
                    event.detail = cut_words(r, DETAIL_CHARS);
                }
            } else if let Some(voice) = r.strip_prefix("spoken via ") {
                event.chat = chat_now.clone();
                event.what = "line read aloud".to_string();
                event.detail = cut_words(voice, DETAIL_CHARS);
            } else if let Some(after) = r.strip_prefix("watching chat ") {
                if let Some((chat, tail)) = quoted(after) {
                    chat_now = chat.to_string();
                    event.chat = chat.to_string();
                    event.what = "chat opened".to_string();
                    let count = tail
                        .trim()
                        .trim_start_matches('(')
                        .trim_end_matches(')')
                        .trim()
                        .to_string();
                    event.detail = cut_words(&count, DETAIL_CHARS);
                } else {
                    event.what = "chat opened".to_string();
                }
            } else if r.contains("new replies pending") {
                event.chat = chat_now.clone();
                event.what = "new replies waiting".to_string();
                event.detail = cut_words(r, DETAIL_CHARS);
            } else if r.contains("not read (mode:") {
                if let Some((chat, _)) = r.split_once(" in ").and_then(|(_, t)| quoted(t)) {
                    event.chat = chat.to_string();
                } else {
                    event.chat = chat_now.clone();
                }
                event.what = "reply not read".to_string();
                event.detail = if let Some(at) = r.find("(mode:") {
                    r[at..].trim_end_matches(')').to_string()
                } else {
                    String::new()
                };
            } else if r.starts_with("dropped waiting line") {
                event.chat = chat_now.clone();
                event.what = "waiting line dropped".to_string();
                event.detail = cut_words(r, DETAIL_CHARS);
            } else {
                event.chat = chat_now.clone();
                event.what = "speaker".to_string();
                event.detail = cut_words(r, DETAIL_CHARS);
            }
        } else if let Some(tail) = rest.strip_prefix("speaker started") {
            event.what = "speaker started".to_string();
            event.detail = cut_words(tail.trim().trim_start_matches(';'), DETAIL_CHARS);
        } else if rest.starts_with("speaker stopped") {
            event.chat = chat_now.clone();
            event.what = "speaker stopped".to_string();
        } else if rest.starts_with("already running") {
            event.what = "speaker already running".to_string();
            event.detail = cut_words(rest, DETAIL_CHARS);
        } else {
            continue;
        }
        event.project = project_for(&event.chat, projects);
        if event.chat.is_empty() {
            event.chat = "-".to_string();
        }
        rows.push(event);
    }
    let skip = rows.len().saturating_sub(MAX_ROWS);
    rows.split_off(skip).into_iter().rev().collect()
}

/// Status line from the state files: speaker state, read mode, voice.
pub fn status_line(
    read_json: Option<&str>,
    persona_json: Option<&str>,
    pid: Option<u32>,
    running: bool,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    match (pid, running) {
        (Some(p), true) => parts.push(format!("SPEAKER RUNNING ({})", p)),
        (Some(p), false) => parts.push(format!("SPEAKER STOPPED ({})", p)),
        (None, _) => parts.push("SPEAKER NO PID".to_string()),
    }
    if let Some(read) = read_json {
        let mode = json_str(read, "mode").unwrap_or_else(|| "?".to_string());
        let len = json_str(read, "length").unwrap_or_default();
        let chat = json_str(read, "chat").unwrap_or_default();
        let mut m = format!("READ {}", mode);
        if !chat.trim().is_empty() {
            m.push_str(&format!(" '{}'", chat));
        }
        if !len.is_empty() {
            m.push_str(&format!("/{}", len));
        }
        parts.push(m);
    }
    if let Some(persona) = persona_json
        && let Some(active) = json_str(persona, "active")
    {
        parts.push(format!("VOICE {}", active));
    }
    parts.join(" · ")
}

/// Build the feed from file texts. Pure apart from the caller's reads.
pub fn build_feed(
    log_text: Option<&str>,
    read_json: Option<&str>,
    persona_json: Option<&str>,
    pid: Option<u32>,
    running: bool,
    projects: &[(String, String)],
    source: &str,
) -> ActivityFeed {
    let status = status_line(read_json, persona_json, pid, running);
    match log_text {
        None => ActivityFeed {
            events: Vec::new(),
            status,
            source: source.to_string(),
            empty_line: format!("No speaker log found at {}/speaker.log.", source),
        },
        Some(text) => {
            let events = parse_events(text, projects);
            let empty_line = if events.is_empty() {
                "The speaker log has no chat activity yet.".to_string()
            } else {
                String::new()
            };
            ActivityFeed {
                events,
                status,
                source: source.to_string(),
                empty_line,
            }
        }
    }
}

/// Known chat title -> project name pairs from the local Freebuff chats.
fn project_map() -> Vec<(String, String)> {
    crate::freebuff_queue::scan()
        .chats
        .into_iter()
        .filter(|c| !c.title.trim().is_empty() && !c.project.trim().is_empty())
        .map(|c| (c.title, c.project))
        .collect()
}

fn voice_stamp(dir: &Path) -> String {
    let mut out = String::new();
    for name in ["speaker.log", "read.json", "active_persona.json", "speaker.pid"] {
        let stamp = std::fs::metadata(dir.join(name))
            .ok()
            .and_then(|m| {
                let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
                Some((m.len(), t.as_secs(), t.subsec_nanos()))
            });
        out.push_str(&format!("{:?}|", stamp));
    }
    out
}

/// Read the buffy-voice folder and build the current feed. Unchanged files
/// return the previous feed without a Freebuff queue scan.
pub fn scan() -> ActivityFeed {
    let dir = voice_dir();
    let stamp = voice_stamp(&dir);
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<(String, ActivityFeed)>>> =
        std::sync::OnceLock::new();
    let cell = CACHE.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(g) = cell.lock()
        && let Some((at, feed)) = g.as_ref()
        && *at == stamp
    {
        return feed.clone();
    }
    let log = read_text(&dir.join("speaker.log"));
    let read = read_text(&dir.join("read.json"));
    let persona = read_text(&dir.join("active_persona.json"));
    let pid = read_text(&dir.join("speaker.pid")).and_then(|t| t.trim().parse::<u32>().ok());
    let running = pid.is_some_and(crate::instance::pid_running);
    let projects = project_map();
    let feed = build_feed(
        log.as_deref(),
        read.as_deref(),
        persona.as_deref(),
        pid,
        running,
        &projects,
        &dir.display().to_string(),
    );
    if let Ok(mut g) = cell.lock() {
        *g = Some((stamp, feed.clone()));
    }
    feed
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = concat!(
        "2026-12-22 18:01:54 speaker started (pid 29068); outbox repo; read aloud: Buffy thread\r\n",
        "2026-12-22 18:01:55 read: watching chat 'Buffy' (11 reply(ies) already there)\r\n",
        "2026-12-22 18:03:51 read: speak (Buffy): i need to figure out where ui will go\r\n",
        "2026-12-22 18:04:41 read: spoken via kokoro:alex:af_heart@0.95\r\n",
        ": watching chat 'Buffy' (7 reply(ies) already there)\r\n",
        "2026-12-22 18:25:09 read: speak (Buffy): actually scratch that\r\n",
        "2026-12-22 18:25:12 read: spoken via kokoro:alex:af_heart@0.95\r\n",
    );

    #[test]
    fn parses_speaker_log_newest_first() {
        let rows = parse_events(SAMPLE, &[]);
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0].time, "18:25:12");
        assert_eq!(rows[0].what, "line read aloud");
        assert_eq!(rows[0].chat, "Buffy");
        assert_eq!(rows[0].project, "Buffy thread");
        assert_eq!(rows[0].detail, "kokoro:alex:af_heart@0.95");
        assert_eq!(rows[1].what, "reply read aloud");
        assert_eq!(rows[1].detail, "actually scratch that");
        assert_eq!(rows[2].what, "line read aloud");
        assert_eq!(rows[2].time, "18:04:41");
        assert_eq!(rows[3].what, "reply read aloud");
        assert_eq!(rows[4].what, "chat opened");
        assert_eq!(rows[4].detail, "11 reply(ies) already there");
        assert_eq!(rows[5].what, "speaker started");
    }

    #[test]
    fn project_lookup_and_unknown_chat() {
        let map = vec![(
            "Fix rails merge blockers".to_string(),
            "rails-gems".to_string(),
        )];
        assert_eq!(project_for("Buffy", &map), "Buffy thread");
        assert_eq!(project_for("Fix rails merge blockers", &map), "rails-gems");
        assert_eq!(project_for("Some other chat", &map), "Freebuff chat");
        let log = "2026-12-22 10:00:00 read: watching chat 'Fix rails merge blockers' (0 reply(ies) already there)\n";
        let rows = parse_events(log, &map);
        assert_eq!(rows[0].project, "rails-gems");
        assert_eq!(rows[0].chat, "Fix rails merge blockers");
    }

    #[test]
    fn caps_rows_and_cuts_words() {
        let mut log = String::new();
        for i in 0..30 {
            log.push_str(&format!(
                "2026-12-22 10:00:{:02} read: speak (Buffy): line number {}\n",
                i % 60,
                i
            ));
        }
        let rows = parse_events(&log, &[]);
        assert_eq!(rows.len(), MAX_ROWS);
        assert_eq!(rows[0].detail, "line number 29");
        assert_eq!(cut_words("one two three four", 12), "one two");
        assert_eq!(cut_words("abc", 12), "abc");
    }

    #[test]
    fn status_line_reads_state_files() {
        let read = r#"{"mode": "buffy", "chat": "", "length": "short"}"#;
        let persona = r#"{"active": "alex"}"#;
        let s = status_line(Some(read), Some(persona), Some(12576), true);
        assert_eq!(s, "SPEAKER RUNNING (12576) · READ buffy/short · VOICE alex");
        let s = status_line(None, None, Some(7), false);
        assert_eq!(s, "SPEAKER STOPPED (7)");
    }

    #[test]
    fn missing_log_gives_empty_line() {
        let feed = build_feed(None, None, None, None, false, &[], "C:/x/buffy-voice");
        assert!(feed.events.is_empty());
        assert!(feed.empty_line.contains("speaker.log"));
        let feed = build_feed(Some(SAMPLE), None, None, Some(1), true, &[], "d");
        assert!(feed.empty_line.is_empty());
        assert_eq!(feed.events.len(), 6);
    }
}
