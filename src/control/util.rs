use super::*;
use crate::config::{self};
use crate::threads;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

// ------------------------------------------------------------------ formatting

pub(crate) fn err_json(msg: &str) -> Value {
    json!({"ok": false, "error": msg})
}

/// Shown when pairing, unpairing or showing a code is asked for over the
/// control port without the `human` flag (for example by an agent script).
pub const PAIRING_HUMAN_ONLY: &str =
    "pairing, unpairing and pairing codes are done by a person in the app or with buffdeck-msg";

/// True when a loopback control request body carries `"human": true`.
pub(crate) fn human_request(body: &str) -> bool {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v.get("human").and_then(|x| x.as_bool()))
        == Some(true)
}

/// Percent-encode one URL query value (unreserved characters stay as they are).
pub(crate) fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Decode a percent-encoded URL query value.
pub(crate) fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Write bytes to `path` (creating folders) with mode 0600.
pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut f = crate::platform::create_private(path)?;
    f.write_all(bytes)?;
    crate::platform::set_private(path);
    Ok(())
}

/// Copy one local file into an inbox path with mode 0600.
pub(crate) fn copy_private(src: &Path, dest: &Path) -> std::io::Result<()> {
    let bytes = fs::read(src)?;
    write_private(dest, &bytes)
}

/// Result of one attempt to hand a message to another PC.
pub(crate) enum SendAttempt {
    Ok,
    /// The other PC refused the message (not logged in, loop guard, bad key, ...).
    Refused(String),
    /// The peer could not be reached or was temporarily busy: queue and retry.
    Retry(String),
}

pub(crate) fn classify_send(
    res: Result<(u16, String), String>,
    pc: &str,
    addr: &str,
) -> SendAttempt {
    match res {
        Ok((200, resp)) => match serde_json::from_str::<Value>(&resp) {
            Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => SendAttempt::Ok,
            Ok(v) => SendAttempt::Refused(
                v.get("error")
                    .and_then(|e| e.as_str())
                    .unwrap_or("the other PC refused the message")
                    .to_string(),
            ),
            Err(_) => SendAttempt::Retry(format!("{} sent a bad reply", pc)),
        },
        Ok((status, _)) if status == 502 || status == 503 || status == 504 => {
            SendAttempt::Retry(format!("{} is busy (HTTP {})", pc, status))
        }
        Ok((status, resp)) => {
            let msg = serde_json::from_str::<Value>(&resp).ok().and_then(|v| {
                v.get("error")
                    .and_then(|e| e.as_str())
                    .map(|s| s.to_string())
            });
            SendAttempt::Refused(match msg {
                Some(e) => format!("{} refused the message: {}", pc, e),
                None => format!("{} refused the message (HTTP {})", pc, status),
            })
        }
        Err(e) => SendAttempt::Retry(format!("cannot reach {} ({}): {}", pc, addr, e)),
    }
}

/// One queued outgoing message ready to be tried again.
pub(crate) struct RetrySend {
    pub(crate) id: String,
    pub(crate) url: String,
    pub(crate) body: String,
    /// Recipient peer name, used to look up its paired key for signing.
    pub(crate) peer: String,
    pub(crate) pc: String,
    pub(crate) addr: String,
}

/// Rebuild the `/msg` request for a queued outgoing message from the current routes.
pub(super) fn retry_request(routes: &Routes, p: &Pending) -> Result<RetrySend, String> {
    if !routes.sharing || routes.fleet_port == 0 || routes.local_ip.is_empty() {
        return Err("SHARE ON LAN is off on this PC".to_string());
    }
    let pc = p.target.split('/').next().unwrap_or("").to_string();
    let Some(peer) = routes.peers.iter().find(|r| r.name == pc) else {
        return Err(format!("unknown peer {}", pc));
    };
    let reply_url = format!("http://{}:{}", routes.local_ip, routes.fleet_port);
    let from_tail = local_short_label(routes, p.from_slot);
    // Keep the sender's thread and broadcast ids so the receiving PC groups the
    // message with the same thread and broadcast as the sender.
    let thread_id = sanitize_tag(&p.thread_id, 40).unwrap_or_default();
    let broadcast_id = sanitize_tag(&p.broadcast_id, 40).unwrap_or_default();
    let body = json!({
        "id": p.id,
        "slot": p.slot,
        "text": p.text,
        "from_label": from_tail,
        "from_pc": routes.pc_name,
        "reply_url": reply_url,
        "thread_id": thread_id,
        "broadcast_id": broadcast_id,
    })
    .to_string();
    Ok(RetrySend {
        id: p.id.clone(),
        url: format!("http://{}/msg", peer.addr),
        body,
        peer: pc.clone(),
        pc,
        addr: peer.addr.clone(),
    })
}

