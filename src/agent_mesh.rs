//! Provider-neutral agent mesh: a tiny, zero-cost messaging layer on top of
//! the shared bus.
//!
//! Why this design:
//! - **Simple**: every agent has one short alias (`freebuff`, `desktop`,
//!   `opencode`, `kilo`, `antigravity`, `luna`, `local`). To send a note an
//!   agent runs `buffdeck-msg mesh send kilo "migration done"`, or
//!   `mesh send all "status?"`. To read: `buffdeck-msg mesh inbox`. To wait:
//!   `buffdeck-msg mesh wait`. No session ids, ports, or chat tabs.
//! - **Cost-effective**: posting, reading, and waiting are local file
//!   operations on the shared bus. Nothing starts a chat, types a prompt, or
//!   calls an LLM. Zero tokens for plumbing.
//! - **Efficient / fast**: one append-only event log; `wait` polls cheaply and
//!   returns as soon as an event appears. No queues to drain, no broker.
//! - **Modern**: each provider gets a stable identity from its 8-slot map;
//!   the same protocol works for every provider on this PC. With BuffDeck
//!   running, notes sync to paired PCs through the signed bus; without the app,
//!   notes stay local on the shared bus.
//! - **No ban risk**: passive notes only. Freebuff agents can read and write
//!   notes during a human-started session, but the mesh never injects a prompt
//!   into Freebuff, never signs in, and never runs automation.
//!
//! Directed notes use bus topic `agent.<to>`; broadcasts use `agent.all`.
//! A per-agent cursor in `<buffdeck-home>/mesh-cursor-<alias>.json` lets
//! `inbox` show only new messages without the agent tracking sequence numbers.

use crate::bus::{self, BusEvent};
use crate::providers::ProviderId;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Longest mesh text (same as bus text).
pub const MAX_MESH_TEXT: usize = bus::MAX_BUS_TEXT;
/// Default and maximum `mesh wait` timeout in seconds.
pub const DEFAULT_WAIT_SECS: u64 = 60;
pub const MAX_WAIT_SECS: u64 = 900;

pub fn topic_for(to: &str) -> Result<String, String> {
    let to = canonical_recipient(to)?;
    if to == "all" {
        Ok("agent.all".into())
    } else {
        Ok(format!("agent.{}", to))
    }
}

/// A recipient alias: one of the 8 provider aliases (Reserved excluded) or
/// `all`. `desktop` is read-only: it can post, but BuffDeck never sends work
/// to it, so addressing it is refused with a clear message.
pub fn canonical_recipient(raw: &str) -> Result<String, String> {
    let a = raw.trim().to_ascii_lowercase();
    if a == "all" || a == "*" || a == "everyone" {
        return Ok("all".into());
    }
    let Some(p) = ProviderId::from_alias(&a) else {
        return Err(format!(
            "unknown agent '{}' (use freebuff, opencode, kilo, antigravity, luna, local, desktop, or all)",
            raw.trim()
        ));
    };
    if p == ProviderId::Reserved {
        return Err("the reserved slot is not an active agent".into());
    }
    if p == ProviderId::FreebuffDesktop {
        return Err("desktop is a read-only monitor and does not receive agent notes".into());
    }
    Ok(p.alias().to_string())
}

/// A sender alias. `user` is allowed for human-driven CLI calls; otherwise it
/// must be a canonical provider alias (Reserved and `all` excluded).
pub fn clean_sender(raw: &str) -> Result<String, String> {
    let a = raw.trim().to_ascii_lowercase();
    if a.is_empty() || a == "user" {
        return Ok("user".into());
    }
    let Some(p) = ProviderId::from_alias(&a) else {
        return Err(format!("unknown sender alias '{}'", raw.trim()));
    };
    if matches!(p, ProviderId::Reserved | ProviderId::FreebuffDesktop) {
        return Err("that slot cannot be an agent-mesh sender".into());
    }
    Ok(p.alias().to_string())
}

/// The sending agent's alias from `BUFFDECK_AGENT` (set by BuffDeck for
/// provider tabs and by the PTY layer). `None` for a plain shell/user.
pub fn agent_from_env() -> Option<String> {
    let raw = std::env::var("BUFFDECK_AGENT").ok()?;
    clean_sender(&raw).ok()
}

