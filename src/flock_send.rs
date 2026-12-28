#![allow(dead_code)]
//! Send a short wire note to a machine's inbox.

use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub home: String,
    pub leader: String,
    pub accounts: String,
    pub paths: String,
    pub shared_jobs: String,
    pub jobs_top: String,
    pub inbox: String,
    pub done: String,
    pub status: String,
    pub pcs: String,
    pub presence: String,
    pub status_txt: String,
}

impl Layout {
    fn defaults() -> Layout {
        Layout {
            home: "home".into(),
            leader: "home/leader".into(),
            accounts: "home/accounts.json".into(),
            paths: "home/paths".into(),
            shared_jobs: "home/jobs".into(),
            jobs_top: "jobs".into(),
            inbox: "inbox".into(),
            done: "done".into(),
            status: "home/status".into(),
            pcs: "home/pcs".into(),
            presence: "home/presence.txt".into(),
            status_txt: "home/status.txt".into(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Accounts {
    pub machines: Vec<String>,
    pub accounts: BTreeMap<String, Vec<String>>,
    pub inboxes: BTreeMap<String, Vec<String>>,
    pub aliases: BTreeMap<String, String>,
}

const DEFAULT_MACHINES: [&str; 3] = ["asus", "aw", "legion"];

fn read_text(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn parse_conf_map(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        } else if let Some((k, v)) = line.split_once(':') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    map
}

pub fn load_layout(root: &Path) -> Layout {
    let mut lay = Layout::defaults();
    let conf = read_text(&root.join("home/etc/flock.conf"))
        .or_else(|| read_text(&root.join("etc/flock.conf")));
    let Some(conf) = conf else {
        return lay;
    };
    let m = parse_conf_map(&conf);
    let get = |k: &str| m.get(k).cloned();
    let home = get("HOME").unwrap_or_else(|| lay.home.clone());
    let under_home = |name: &str| format!("{}/{}", home.trim_end_matches('/'), name);
    lay.leader = get("LEADER").unwrap_or_else(|| under_home("leader"));
    lay.accounts = get("ACCOUNTS").unwrap_or_else(|| under_home("accounts.json"));
    lay.paths = get("PATHS").unwrap_or_else(|| under_home("paths"));
    lay.shared_jobs = get("SHARED_JOBS").unwrap_or_else(|| under_home("jobs"));
    lay.status = get("STATUS").unwrap_or_else(|| under_home("status"));
    lay.pcs = get("PC_CARDS").unwrap_or_else(|| under_home("pcs"));
    lay.presence = get("PRESENCE").unwrap_or_else(|| under_home("presence.txt"));
    lay.status_txt = get("STATUS_TXT").unwrap_or_else(|| under_home("status.txt"));
    lay.jobs_top = get("JOBS").unwrap_or(lay.jobs_top);
    lay.inbox = get("INBOX").unwrap_or(lay.inbox);
    lay.done = get("DONE").unwrap_or(lay.done);
    lay.home = home;
    lay
}

fn string_list(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| match x {
                    Value::String(s) => {
                        let t = s.trim();
                        (!t.is_empty()).then(|| t.to_string())
                    }
                    Value::Object(o) => {
                        let pick = ["name", "email", "label", "account", "id"]
                            .iter()
                            .find_map(|k| o.get(*k).and_then(|x| x.as_str()))
                            .map(|s| s.trim().to_string())
                            .unwrap_or_default();
                        (!pick.is_empty()).then_some(pick)
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn load_accounts(root: &Path, lay: &Layout) -> Accounts {
    let mut acc = Accounts {
        machines: DEFAULT_MACHINES.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    };
    acc.aliases.insert("chicken".into(), "aw".into());
    let Some(text) = read_text(&root.join(&lay.accounts)) else {
        return acc;
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return acc;
    };
    if let Some(ms) = v.get("machines").and_then(|x| x.as_array()) {
        let list: Vec<String> = ms
            .iter()
            .filter_map(|x| x.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        if !list.is_empty() {
            acc.machines = list;
        }
    }
    if let Some(o) = v.get("accounts").and_then(|x| x.as_object()) {
        for (k, val) in o {
            let list = string_list(val);
            if !list.is_empty() {
                acc.accounts.insert(k.trim().to_ascii_lowercase(), list);
            }
        }
    }
    if let Some(o) = v.get("inboxes").and_then(|x| x.as_object()) {
        for (k, val) in o {
            let list = string_list(val);
            if !list.is_empty() {
                acc.inboxes.insert(k.trim().to_ascii_lowercase(), list);
            }
        }
    }
    if let Some(o) = v.get("aliases").and_then(|x| x.as_object()) {
        for (k, val) in o {
            if let Some(t) = val.as_str() {
                let t = t.trim().to_ascii_lowercase();
                if !t.is_empty() {
                    acc.aliases.insert(k.trim().to_ascii_lowercase(), t);
                }
            }
        }
    }
    acc
}

pub fn resolve_machine(name: &str, acc: &Accounts) -> Option<String> {
    let n = name.trim().to_ascii_lowercase();
    if n.is_empty() {
        return None;
    }
    if acc.machines.iter().any(|m| m == &n) {
        return Some(n);
    }
    if let Some(m) = acc.aliases.get(&n)
        && acc.machines.iter().any(|x| x == m)
    {
        return Some(m.clone());
    }
    for (machine, seats) in &acc.inboxes {
        if seats.iter().any(|s| s.eq_ignore_ascii_case(&n)) {
            return Some(machine.clone());
        }
    }
    if n == "chicken" {
        return Some("aw".into());
    }
    None
}

/// Validate a note before sending: non-empty and at most 500 chars.
pub fn validate_note(text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("note is empty".into());
    }
    if text.chars().count() > 500 {
        return Err("note too long (max 500 chars)".into());
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireNoteResult {
    pub file: String,
    pub seat: String,
    pub machine: String,
    pub path: PathBuf,
}

pub fn send_wire_note(
    root: &Path,
    to: &str,
    text: &str,
    from: &str,
    script: &Path,
) -> Result<WireNoteResult, String> {
    if !script.is_file() {
        return Err(format!("flock.py missing: {}", script.display()));
    }
    let text = text.trim();
    if text.is_empty() {
        return Err("text is empty".into());
    }
    let lay = load_layout(root);
    let acc = load_accounts(root, &lay);
    let to_lower = to.trim().to_ascii_lowercase();
    let seats: Vec<String> = acc.inboxes.values().flatten().cloned().collect();
    let (seat, machine) = if seats.iter().any(|s| s.eq_ignore_ascii_case(&to_lower)) {
        let seat = seats
            .iter()
            .find(|s| s.eq_ignore_ascii_case(&to_lower))
            .cloned()
            .unwrap();
        let machine = resolve_machine(&seat, &acc).unwrap_or_else(|| seat.clone());
        (seat, machine)
    } else if let Some(m) = resolve_machine(&to_lower, &acc) {
        let seat = acc
            .inboxes
            .get(&m)
            .and_then(|v| v.first().cloned())
            .unwrap_or_else(|| m.clone());
        (seat, m)
    } else {
        return Err(format!("unknown recipient: {to}"));
    };

    let sender = if from.trim().is_empty() {
        "buffdeck".to_string()
    } else {
        from.trim().to_string()
    };
    let subject_raw: String = text
        .lines()
        .next()
        .unwrap_or("message")
        .chars()
        .take(80)
        .collect();
    let subject = if subject_raw.trim().is_empty() {
        "message".to_string()
    } else {
        subject_raw
    };

    let name = format!("{}-{}.md", utc_stamp(), hex4());
    let path = root.join(&lay.inbox).join(&seat).join(&name);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = format!(
        "---\nfrom: {sender}\nto: {seat}\ntype: message\nsubject: {subject}\n---\n\n{text}\n"
    )
    .replace("\r\n", "\n");
    fs::write(&path, body).map_err(|e| e.to_string())?;

    Ok(WireNoteResult {
        file: name,
        seat,
        machine,
        path,
    })
}

fn utc_stamp() -> String {
    chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string()
}

fn hex4() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0);
    let v = (nanos ^ ((std::process::id() as u64) << 7)) & 0xffff;
    format!("{v:04x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: std::path::PathBuf,
    }
    impl TempDir {
        fn new(tag: &str) -> TempDir {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "buffdeck-flocksend-test-{}-{}-{}",
                std::process::id(),
                tag,
                n
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            TempDir { path }
        }
        fn path(&self) -> &std::path::Path {
            &self.path
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn make_fixture(root: &std::path::Path) {
        fs::create_dir_all(root.join("home")).unwrap();
        fs::write(
            root.join("home/accounts.json"),
            r#"{
  "machines": ["asus", "aw", "legion"],
  "accounts": {"asus": ["a"], "aw": ["b"], "legion": ["c"]},
  "inboxes": {"asus": ["buffy-0", "buffy-1"], "aw": ["buffy-linux"], "legion": ["buffy-legion", "buffy-11400"]},
  "aliases": {"buffy-0": "asus", "buffy-1": "asus", "buffy-linux": "aw", "buffy-legion": "legion", "buffy-11400": "legion"}
}"#,
        )
        .unwrap();
        fs::write(root.join("home/leader"), "buffy-1\n").unwrap();
        for s in [
            "buffy-0",
            "buffy-1",
            "buffy-linux",
            "buffy-legion",
            "buffy-11400",
        ] {
            fs::create_dir_all(root.join("inbox").join(s)).unwrap();
        }
    }

    #[test]
    fn missing_flock_py_errors() {
        let tmp = TempDir::new("fx");
        make_fixture(tmp.path());
        let script = tmp.path().join("flock.py");
        let r = send_wire_note(tmp.path(), "aw", "hello", "buffdeck", &script);
        assert!(r.is_err(), "expected error, got {r:?}");
        let e = r.unwrap_err();
        assert!(e.contains("flock.py"), "err: {e}");
    }

    #[test]
    fn sends_to_correct_inbox_and_file_name() {
        let tmp = TempDir::new("fx");
        make_fixture(tmp.path());
        fs::write(tmp.path().join("flock.py"), "").unwrap();
        let script = tmp.path().join("flock.py");
        let r = send_wire_note(tmp.path(), "aw", "hello there", "buffdeck", &script).unwrap();
        assert_eq!(r.seat, "buffy-linux");
        assert_eq!(r.machine, "aw");
        assert!(r.file.ends_with(".md"), "file: {}", r.file);
        assert!(r.path.starts_with(tmp.path().join("inbox/buffy-linux")));
        assert!(r.path.exists());
        let stem = r.file.trim_end_matches(".md");
        assert!(stem.contains('-'));
    }

    #[test]
    fn picks_first_seat_for_machine_with_multiple() {
        let tmp = TempDir::new("fx");
        make_fixture(tmp.path());
        fs::write(tmp.path().join("flock.py"), "").unwrap();
        let script = tmp.path().join("flock.py");
        let r = send_wire_note(tmp.path(), "asus", "ping", "buffdeck", &script).unwrap();
        assert_eq!(r.seat, "buffy-0");
        assert_eq!(r.machine, "asus");
    }

    #[test]
    fn validate_note_rejects_empty() {
        assert!(validate_note("").is_err());
        assert!(validate_note("   ").is_err());
    }

    #[test]
    fn validate_note_rejects_too_long() {
        let long = "a".repeat(501);
        assert!(validate_note(&long).is_err());
        let ok = "a".repeat(500);
        assert!(validate_note(&ok).is_ok());
    }

    #[test]
    fn error_text_surfaced_on_failure() {
        let tmp = TempDir::new("fx");
        make_fixture(tmp.path());
        let script = tmp.path().join("flock.py"); // missing
        let r = send_wire_note(tmp.path(), "aw", "hello", "buffdeck", &script);
        assert!(r.is_err());
        assert!(r.unwrap_err().contains("flock.py"));
    }
}