/// Safe short tag for wire thread and broadcast ids: letters, digits, `-`, `_`.
pub(crate) fn sanitize_tag(s: &str, max: usize) -> Option<String> {
    let t = s.trim();
    if t.is_empty()
        || t.len() > max
        || !t
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    Some(t.to_string())
}

#[derive(Default)]
pub(crate) struct ThreadData {
    pub(crate) entries: Vec<threads::TimelineEntry>,
    pub(crate) broadcast_id: String,
    pub(crate) target: String,
    pub(crate) files: Vec<ThreadFile>,
}

pub(crate) fn thread_push(
    map: &mut std::collections::BTreeMap<String, ThreadData>,
    tid: &str,
    entry: threads::TimelineEntry,
    broadcast_id: &str,
    target: &str,
) {
    let d = map.entry(tid.to_string()).or_default();
    if d.broadcast_id.is_empty() && !broadcast_id.trim().is_empty() {
        d.broadcast_id = broadcast_id.to_string();
    }
    if !target.trim().is_empty() {
        d.target = target.to_string();
    }
    d.entries.push(entry);
}

pub(crate) fn thread_push_file(
    map: &mut std::collections::BTreeMap<String, ThreadData>,
    tid: &str,
    file: ThreadFile,
) {
    let d = map.entry(tid.to_string()).or_default();
    if !d
        .files
        .iter()
        .any(|f| f.name == file.name && f.path == file.path)
    {
        d.files.push(file);
    }
}

/// Path shown for a file: its stored path, or the inbox path when empty.
pub(super) fn inbox_display_path(message_id: &str, f: &FileMeta) -> String {
    if !f.path.is_empty() {
        return f.path.clone();
    }
    config::buffdeck_home()
        .join("inbox")
        .join(message_id)
        .join(&f.name)
        .display()
        .to_string()
}

/// Add the thread and broadcast ids to a `/ctl/send` response.
pub(crate) fn add_msg_meta(mut out: Value, thread_id: &str, broadcast_id: &str) -> Value {
    if let Some(o) = out.as_object_mut() {
        o.insert("thread_id".into(), json!(thread_id));
        o.insert("broadcast_id".into(), json!(broadcast_id));
    }
    out
}

pub(crate) fn ctx_one_line(s: &str, max: usize) -> String {
    truncate_chars(&collapse_text(s), max)
}

/// Short single-line handoff block added to a prompt by `--with-context`.
pub(crate) fn context_block(ctx: &SenderContext, from_label: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    parts.push(format!("sender: {}", ctx_one_line(from_label, 80)));
    if !ctx.cwd.trim().is_empty() {
        parts.push(format!("folder: {}", ctx_one_line(&ctx.cwd, 100)));
    }
    if !ctx.title.trim().is_empty() {
        parts.push(format!("title: {}", ctx_one_line(&ctx.title, 100)));
    }
    if !ctx.last_prompt.trim().is_empty() {
        parts.push(format!(
            "last prompt: {}",
            ctx_one_line(&ctx.last_prompt, 150)
        ));
    }
    if !ctx.last_reply.trim().is_empty() {
        parts.push(format!(
            "last reply: {}",
            ctx_one_line(&ctx.last_reply, 200)
        ));
    }
    let block = format!(" [BuffDeck context] {}", parts.join(" · "));
    truncate_chars(&block, 600)
}

/// Wait for the reply to an `ask`: a reply, a drop reason, or a real timeout.
pub(crate) fn wait_for_reply(
    ctl: &Control,
    rx: mpsc::Receiver<Result<ReplyMsg, String>>,
    id: &str,
    target_s: &str,
    timeout_ms: u64,
) -> Value {
    match rx.recv_timeout(Duration::from_millis(timeout_ms)) {
        Ok(Ok(r)) => json!({
            "ok": true, "id": id, "target": target_s,
            "reply": r.text, "from": r.from, "auto": r.auto
        }),
        Ok(Err(why)) => err_json(&format!(
            "message #{} to {} was dropped: {}",
            id, target_s, why
        )),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            if let Ok(mut g) = ctl.inner.lock() {
                g.waiters.remove(id);
            }
            json!({"ok": true, "id": id, "target": target_s, "pending": true})
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            if let Ok(mut g) = ctl.inner.lock() {
                g.waiters.remove(id);
            }
            err_json(&format!(
                "message #{} to {} was dropped before a reply arrived",
                id, target_s
            ))
        }
    }
}

