//! Local spelling quick-fix. No API, no model, no network.
//!
//! Words are checked against an embedded common-word list and corrected with a
//! small edit-distance search. Inline code, fenced code blocks, paths, URLs,
//! acronyms and camelCase names are left alone.

use std::collections::HashSet;
use std::sync::OnceLock;

const WORDS: &str = include_str!("spell_words.txt");

/// Result of a local spelling pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixResult {
    pub text: String,
    /// Number of words that changed.
    pub changes: usize,
}

fn dict() -> &'static HashSet<&'static str> {
    static DICT: OnceLock<HashSet<&'static str>> = OnceLock::new();
    DICT.get_or_init(|| {
        WORDS
            .lines()
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .collect()
    })
}

fn rank() -> &'static Vec<&'static str> {
    static RANK: OnceLock<Vec<&'static str>> = OnceLock::new();
    RANK.get_or_init(|| {
        WORDS
            .lines()
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .collect()
    })
}

/// Common typing shortcuts and missing apostrophes. Keys are lowercase.
fn shortcut(lower: &str) -> Option<&'static str> {
    Some(match lower {
        "u" => "you",
        "ur" => "your",
        "im" => "I'm",
        "ive" => "I've",
        "dont" => "don't",
        "doesnt" => "doesn't",
        "didnt" => "didn't",
        "isnt" => "isn't",
        "arent" => "aren't",
        "wasnt" => "wasn't",
        "werent" => "weren't",
        "couldnt" => "couldn't",
        "shouldnt" => "shouldn't",
        "wouldnt" => "wouldn't",
        "havent" => "haven't",
        "hasnt" => "hasn't",
        "hadnt" => "hadn't",
        "pls" => "please",
        "plz" => "please",
        "thx" => "thanks",
        "adn" => "and",
        "teh" => "the",
        "taht" => "that",
        "thsi" | "tihs" => "this",
        "yuo" => "you",
        "jsut" => "just",
        "liek" => "like",
        "waht" => "what",
        "hlep" => "help",
        "wnat" => "want",
        _ => return None,
    })
}

/// Real words that also look like missing-apostrophe typos. Never change them;
/// without sentence context the fixer cannot know which meaning was meant.
const REAL_WORDS_NOT_TO_SHORTCUT: &[&str] = &["id", "ill", "cant", "wont"];

/// Optimal-string-alignment distance with a small cutoff.
fn distance_leq(a: &[u8], b: &[u8], max: usize, d: &mut [u16; 1024]) -> usize {
    let m = a.len();
    let n = b.len();
    if m.abs_diff(n) > max {
        return max + 1;
    }
    if m >= 31 || n >= 31 {
        return max + 1;
    }
    let w = n + 1;
    for (j, cell) in d.iter_mut().enumerate().take(w) {
        *cell = j as u16;
    }
    for i in 1..=m {
        d[i * w] = i as u16;
        let mut row_min = i;
        for j in 1..=n {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (d[(i - 1) * w + j] as usize + 1)
                .min(d[i * w + j - 1] as usize + 1)
                .min(d[(i - 1) * w + j - 1] as usize + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(d[(i - 2) * w + j - 2] as usize + 1);
            }
            if v > max {
                v = max + 1;
            }
            d[i * w + j] = v as u16;
            row_min = row_min.min(v);
        }
        if row_min > max {
            return max + 1;
        }
    }
    d[m * w + n] as usize
}