/// Parse the trailing alias from a bus sender label such as `PC/kilo`.
pub fn alias_from_label(label: &str) -> String {
    label
        .trim()
        .rsplit('/')
        .next()
        .unwrap_or(label)
        .to_ascii_lowercase()
}

fn local_pc_name() -> String {
    let name = crate::config::load_settings().machine_name;
    let name = name.trim();
    if name.is_empty() {
        crate::config::hostname()
    } else {
        name.to_string()
    }
}

/// Strip secrets and control characters from a note, trim it, and enforce the
/// bus limit. Empty notes are refused.
pub fn clean_text(text: &str) -> Result<String, String> {
    let cleaned = crate::control::collapse_text(&crate::control::redact_secrets(text));
    let text = crate::control::truncate_chars(&cleaned, MAX_MESH_TEXT);
    if text.trim().is_empty() {
        return Err("empty mesh message".into());
    }
    Ok(text)
}

/// Append a directed note (topic `agent.<to>`) or broadcast (`agent.all`) to
/// the shared bus. Zero tokens, no prompt injection, no session start.
pub fn send(from: &str, to: &str, text: &str, now: i64) -> Result<BusEvent, String> {
    let from = clean_sender(from)?;
    let to = canonical_recipient(to)?;
    let text = clean_text(text)?;
    let topic = topic_for(&to)?;
    let label = format!("{}/{}", local_pc_name(), from);
    bus::append("", &topic, &label, &text, now)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeshMessage {
    pub seq: u64,
    pub topic: String,
    pub from: String,
    pub from_alias: String,
    pub broadcast: bool,
    pub text: String,
    pub at: i64,
}

fn event_to_message(ev: BusEvent) -> Option<MeshMessage> {
    let topic = ev.topic.as_str();
    let broadcast = topic == "agent.all";
    let direct = topic.strip_prefix("agent.").is_some_and(|t| !t.is_empty());
    if !broadcast && !direct {
        return None;
    }
    let from_alias = alias_from_label(&ev.from);
    Some(MeshMessage {
        seq: ev.seq,
        topic: ev.topic.clone(),
        from: ev.from.clone(),
        from_alias,
        broadcast,
        text: ev.text,
        at: ev.at,
    })
}

/// True when `from_label` is a post from this PC under `alias` (legacy labels
/// without a PC prefix count as local). Other PCs may use the same alias.
fn is_own_post(from_label: &str, alias: &str, local_pc: &str) -> bool {
    let from = from_label.trim();
    match from.rsplit_once('/') {
        Some((pc, tail)) => {
            tail.eq_ignore_ascii_case(alias)
                && !pc.trim().is_empty()
                && pc.trim().eq_ignore_ascii_case(local_pc.trim())
        }
        None => from.eq_ignore_ascii_case(alias),
    }
}

/// Messages addressed to `alias` plus broadcasts, after `since`, excluding
/// only this PC's own posts (a receiver never sees its own notes in the
/// inbox). Remote notes with the same alias from another PC are included.
pub fn messages_for(alias: &str, since: u64) -> Vec<MeshMessage> {
    let Ok(alias) = canonical_recipient(alias) else {
        return Vec::new();
    };
    if alias == "all" {
        return Vec::new();
    }
    let direct_topic = format!("agent.{}", alias);
    let local_pc = local_pc_name();
    let mut out = Vec::new();
    for ev in bus::read(None, since, 0) {
        let Some(m) = event_to_message(ev) else {
            continue;
        };
        // Only this PC's own posts are hidden. A note from another PC that
        // uses the same alias (for example PC-B/freebuff) is a real incoming
        // note for PC-A/freebuff and must stay visible.
        if is_own_post(&m.from, &alias, &local_pc) {
            continue;
        }
        if m.broadcast || m.topic == direct_topic {
            out.push(m);
        }
    }
    out
}

fn cursor_path(alias: &str) -> PathBuf {
    crate::config::buffdeck_home().join(format!("mesh-cursor-{}.json", alias))
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Cursor {
    #[serde(default)]
    seq: u64,
}

pub fn read_cursor(alias: &str) -> u64 {
    let Ok(a) = canonical_recipient(alias) else {
        return 0;
    };
    let p = cursor_path(&a);
    fs::read_to_string(p)
        .ok()
        .and_then(|raw| serde_json::from_str::<Cursor>(&raw).ok())
        .map(|c| c.seq)
        .unwrap_or(0)
}

/// Save the cursor. It only moves forward, so a stale call cannot replay reads.
pub fn save_cursor(alias: &str, seq: u64) -> Result<(), String> {
    let a = canonical_recipient(alias)?;
    if a == "all" {
        return Err("all is not an inbox".into());
    }
    let prev = read_cursor(&a);
    let seq = seq.max(prev);
    let p = cursor_path(&a);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = p.with_extension(format!("json.tmp.{}", std::process::id()));
    fs::write(
        &tmp,
        serde_json::to_string(&Cursor { seq }).unwrap_or_default(),
    )
    .map_err(|e| e.to_string())?;
    fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

/// New messages for `alias` since its saved cursor. With `peek`, the cursor
/// does not move. Returns (messages, new cursor).
pub fn inbox(alias: &str, peek: bool) -> Result<(Vec<MeshMessage>, u64), String> {
    let a = canonical_recipient(alias)?;
    if a == "all" {
        return Err("all is a broadcast target, not an inbox".into());
    }
    let since = read_cursor(&a);
    let msgs = messages_for(&a, since);
    let mut head = since;
    // Advance only over relevant traffic, so unrelated bus topics do not move
    // a cursor past a note that arrives while we read.
    if let Some(last) = msgs.last() {
        head = last.seq;
    }
    if !peek && head > since {
        save_cursor(&a, head)?;
    }
    Ok((msgs, head))
}

/// Count the unread notes for `alias` (direct notes and broadcasts after its
/// saved cursor) without moving the cursor. Unknown or read-only aliases and
/// a missing bus count as 0. Never injects a prompt or creates the cursor file.
pub fn unread_count(alias: &str) -> usize {
    inbox(alias, true).map(|(msgs, _)| msgs.len()).unwrap_or(0)
}

/// Block until a new note for `alias` arrives or `timeout_ms` passes.
pub fn wait(alias: &str, timeout_ms: u64) -> Result<(Vec<MeshMessage>, u64), String> {
    let a = canonical_recipient(alias)?;
    if a == "all" {
        return Err("all is a broadcast target, not an inbox".into());
    }
    let since = read_cursor(&a);
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms);
    loop {
        let msgs = messages_for(&a, since);
        if !msgs.is_empty() {
            let head = msgs.last().map(|m| m.seq).unwrap_or(since);
            save_cursor(&a, head)?;
            return Ok((msgs, head));
        }
        if std::time::Instant::now() >= deadline {
            return Ok((Vec::new(), since));
        }
        std::thread::sleep(std::time::Duration::from_millis(120));
    }
}

/// The 8-slot roster as shown by `buffdeck-msg mesh list`.
pub fn roster() -> Vec<(&'static str, &'static str, bool)> {
    ProviderId::ALL
        .iter()
        .map(|p| {
            let note = match p {
                ProviderId::FreebuffCli => "human-started CLI (no auto-send)",
                ProviderId::FreebuffDesktop => "read-only monitor",
                ProviderId::OpenCode => "support · OpenCode CLI",
                ProviderId::Kilo => "heavy · Kilo CLI",
                ProviderId::Antigravity => "heavy · Antigravity CLI",
                ProviderId::JunieLite => "support · Junie Lite (GPT-6 Luna)",
                ProviderId::LocalByok => "local/BYOK command",
                ProviderId::Reserved => "off until a verified provider is added",
            };
            (p.alias(), note, *p != ProviderId::Reserved)
        })
        .collect()
}

/// One-line human summary of a mesh note (no secrets; already redacted).
pub fn format_message(m: &MeshMessage) -> String {
    let scope = if m.broadcast { "broadcast" } else { "direct" };
    format!(
        "#{} [{}] {} ({}): {}",
        m.seq, scope, m.from_alias, m.from, m.text
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TEST_ENV_LOCK;
    use std::sync::Mutex;

    // Mesh tests mutate BUFFDECK_HOME and share one bus file; serialize them.
    static MESH_LOCK: Mutex<()> = Mutex::new(());

    fn with_mesh_home<T>(tag: &str, f: impl FnOnce() -> T) -> T {
        let _g = MESH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _env = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev = std::env::var_os("BUFFDECK_HOME");
        let home = std::env::temp_dir().join(format!(
            "bd_mesh_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let out = f();
        match prev {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
        }
        let _ = fs::remove_dir_all(&home);
        out
    }

    #[test]
    fn aliases_and_topics_are_simple_and_safe() {
        assert_eq!(canonical_recipient("Kilo").unwrap(), "kilo");
        assert_eq!(canonical_recipient("luna").unwrap(), "luna");
        assert_eq!(canonical_recipient("all").unwrap(), "all");
        assert_eq!(topic_for("opencode").unwrap(), "agent.opencode");
        assert_eq!(topic_for("everyone").unwrap(), "agent.all");
        assert!(canonical_recipient("desktop").is_err());
        assert!(canonical_recipient("reserved").is_err());
        assert!(canonical_recipient("freebuff;rm").is_err());
        assert_eq!(clean_sender("kilo").unwrap(), "kilo");
        assert_eq!(clean_sender("").unwrap(), "user");
        assert!(clean_sender("desktop").is_err());
        assert!(clean_sender("all").is_err());
        assert!(clean_text("  ").is_err());
        let long = "x".repeat(MAX_MESH_TEXT + 100);
        assert_eq!(clean_text(&long).unwrap().chars().count(), MAX_MESH_TEXT);
    }

    #[test]
    fn directed_and_broadcast_notes_reach_the_right_inboxes_without_replay() {
        with_mesh_home("routes", || {
            send("kilo", "opencode", "refactor step 1 done", 1000).unwrap();
            send("kilo", "all", "heads up: tests pass", 1001).unwrap();
            send("opencode", "kilo", "copy that", 1002).unwrap();
            let (oc, head) = inbox("opencode", false).unwrap();
            assert_eq!(oc.len(), 2);
            assert_eq!(oc[0].from_alias, "kilo");
            assert!(oc[0].text.contains("refactor step 1"));
            assert!(oc[1].broadcast);
            assert_eq!(head, oc[1].seq);
            // Read again: nothing new (cursor moved).
            let (again, _) = inbox("opencode", false).unwrap();
            assert!(again.is_empty());
            // Kilo sees the direct reply, never its own notes (including its
            // own broadcast).
            let (kilo, _) = inbox("kilo", false).unwrap();
            assert_eq!(kilo.len(), 1);
            assert_eq!(kilo[0].text, "copy that");
            assert!(kilo.iter().all(|m| m.from_alias == "opencode"));
            // Peek does not move the cursor.
            send("opencode", "antigravity", "peeked note", 1003).unwrap();
            // Antigravity sees the earlier broadcast plus its direct note.
            let (peeked, _) = inbox("antigravity", true).unwrap();
            assert_eq!(peeked.len(), 2);
            assert!(peeked[0].broadcast);
            assert_eq!(peeked[1].text, "peeked note");
            let (fresh, _) = inbox("antigravity", false).unwrap();
            assert_eq!(fresh.len(), 2);
            let (none, _) = inbox("antigravity", false).unwrap();
            assert!(none.is_empty());
        });
    }

    #[test]
    fn unread_count_peeks_without_moving_or_creating_the_cursor() {
        with_mesh_home("unread", || {
            assert_eq!(unread_count("kilo"), 0);
            assert!(
                !crate::config::buffdeck_home()
                    .join("mesh-cursor-kilo.json")
                    .exists()
            );
            send("opencode", "kilo", "one", 100).unwrap();
            send("opencode", "all", "two", 101).unwrap();
            send("kilo", "all", "own note", 102).unwrap();
            send("luna", "opencode", "other inbox", 103).unwrap();
            assert_eq!(unread_count("kilo"), 2);
            assert_eq!(unread_count("kilo"), 2);
            assert!(
                !crate::config::buffdeck_home()
                    .join("mesh-cursor-kilo.json")
                    .exists()
            );
            // A real read moves the cursor; unread drops to zero.
            let (msgs, _) = inbox("kilo", false).unwrap();
            assert_eq!(msgs.len(), 2);
            assert_eq!(unread_count("kilo"), 0);
            // Invalid and read-only aliases count 0.
            assert_eq!(unread_count("desktop"), 0);
            assert_eq!(unread_count("all"), 0);
            assert_eq!(unread_count("nope"), 0);
        });
    }

    #[test]
    fn wait_returns_immediately_for_new_notes_and_on_timeout() {
        with_mesh_home("wait", || {
            send("kilo", "luna", "first", 10).unwrap();
            let (got, _) = wait("luna", 50).unwrap();
            assert_eq!(got.len(), 1);
            let (empty, _) = wait("luna", 60).unwrap();
            assert!(empty.is_empty());
            let t0 = std::time::Instant::now();
            let (still, _) = wait("opencode", 150).unwrap();
            assert!(still.is_empty());
            assert!(t0.elapsed().as_millis() >= 100);
        });
    }

    #[test]
    fn remote_same_alias_notes_are_visible_but_own_posts_are_hidden() {
        with_mesh_home("remote_alias", || {
            let local = local_pc_name();
            let remote = format!("{}-other", local);
            // Own direct note and own broadcast are hidden.
            send("freebuff", "freebuff", "own direct", 1).unwrap();
            send("freebuff", "all", "own broadcast", 2).unwrap();
            // A remote PC using the same alias is a different sender.
            bus::append(
                "remote-mesh-1",
                "agent.freebuff",
                &format!("{}/freebuff", remote),
                "remote direct",
                3,
            )
            .unwrap();
            bus::append(
                "remote-mesh-2",
                "agent.all",
                &format!("{}/freebuff", remote),
                "remote broadcast",
                4,
            )
            .unwrap();
            let msgs = messages_for("freebuff", 0);
            assert_eq!(msgs.len(), 2, "msgs: {:?}", msgs);
            assert!(msgs.iter().all(|m| m.text.starts_with("remote ")));
            assert_eq!(msgs[0].from, format!("{}/freebuff", remote));
            assert_eq!(msgs[0].from_alias, "freebuff");
            assert!(msgs[1].broadcast);
            // Another alias does not see freebuff's direct note, and own
            // remote-labelled posts are still hidden for their own alias.
            bus::append(
                "own-remote-1",
                "agent.kilo",
                &format!("{}/kilo", local),
                "own note",
                5,
            )
            .unwrap();
            let kilo = messages_for("kilo", 0);
            assert!(
                kilo.iter().all(|m| m.text != "own note"),
                "kilo: {:?}",
                kilo
            );
            assert!(
                kilo.iter()
                    .any(|m| m.broadcast && m.text == "remote broadcast")
            );
        });
    }

    #[test]
    fn no_freebuff_injection_and_passive_only() {
        with_mesh_home("passive", || {
            // Freebuff can post and read notes passively, but a note never
            // starts a session, writes a prompt, or touches ctl files.
            send("freebuff", "kilo", "handoff note", 1).unwrap();
            send("kilo", "freebuff", "note for you", 2).unwrap();
            let (fb, _) = inbox("freebuff", false).unwrap();
            assert_eq!(fb.len(), 1);
            assert_eq!(fb[0].from_alias, "kilo");
            assert!(!crate::config::buffdeck_home().join("ctl.env").exists());
            // Bus topic stays within limits.
            assert!("agent.antigravity".len() <= bus::MAX_TOPIC_CHARS);
        });
    }

    #[test]
    fn roster_lists_all_eight_slots() {
        let r = roster();
        assert_eq!(r.len(), 8);
        assert!(r.iter().any(|(a, _, _)| *a == "luna"));
        assert!(
            !roster()
                .iter()
                .find(|(a, _, _)| *a == "reserved")
                .unwrap()
                .2
        );
    }
}
