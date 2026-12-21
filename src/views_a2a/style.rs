pub(super) fn kind_color(kind: &str, p: &crate::theme::Palette) -> u32 {
    match kind {
        "ask" => p.amber,
        "task" => p.cyan,
        "directive" => p.violet,
        "status" => p.lime,
        _ => p.muted,
    }
}

pub(super) fn priority_color(priority: &str, p: &crate::theme::Palette) -> u32 {
    match priority {
        "urgent" => p.rose,
        "high" => p.amber,
        "low" => p.muted,
        _ => p.cyan,
    }
}

pub(super) fn short_date(raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return "-".into();
    }
    let chars: Vec<char> = raw.chars().collect();
    if chars.len() >= 16 && (chars[10] == 'T' || chars[10] == ' ') {
        let date: String = chars[..10].iter().collect();
        let time: String = chars[11..16].iter().collect();
        format!("{} {}", date, time)
    } else {
        chars.into_iter().take(16).collect()
    }
}
