//! Screen metadata parsing, context/token pills, restore and queue sanitizers.

use super::*;

pub(crate) fn local_minute(ts_ms: i64) -> u32 {
    use chrono::Timelike;
    local_dt(ts_ms).map(|d| d.minute()).unwrap_or(0)
}

/// Pull the live model/context/chat facts out of the CLI's bottom status lines.
pub fn parse_screen_meta(text: &str) -> ScreenMeta {
    let mut meta = ScreenMeta::default();
    // Login screen: the TUI underneath is hidden, so do not report stale model/chat data.
    if crate::login::login_info(text).on_login {
        meta.login_screen = true;
        return meta;
    }
    let lines: Vec<&str> = text.lines().collect();
    let n = lines.len();
    let start = n.saturating_sub(16);
    // Model + effort: the CLI prints "<model> • <effort>" in its status bar. On narrow
    // terminals that line wraps, so scan the bottom lines for the "• <effort>" pattern.
    const BULLET: &str = " • ";
    for line in lines.iter().skip(start) {
        let mut search: &str = line;
        while let Some(pos) = search.find(BULLET) {
            let before = &search[..pos];
            let after = search[pos + BULLET.len()..].trim_start();
            let word: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            if matches!(
                word.as_str(),
                "High" | "Medium" | "Low" | "Minimal" | "Max" | "None" | "Off" | "Auto"
            ) {
                let model = before
                    .rsplit(" · ")
                    .next()
                    .unwrap_or(before)
                    .rsplit(" • ")
                    .next()
                    .unwrap_or(before)
                    .trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
                    .trim();
                if !model.is_empty() && model.len() <= 48 {
                    meta.model = Some(model.to_string());
                    meta.effort = Some(word);
                    break;
                }
            }
            search = &search[pos + BULLET.len()..];
        }
        if meta.model.is_some() {
            break;
        }
    }
    // Chat title from the "Chat: <title>" segment.
    for line in lines.iter().rev().take(8) {
        if let Some(pos) = line.find("Chat: ") {
            let rest = &line[pos + 6..];
            let title = rest.split(" · ").next().unwrap_or(rest).trim();
            if !title.is_empty() && title != "New chat" {
                meta.chat_title = Some(title.to_string());
            }
            break;
        }
    }
    // Context pill like "8.2K (1%)".
    for line in lines.iter().skip(n.saturating_sub(18)).rev() {
        if let Some((tokens, pct)) = parse_ctx_pill(line) {
            meta.context_tokens = Some(tokens);
            meta.context_percent = Some(pct);
            break;
        }
    }
    meta
}

/// Finds `8.2K (1%)`-style context pills.
pub(crate) fn parse_ctx_pill(line: &str) -> Option<(u64, f32)> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if bytes[i] == b'(' {
            let mut j = i + 1;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b'.') {
                j += 1;
            }
            if j > i + 1 && j + 1 < bytes.len() && bytes[j] == b'%' && bytes[j + 1] == b')' {
                let pct: f32 = line[i + 1..j].parse().ok()?;
                // token value sits before " (" (possibly after spaces)
                let before = line[..i].trim_end();
                let start = before
                    .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
                    .map(|k| k + 1)
                    .unwrap_or(0);
                let tok_str = &before[start..];
                if let Some(tok) = parse_tok_str(tok_str) {
                    return Some((tok, pct));
                }
            }
        }
        i += 1;
    }
    None
}

pub(crate) fn parse_tok_str(s: &str) -> Option<u64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let last = s.chars().last()?;
    let (num, mult) = match last {
        'K' | 'k' => (&s[..s.len() - 1], 1_000.0),
        'M' | 'm' => (&s[..s.len() - 1], 1_000_000.0),
        'G' | 'g' => (&s[..s.len() - 1], 1_000_000_000.0),
        _ => (s, 1.0),
    };
    let v: f64 = num.parse().ok()?;
    Some((v * mult).round() as u64)
}

/// One running tab offered to `restore.json` before incognito tabs are removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RestoreCandidate {
    pub tab: usize,
    pub cwd: String,
    pub chat_id: Option<String>,
    pub incognito: bool,
}

/// Tabs that `restore.json` may store: incognito tabs are always left out, so
/// they never appear in a saved restore file or in the restore offer.
pub(crate) fn restore_entries(candidates: &[RestoreCandidate]) -> Vec<crate::restore::RestoreTab> {
    candidates
        .iter()
        .filter(|c| !c.incognito)
        .map(|c| crate::restore::RestoreTab {
            slot: c.tab,
            cwd: c.cwd.clone(),
            chat_id: c.chat_id.clone(),
        })
        .collect()
}

/// Queues as `prompt_queue.json` may store them: incognito tabs never persist.
pub(crate) fn sanitized_queues(
    queues: &[crate::queue::PromptQueue],
    incognito: &crate::pty_session::IncognitoTabs,
) -> Vec<crate::queue::PromptQueue> {
    let mut out = queues.to_vec();
    for slot in incognito.slots() {
        if let Some(q) = out.get_mut(slot) {
            q.items.clear();
            q.paused = false;
            q.inflight = None;
        }
    }
    out
}

/// Error shown when a prompt-queue action targets an incognito tab.
pub(crate) fn incognito_queue_error(incognito: bool) -> Option<&'static str> {
    incognito.then_some("Incognito tabs have no prompt queue. Type in the terminal instead.")
}
