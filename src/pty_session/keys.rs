/// Translate a key press into terminal bytes.
pub fn encode_key(
    key: &str,
    key_char: Option<&str>,
    ctrl: bool,
    alt: bool,
    shift: bool,
    app_cursor: bool,
) -> Option<Vec<u8>> {
    let mods =
        1 + (if shift { 1 } else { 0 }) + (if alt { 2 } else { 0 }) + (if ctrl { 4 } else { 0 });
    let arrow = |final_ch: &str| -> Vec<u8> {
        if mods > 1 {
            format!("\x1b[1;{}{}", mods, final_ch).into_bytes()
        } else if app_cursor {
            format!("\x1bO{}", final_ch).into_bytes()
        } else {
            format!("\x1b[{}", final_ch).into_bytes()
        }
    };
    let tilde = |code: u32| -> Vec<u8> {
        if mods > 1 {
            format!("\x1b[{};{}~", code, mods).into_bytes()
        } else {
            format!("\x1b[{}~", code).into_bytes()
        }
    };
    match key {
        "enter" => Some(b"\r".to_vec()),
        "escape" => Some(b"\x1b".to_vec()),
        "backspace" => Some(vec![if ctrl { 0x08 } else { 0x7f }]),
        "tab" => Some(if shift {
            b"\x1b[Z".to_vec()
        } else {
            b"\t".to_vec()
        }),
        "up" => Some(arrow("A")),
        "down" => Some(arrow("B")),
        "right" => Some(arrow("C")),
        "left" => Some(arrow("D")),
        "home" => Some(arrow("H")),
        "end" => Some(arrow("F")),
        "pageup" => Some(tilde(5)),
        "pagedown" => Some(tilde(6)),
        "insert" => Some(tilde(2)),
        "delete" => Some(tilde(3)),
        "f1" => Some(b"\x1bOP".to_vec()),
        "f2" => Some(b"\x1bOQ".to_vec()),
        "f3" => Some(b"\x1bOR".to_vec()),
        "f4" => Some(b"\x1bOS".to_vec()),
        "f5" => Some(tilde(15)),
        "f6" => Some(tilde(17)),
        "f7" => Some(tilde(18)),
        "f8" => Some(tilde(19)),
        "f9" => Some(tilde(20)),
        "f10" => Some(tilde(21)),
        "f11" => Some(tilde(23)),
        "f12" => Some(tilde(24)),
        "space" => Some(if ctrl { vec![0x00] } else { b" ".to_vec() }),
        _ => {
            if ctrl {
                let k = key_char.unwrap_or(key);
                let ch = k.chars().next()?;
                let lower = ch.to_ascii_lowercase();
                if lower.is_ascii_lowercase() {
                    return Some(vec![(lower as u8) - b'a' + 1]);
                }
                return match ch {
                    '[' => Some(vec![0x1b]),
                    '\\' => Some(vec![0x1c]),
                    ']' => Some(vec![0x1d]),
                    '^' => Some(vec![0x1e]),
                    '_' => Some(vec![0x1f]),
                    '?' => Some(vec![0x7f]),
                    '@' => Some(vec![0x00]),
                    _ => None,
                };
            }
            let text: String = match key_char {
                Some(s) if !s.is_empty() => s.to_string(),
                _ => key.to_string(),
            };
            if text.is_empty() {
                return None;
            }
            if alt {
                let mut out = vec![0x1b];
                out.extend_from_slice(text.as_bytes());
                return Some(out);
            }
            Some(text.into_bytes())
        }
    }
}
