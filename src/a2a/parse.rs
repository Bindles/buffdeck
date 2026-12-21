use std::collections::HashMap;

use super::types::DEFAULT_PRIORITY;

/// Parse one leading `---` key: value block, as the a2a scripts do.
pub(super) fn parse_doc(text: &str) -> (HashMap<String, String>, String) {
    // Windows checkouts can turn LF into CRLF; the Python CLI reads both.
    let normalized;
    let text = if text.contains('\r') {
        normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        normalized.as_str()
    } else {
        text
    };
    let mut meta = HashMap::new();
    let rest = text.strip_suffix('\n').unwrap_or(text);
    let Some(after) = rest.strip_prefix("---\n") else {
        return (meta, rest.trim_end_matches('\n').to_string());
    };
    let Some(end) = after.find("\n---") else {
        return (meta, rest.trim_end_matches('\n').to_string());
    };
    let tail = &after[end + 4..];
    if !tail.is_empty() && !tail.starts_with('\n') {
        return (meta, rest.trim_end_matches('\n').to_string());
    }
    for line in after[..end].lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            return (HashMap::new(), rest.trim_end_matches('\n').to_string());
        };
        let key = key.trim();
        if key.is_empty() {
            return (HashMap::new(), rest.trim_end_matches('\n').to_string());
        }
        meta.insert(key.to_string(), value.trim().to_string());
    }
    if meta.is_empty() {
        return (meta, rest.trim_end_matches('\n').to_string());
    }
    (
        meta,
        tail.trim_start_matches('\n')
            .trim_end_matches('\n')
            .to_string(),
    )
}

pub(super) fn message_kind(meta: &HashMap<String, String>, body: &str) -> String {
    if let Some(kind) = meta.get("type") {
        let kind = kind.trim().to_ascii_lowercase();
        if !kind.is_empty() {
            return kind;
        }
    }
    let upper = body.trim_start().to_ascii_uppercase();
    if upper.starts_with("TASK:") || upper.starts_with("TASK (") || upper.starts_with("TASK FROM") {
        return "task".into();
    }
    if upper.starts_with("DIRECTIVE:") || upper.starts_with("DIRECTIVE (UNIVERSAL):") {
        return "directive".into();
    }
    "message".into()
}

pub(super) fn message_priority(meta: &HashMap<String, String>) -> String {
    meta.get("priority")
        .map(|p| p.trim().to_ascii_lowercase())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| DEFAULT_PRIORITY.into())
}

pub(super) fn message_needs_reply(meta: &HashMap<String, String>, kind: &str) -> bool {
    if kind == "ask" || kind == "task" {
        return true;
    }
    matches!(
        meta.get("needs_reply")
            .map(|v| v.trim().to_ascii_lowercase())
            .as_deref(),
        Some("yes" | "true" | "1")
    )
}

/// One-line preview that keeps at most `max` characters.
pub fn preview(text: &str, max: usize) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        flat
    } else {
        let mut out: String = flat.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

pub(super) fn parse_time(date: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(date)
        .ok()
        .map(|d| d.timestamp_millis())
}