fn suggest(word: &str) -> Option<&'static str> {
    let lower = word.to_ascii_lowercase();
    if dict().contains(lower.as_str()) {
        return None;
    }
    let bytes = lower.as_bytes();
    if bytes.len() < 3 || bytes.len() > 24 || !bytes.iter().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let max_dist = if bytes.len() >= 6 { 2 } else { 1 };
    let mut scratch = [0u16; 1024];
    let mut best: Option<(usize, &'static str)> = None;
    for &cand in rank() {
        let cb = cand.as_bytes();
        if cb.len() < 2 || cb.len() > 24 || cb.len().abs_diff(bytes.len()) > max_dist {
            continue;
        }
        // Skip candidates that match neither the first nor the last letter;
        // distance-two hits below must match both boundary letters.
        if max_dist == 2 && cb[0] != bytes[0] && cb[cb.len() - 1] != bytes[bytes.len() - 1] {
            continue;
        }
        let dist = distance_leq(bytes, cb, max_dist, &mut scratch);
        if dist > max_dist {
            continue;
        }
        if max_dist == 2 && dist == 2 {
            if cb[0] != bytes[0] || cb[cb.len() - 1] != bytes[bytes.len() - 1] {
                continue;
            }
            // Avoid turning a real short word into an unrelated long word.
            if bytes.len() < 6 {
                continue;
            }
        }
        if best.is_none_or(|(bd, _)| dist < bd) {
            best = Some((dist, cand));
            if dist == 1 {
                // The list is frequency-ordered; the first distance-1 hit wins.
                // Keep looking only for the rare case of an earlier distance-1
                // word? There is none, so this is optimal.
                break;
            }
        }
    }
    best.map(|(_, w)| w)
}

fn apply_case(original: &str, replacement: &str) -> String {
    if replacement.starts_with("I'") {
        return replacement.to_string();
    }
    let mut chars = original.chars();
    let first_upper = chars.next().is_some_and(|c| c.is_uppercase());
    if first_upper {
        let mut out = String::with_capacity(replacement.len());
        let mut rc = replacement.chars();
        if let Some(c) = rc.next() {
            out.extend(c.to_uppercase());
            out.push_str(rc.as_str());
        }
        out
    } else {
        replacement.to_string()
    }
}

fn fix_word(token: &str) -> Option<String> {
    if token.is_empty() {
        return None;
    }
    let bytes = token.as_bytes();
    if !bytes.iter().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    // Leave acronyms and camelCase / mixed-case code names alone.
    if token.chars().skip(1).any(|c| c.is_uppercase()) {
        return None;
    }
    let lower = token.to_ascii_lowercase();
    if REAL_WORDS_NOT_TO_SHORTCUT.contains(&lower.as_str()) {
        return None;
    }
    let repl = if let Some(s) = shortcut(&lower) {
        s
    } else if token.len() <= 2 || dict().contains(lower.as_str()) {
        return None;
    } else {
        suggest(&lower)?
    };
    let out = apply_case(token, repl);
    if out == token { None } else { Some(out) }
}

fn wordish(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'\''
}

fn allowed_boundary(line: &str, start: usize, end: usize) -> bool {
    // Use chars, not bytes, so accented words (café, naïve, teamé) stay whole
    // and are never split into an ASCII prefix that the fixer might rewrite.
    if let Some(prev) = line[..start].chars().next_back() {
        if prev.is_alphanumeric() || prev == '_' || prev == '\'' {
            return false;
        }
        if matches!(prev, '/' | '\\' | '@' | '-' | ':' | '#') {
            return false;
        }
        if prev == '~' || prev == '$' {
            return false;
        }
        if prev == '.'
            && line[..start - 1]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric())
        {
            return false;
        }
    }
    if let Some(next) = line[end..].chars().next() {
        if next.is_alphanumeric() || next == '_' {
            return false;
        }
        if matches!(next, '/' | '\\' | '@' | '-' | ':' | '#') {
            return false;
        }
        if next == '.'
            && line[end + 1..]
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric())
        {
            return false;
        }
    }
    true
}

