//! Render HTML and plain text to readable preview lines.

use super::*;

pub(super) fn looks_like_html(body: &str, content_type: &str) -> bool {
    let ct = content_type.to_ascii_lowercase();
    if ct.contains("html") || ct.contains("xhtml") {
        return true;
    }
    let start = body.trim_start().to_ascii_lowercase();
    start.starts_with("<!doctype html") || start.starts_with("<html")
}

pub(super) fn looks_like_html_path(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    lower.ends_with(".html") || lower.ends_with(".htm") || lower.ends_with(".xhtml")
}

fn find_ci(hay: &str, needle: &str) -> Option<usize> {
    let hb = hay.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || hb.len() < nb.len() {
        return None;
    }
    hb.windows(nb.len())
        .position(|w| w.eq_ignore_ascii_case(nb))
}

fn tag_name(s: &str) -> &str {
    let end = s
        .char_indices()
        .find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '-' || *c == ':' || *c == '_'))
        .map(|(i, _)| i)
        .unwrap_or(s.len());
    &s[..end]
}

fn attr_value(attrs: &str, name: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let bytes = attrs.as_bytes();
    let lb = lower.as_bytes();
    let nb = name.as_bytes();
    let mut i = 0;
    while i + nb.len() <= lb.len() {
        if &lb[i..i + nb.len()] == nb {
            let before_ok = i == 0 || lb[i - 1].is_ascii_whitespace();
            let mut j = i + nb.len();
            while j < lb.len() && lb[j].is_ascii_whitespace() {
                j += 1;
            }
            if before_ok && j < lb.len() && lb[j] == b'=' {
                j += 1;
                while j < lb.len() && lb[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    let q = bytes[j];
                    let start = j + 1;
                    if let Some(end) = bytes[start..].iter().position(|&b| b == q) {
                        return Some(decode_entities(&attrs[start..start + end]));
                    }
                    return None;
                }
                let start = j;
                let mut end = j;
                while end < bytes.len()
                    && !lb[end].is_ascii_whitespace()
                    && lb[end] != b'>'
                    && lb[end] != b'/'
                {
                    end += 1;
                }
                return Some(decode_entities(&attrs[start..end]));
            }
        }
        i += 1;
    }
    None
}

fn entity_char(ent: &str) -> Option<char> {
    match ent {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" | "#39" => Some('\''),
        "nbsp" => Some(' '),
        _ => {
            let num = ent.strip_prefix('#')?;
            let code = if let Some(hex) = num.strip_prefix('x').or_else(|| num.strip_prefix('X')) {
                u32::from_str_radix(hex, 16).ok()?
            } else {
                num.parse::<u32>().ok()?
            };
            char::from_u32(code).filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        }
    }
}

fn decode_entities(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            let limit = bytes.len().min(i + 14);
            if let Some(semi) = bytes[i + 1..limit].iter().position(|&b| b == b';') {
                let ent = &input[i + 1..i + 1 + semi];
                if let Some(ch) = entity_char(ent) {
                    out.push(ch);
                    i += semi + 2;
                    continue;
                }
            }
        }
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_chars(s: &str, max: usize) -> (String, bool) {
    let mut out = String::new();
    let mut cut = false;
    for (i, ch) in s.chars().enumerate() {
        if i >= max {
            cut = true;
            break;
        }
        out.push(ch);
    }
    (out, cut)
}

fn extract_title(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let Some(start) = lower.find("<title") else {
        return String::new();
    };
    let after = &lower[start + 6..];
    if !after.starts_with(['>', ' ', '\t', '\r', '\n']) {
        return String::new();
    }
    let Some(gt) = lower[start..].find('>') else {
        return String::new();
    };
    let content_start = start + gt + 1;
    let Some(end) = lower[content_start..].find("</title") else {
        return String::new();
    };
    let raw = &html[content_start..content_start + end];
    let clean = collapse_ws(&decode_entities(raw));
    truncate_chars(&clean, 160).0
}

fn push_line(
    lines: &mut Vec<PreviewLine>,
    kind: PreviewLineKind,
    text: String,
    truncated: &mut bool,
) {
    if lines.len() >= PREVIEW_MAX_LINES {
        *truncated = true;
        return;
    }
    let text = text.trim_end();
    if text.trim().is_empty() {
        return;
    }
    let (text, cut) = truncate_chars(text, PREVIEW_MAX_LINE_CHARS);
    if cut {
        *truncated = true;
    }
    lines.push(PreviewLine { kind, text });
}