/// Reply address must be a plain `http://host:port` with no path, user info or query.
pub(crate) fn valid_reply_url(u: &str) -> bool {
    let Some(rest) = u.strip_prefix("http://") else {
        return false;
    };
    if rest.is_empty()
        || rest.len() > 180
        || rest.contains('/')
        || rest.contains('@')
        || rest.contains('?')
        || rest.contains('#')
        || rest.contains(char::is_whitespace)
    {
        return false;
    }
    let Some((host, port)) = rest.rsplit_once(':') else {
        return false;
    };
    if host.is_empty()
        || port.is_empty()
        || port.len() > 5
        || !port.chars().all(|c| c.is_ascii_digit())
    {
        return false;
    }
    if port.parse::<u16>().map(|p| p == 0).unwrap_or(true) {
        return false;
    }
    host.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

pub(crate) fn collapse_text(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn msg_preview(text: &str) -> String {
    truncate_chars(&collapse_text(text), PREVIEW_CHARS)
}

pub(crate) fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

/// Sensitive key names whose value must never be stored or sent.
pub(crate) fn sensitive_key(key: &str) -> bool {
    let k = key
        .trim_matches(|c: char| matches!(c, '"' | '\'' | '(' | '[' | '{'))
        .to_ascii_lowercase();
    let k = k.trim_end_matches(':');
    [
        "password",
        "passwd",
        "secret",
        "token",
        "api_key",
        "apikey",
        "api-key",
        "access_key",
        "access-key",
        "refresh_token",
        "cookie",
        "authorization",
    ]
    .iter()
    .any(|s| k == *s || k.ends_with(s))
}

/// Redact one whitespace-separated word if it is a secret. Returns `None` when
/// the word is normal text.
pub(crate) fn redact_word(word: &str) -> Option<String> {
    let raw = word
        .trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | ')' | ']' | '}' | '<' | '>'));
    if raw.len() >= 16 {
        let lower = raw.to_ascii_lowercase();
        let prefixes = [
            "sk-",
            "pk-",
            "ghp_",
            "gho_",
            "ghu_",
            "ghs_",
            "github_pat_",
            "xoxb-",
            "xoxp-",
            "xoxa-",
            "akia",
            "aiza",
            "glpat-",
            "eyj",
        ];
        if prefixes.iter().any(|p| lower.starts_with(p)) {
            let start = word.find(raw).unwrap_or(0);
            let tail_start = start + raw.len();
            return Some(format!(
                "{}[redacted]{}",
                &word[..start],
                &word[tail_start..]
            ));
        }
    }
    for sep in ['=', ':'] {
        if let Some((k, v)) = word.split_once(sep) {
            let val = v.trim();
            if sensitive_key(k)
                && !val.is_empty()
                && !val.starts_with("http")
                && val != "{"
                && !val.starts_with('[')
            {
                return Some(format!("{}{}[redacted]", k, sep));
            }
        }
    }
    None
}

/// Replace common secret shapes (Bearer tokens, API keys, `token=...` values,
/// and 6-digit pairing codes after `code`/`pairing`) with `[redacted]`. Text
/// that does not look like a secret is returned unchanged, so normal task and
/// memory text is not altered.
pub fn redact_secrets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev = String::new();
    for chunk in text.split_inclusive(char::is_whitespace) {
        let (word, tail) = match chunk.find(char::is_whitespace) {
            Some(i) => (&chunk[..i], &chunk[i..]),
            None => (chunk, ""),
        };
        let prev_trimmed = prev.trim_end_matches(':').to_ascii_lowercase();
        let plain = word.trim_matches(|c: char| {
            matches!(
                c,
                '"' | '\'' | ',' | ';' | ':' | '(' | ')' | '[' | ']' | '{' | '}'
            )
        });
        let after_bearer = prev_trimmed == "bearer" && !word.is_empty();
        let prev_key = prev.trim_end_matches([':', '=']);
        let after_key = (prev.ends_with(':') || prev.ends_with('='))
            && sensitive_key(prev_key)
            && !word.is_empty();
        let after_code = (prev_trimmed == "code" || prev_trimmed == "pairing")
            && plain.len() == 6
            && plain.chars().all(|c| c.is_ascii_digit());
        if after_bearer || after_key || after_code {
            out.push_str("[redacted]");
            out.push_str(tail);
        } else if let Some(redacted) = redact_word(word) {
            out.push_str(&redacted);
            out.push_str(tail);
        } else {
            out.push_str(chunk);
        }
        prev = word.to_string();
    }
    out
}