fn fix_plain(line: &str, out: &mut String, changes: &mut usize) {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'`' {
            // Copy the rest of an inline code span (or the lone backtick) as is.
            let rest = &line[i + 1..];
            if let Some(pos) = rest.find('`') {
                let end = i + 1 + pos + 1;
                out.push_str(&line[i..end]);
                i = end;
                continue;
            }
            out.push_str(&line[i..]);
            break;
        }
        if c.is_ascii_alphabetic() {
            let start = i;
            let mut end = i;
            while end < bytes.len() {
                let b = bytes[end];
                if b.is_ascii_alphabetic()
                    || (b == b'\''
                        && end > start
                        && end + 1 < bytes.len()
                        && bytes[end + 1].is_ascii_alphabetic())
                {
                    end += 1;
                } else {
                    break;
                }
            }
            // Swallow trailing alphanumerics/underscores so mixed tokens
            // (foo2, snake_case) are skipped as a whole.
            let mut chunk_end = end;
            while chunk_end < bytes.len() && wordish(bytes[chunk_end]) && bytes[chunk_end] != b'\''
            {
                chunk_end += 1;
            }
            let token = &line[start..end];
            if chunk_end == end
                && allowed_boundary(line, start, end)
                && let Some(fixed) = fix_word(token)
            {
                out.push_str(&fixed);
                *changes += 1;
            } else {
                out.push_str(&line[start..chunk_end.max(end)]);
            }
            i = chunk_end.max(end);
            continue;
        }
        // Keep multi-byte UTF-8 intact.
        let ch = line[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
}

/// Fix spelling in prompt text with the embedded local word list.
pub fn fix(text: &str) -> FixResult {
    let mut out = String::with_capacity(text.len());
    let mut changes = 0usize;
    let mut in_fence = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            out.push_str(line);
            continue;
        }
        if in_fence {
            out.push_str(line);
            continue;
        }
        fix_plain(line, &mut out, &mut changes);
    }
    FixResult { text: out, changes }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixes_common_typos_and_user_examples() {
        let r = fix("lets do the quueue adn fix spellign implemkenting teh prompts");
        assert_eq!(
            r.text,
            "lets do the queue and fix spelling implementing the prompts"
        );
        assert_eq!(r.changes, 5);
    }

    #[test]
    fn keeps_case_and_skips_code_and_paths() {
        let r = fix("Teh Quueue; edit `teh` and src/teh.rs and https://teh.test/teh");
        assert_eq!(
            r.text,
            "The Queue; edit `teh` and src/teh.rs and https://teh.test/teh"
        );
        assert_eq!(r.changes, 2);
        let r2 = fix("Send to GitHub and API with camelCase TehWord");
        assert_eq!(r2.text, "Send to GitHub and API with camelCase TehWord");
        assert_eq!(r2.changes, 0);
    }

    #[test]
    fn fixes_contractions_and_shorthand() {
        let r = fix("u dont need teh queue, pls fix it");
        assert_eq!(r.text, "you don't need the queue, please fix it");
        assert_eq!(r.changes, 4);
        let r = fix("im sure it wont break");
        assert_eq!(r.text, "I'm sure it wont break");
        assert_eq!(r.changes, 1);
    }

    #[test]
    fn leaves_real_words_that_look_like_shortcut_typos_alone() {
        let src =
            "show the user id and the id field; if they are ill today, I cant go and I wont stay";
        let r = fix(src);
        assert_eq!(r.text, src);
        assert_eq!(r.changes, 0);
    }

    #[test]
    fn keeps_accented_words_and_fixes_inside_smart_quotes() {
        let src = "review café, naïve, teamé and éteh — keep as is";
        let r = fix(src);
        assert_eq!(r.text, src);
        assert_eq!(r.changes, 0);
        let r = fix("“teh quueue” is ready");
        assert_eq!(r.text, "“the queue” is ready");
        assert_eq!(r.changes, 2);
    }

    #[test]
    fn fixes_fenced_code_untouched_and_is_idempotent() {
        let src = "fix teh bug\n```\nlet teh = 1; // quueue\n```\nspellign ok";
        let r = fix(src);
        assert!(r.text.contains("let teh = 1; // quueue"));
        assert!(r.text.starts_with("fix the bug"));
        assert!(r.text.ends_with("spelling ok"));
        let again = fix(&r.text);
        assert_eq!(again.changes, 0);
        assert_eq!(again.text, r.text);
    }
}