fn flush_cur(
    lines: &mut Vec<PreviewLine>,
    cur: &mut String,
    kind: PreviewLineKind,
    href: &mut Option<String>,
    in_pre: bool,
    truncated: &mut bool,
) {
    if lines.len() >= PREVIEW_MAX_LINES {
        if !cur.trim().is_empty() {
            *truncated = true;
        }
        cur.clear();
        href.take();
        return;
    }
    let raw = std::mem::take(cur);
    let link = href.take();
    for part in raw.split('\n') {
        let text = if in_pre {
            part.trim_end().to_string()
        } else {
            part.trim().to_string()
        };
        if text.is_empty() {
            continue;
        }
        if lines.len() >= PREVIEW_MAX_LINES {
            *truncated = true;
            break;
        }
        let text = if let Some(h) = &link {
            format!("{} → {}", text, h)
        } else {
            text
        };
        push_line(
            lines,
            if link.is_some() {
                PreviewLineKind::Link
            } else {
                kind
            },
            text,
            truncated,
        );
    }
}

fn find_tag_end(s: &str, start_after_lt: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = start_after_lt;
    let mut quote = 0u8;
    while i < bytes.len() {
        let b = bytes[i];
        if quote != 0 {
            if b == quote {
                quote = 0;
            }
        } else if b == b'"' || b == b'\'' {
            quote = b;
        } else if b == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn is_block_close(name: &str) -> bool {
    matches!(
        name,
        "p" | "div"
            | "li"
            | "ul"
            | "ol"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "section"
            | "article"
            | "header"
            | "footer"
            | "main"
            | "nav"
            | "aside"
            | "form"
            | "fieldset"
            | "table"
            | "thead"
            | "tbody"
            | "tr"
            | "blockquote"
            | "pre"
            | "figure"
            | "figcaption"
            | "dl"
            | "dt"
            | "dd"
            | "address"
            | "details"
            | "summary"
            | "dialog"
            | "body"
    )
}

fn is_raw_skip(name: &str) -> bool {
    matches!(name, "script" | "style" | "head" | "svg" | "template")
}

/// Render HTML to readable lines without running scripts or loading assets.
pub fn render_html(html: &str) -> (String, Vec<PreviewLine>, bool) {
    let title = extract_title(html);
    let mut lines: Vec<PreviewLine> = Vec::new();
    let mut cur = String::new();
    let mut href: Option<String> = None;
    let mut in_pre: usize = 0;
    let mut heading: usize = 0;
    let mut truncated = false;
    let mut skip_raw: Option<String> = None;
    let mut i = 0;
    let bytes = html.as_bytes();
    while i < bytes.len() {
        if lines.len() >= PREVIEW_MAX_LINES {
            truncated = true;
            break;
        }
        if let Some(tag) = skip_raw.clone() {
            let needle = format!("</{}", tag);
            let Some(rel) = find_ci(&html[i..], &needle) else {
                break;
            };
            let close_start = i + rel;
            let after = &html[close_start..];
            if let Some(gt) = after.find('>') {
                i = close_start + gt + 1;
            } else {
                i = bytes.len();
            }
            skip_raw = None;
            continue;
        }
        if html[i..].starts_with("<!--") {
            if let Some(rel) = html[i + 4..].find("-->") {
                i = i + 4 + rel + 3;
            } else {
                break;
            }
            continue;
        }
        if bytes[i] == b'<' {
            let Some(end) = find_tag_end(html, i + 1) else {
                let rest = decode_entities(&html[i..]);
                cur.push_str(&collapse_ws(&rest));
                break;
            };
            let tag = html[i + 1..end].trim();
            if tag.starts_with('!') || tag.starts_with('?') {
                i = end + 1;
                continue;
            }
            let closing = tag.starts_with('/');
            let body = tag.trim_start_matches('/').trim_start();
            let raw_name = tag_name(body);
            let name = raw_name.to_ascii_lowercase();
            let attrs = body.get(raw_name.len()..).unwrap_or("");
            if closing {
                match name.as_str() {
                    "a" => {
                        flush_cur(
                            &mut lines,
                            &mut cur,
                            PreviewLineKind::Text,
                            &mut href,
                            in_pre > 0,
                            &mut truncated,
                        );
                    }
                    "pre" => {
                        flush_cur(
                            &mut lines,
                            &mut cur,
                            PreviewLineKind::Text,
                            &mut href,
                            in_pre > 0,
                            &mut truncated,
                        );
                        in_pre = in_pre.saturating_sub(1);
                    }
                    n if n.starts_with('h') && n.len() == 2 && n.as_bytes()[1].is_ascii_digit() => {
                        flush_cur(
                            &mut lines,
                            &mut cur,
                            PreviewLineKind::Heading,
                            &mut href,
                            in_pre > 0,
                            &mut truncated,
                        );
                        heading = heading.saturating_sub(1);
                    }
                    "td" | "th" => {
                        if !cur.ends_with("  ") && !cur.is_empty() {
                            cur.push_str("  ");
                        }
                    }
                    n if is_block_close(n) => {
                        let kind = if heading > 0 {
                            PreviewLineKind::Heading
                        } else {
                            PreviewLineKind::Text
                        };
                        flush_cur(
                            &mut lines,
                            &mut cur,
                            kind,
                            &mut href,
                            in_pre > 0,
                            &mut truncated,
                        );
                    }
                    _ => {}
                }
                i = end + 1;
                continue;
            }
            if name == "title" {
                // The title is extracted above; drop the head/title text here.
                if let Some(rel) = find_ci(&html[end + 1..], "</title") {
                    let after = end + 1 + rel;
                    if let Some(gt) = html[after..].find('>') {
                        i = after + gt + 1;
                    } else {
                        i = bytes.len();
                    }
                } else {
                    i = bytes.len();
                }
                continue;
            }
            if is_raw_skip(&name) {
                skip_raw = Some(name);
                i = end + 1;
                continue;
            }
            match name.as_str() {
                "a" => {
                    if let Some(h) = attr_value(attrs, "href") {
                        let clean = h.trim();
                        if !clean.is_empty()
                            && !clean.to_ascii_lowercase().starts_with("javascript:")
                            && !clean.to_ascii_lowercase().starts_with("data:")
                        {
                            href = Some(truncate_chars(clean, 100).0);
                        }
                    }
                }
                "br" | "hr" => {
                    flush_cur(
                        &mut lines,
                        &mut cur,
                        if heading > 0 {
                            PreviewLineKind::Heading
                        } else {
                            PreviewLineKind::Text
                        },
                        &mut href,
                        in_pre > 0,
                        &mut truncated,
                    );
                }
                "li" => {
                    flush_cur(
                        &mut lines,
                        &mut cur,
                        PreviewLineKind::Text,
                        &mut href,
                        in_pre > 0,
                        &mut truncated,
                    );
                    cur.push_str("• ");
                }
                "pre" => {
                    flush_cur(
                        &mut lines,
                        &mut cur,
                        PreviewLineKind::Text,
                        &mut href,
                        in_pre > 0,
                        &mut truncated,
                    );
                    in_pre += 1;
                }
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    flush_cur(
                        &mut lines,
                        &mut cur,
                        PreviewLineKind::Text,
                        &mut href,
                        in_pre > 0,
                        &mut truncated,
                    );
                    heading += 1;
                }
                "input" => {
                    if let Some(ph) = attr_value(attrs, "placeholder") {
                        let ph = collapse_ws(&ph);
                        if !ph.is_empty() {
                            push_line(
                                &mut lines,
                                PreviewLineKind::Text,
                                format!("[input: {}]", truncate_chars(&ph, 80).0),
                                &mut truncated,
                            );
                        }
                    }
                }
                "img" => {
                    if let Some(alt) = attr_value(attrs, "alt") {
                        let alt = collapse_ws(&alt);
                        if !alt.is_empty() {
                            push_line(
                                &mut lines,
                                PreviewLineKind::Text,
                                format!("[image: {}]", truncate_chars(&alt, 80).0),
                                &mut truncated,
                            );
                        }
                    }
                }
                n if is_block_close(n) => {
                    let kind = if heading > 0 {
                        PreviewLineKind::Heading
                    } else {
                        PreviewLineKind::Text
                    };
                    flush_cur(
                        &mut lines,
                        &mut cur,
                        kind,
                        &mut href,
                        in_pre > 0,
                        &mut truncated,
                    );
                }
                _ => {}
            }
            i = end + 1;
            continue;
        }
        let next_lt = html[i..].find('<').map(|r| i + r).unwrap_or(bytes.len());
        let segment = &html[i..next_lt];
        let decoded = decode_entities(segment);
        if in_pre > 0 {
            cur.push_str(&decoded.replace("\r\n", "\n").replace('\r', "\n"));
        } else {
            let clean = collapse_ws(&decoded);
            if !clean.is_empty() {
                if !cur.is_empty() && !cur.ends_with(' ') && !cur.ends_with('\n') {
                    cur.push(' ');
                }
                cur.push_str(&clean);
            }
        }
        i = next_lt;
    }
    let kind = if heading > 0 {
        PreviewLineKind::Heading
    } else {
        PreviewLineKind::Text
    };
    flush_cur(
        &mut lines,
        &mut cur,
        kind,
        &mut href,
        in_pre > 0,
        &mut truncated,
    );
    (title, lines, truncated)
}

pub(super) fn render_plain(text: &str) -> (Vec<PreviewLine>, bool) {
    let mut lines = Vec::new();
    let mut truncated = false;
    for line in text.lines() {
        if lines.len() >= PREVIEW_MAX_LINES {
            truncated = true;
            break;
        }
        let line = line.trim_end();
        if line.trim().is_empty() {
            continue;
        }
        let (line, cut) = truncate_chars(line, PREVIEW_MAX_LINE_CHARS);
        if cut {
            truncated = true;
        }
        lines.push(PreviewLine {
            kind: PreviewLineKind::Text,
            text: line,
        });
    }
    (lines, truncated)
}
