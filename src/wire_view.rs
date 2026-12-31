//! Host-only WIRE view: the live tail of every PC's wire.log in the shared home.
//!
//! Only the ASUS host reads these files. Other PCs never render the view and
//! never poll the logs.

use std::path::{Path, PathBuf};

/// PCs whose `wires/<pc>/out/wire.log` is read, in display order.
pub const PCS: [&str; 3] = ["asus", "legion", "aw"];
/// Tail lines read per PC file, so one busy PC cannot push out another PC.
pub const TAIL_PER_PC: usize = 80;
/// Lines kept in the merged list (sorted by time).
pub const MAX_LINES: usize = 240;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WireKind {
    Injection,
    Answer,
    Status,
    Toast,
    Info,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WireLine {
    pub pc: String,
    pub time: String,
    pub body: String,
    pub kind: WireKind,
}

/// Shared flock home wire folder on the host: `<home>/flock/home/wires`.
pub fn wire_home() -> PathBuf {
    crate::config::home_dir()
        .join("flock")
        .join("home")
        .join("wires")
}

/// True only on the host (ASUS). The WIRE button and polling stay off elsewhere.
/// Uses the given machine name, or this PC's hostname when it is empty.
pub fn is_host(machine_name: &str) -> bool {
    let name = machine_name.trim();
    let name = if name.is_empty() {
        crate::config::hostname()
    } else {
        name.to_string()
    };
    name.to_ascii_lowercase().contains("asus")
}

/// Classify one wire.log body into the four wire kinds (plus plain info lines).
pub fn classify(body: &str) -> WireKind {
    let b = body.trim_start();
    let low = b.to_ascii_lowercase();
    if b.starts_with("reply ") {
        WireKind::Answer
    } else if low.contains("kind=status") || low.contains("status/") {
        WireKind::Status
    } else if b.starts_with("toast ") {
        WireKind::Toast
    } else if low.contains("result=sent") || (b.starts_with("target=") && low.contains(" chat=")) {
        WireKind::Injection
    } else {
        WireKind::Info
    }
}

fn parse_line(pc: &str, raw: &str) -> Option<WireLine> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let (time, body) = match s.split_once(' ') {
        Some((first, rest))
            if first.len() == 20
                && first.ends_with('Z')
                && first.as_bytes().get(4) == Some(&b'-') =>
        {
            (first.to_string(), rest.trim().to_string())
        }
        _ => (String::new(), s.to_string()),
    };
    if body.is_empty() {
        return None;
    }
    Some(WireLine {
        pc: pc.to_string(),
        kind: classify(&body),
        time,
        body,
    })
}

/// Read all three `wire.log` files, merge them by UTC time and keep the last
/// `MAX_LINES` lines in chronological order.
pub fn load_lines(wire_dir: &Path) -> Vec<WireLine> {
    let mut all: Vec<(String, usize, usize, WireLine)> = Vec::new();
    for (pi, pc) in PCS.iter().enumerate() {
        let path = wire_dir.join(pc).join("out").join("wire.log");
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        let start = lines.len().saturating_sub(TAIL_PER_PC);
        for (i, raw) in lines[start..].iter().enumerate() {
            if let Some(wl) = parse_line(pc, raw) {
                let key = wl.time.clone();
                all.push((key, pi, i, wl));
            }
        }
    }
    all.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let keep = all.len().saturating_sub(MAX_LINES);
    all.into_iter().skip(keep).map(|(_, _, _, l)| l).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_the_four_kinds() {
        assert_eq!(
            classify("target=aw chat='Message Buffy' file=line-1.md result=sent window='x'"),
            WireKind::Injection
        );
        assert_eq!(
            classify("reply target=asus pc=aw file=toast-1.md result=toast title='AW Buffy'"),
            WireKind::Answer
        );
        assert_eq!(
            classify(
                "toast target=asus file=status/aw.txt kind=status open=buffdeck title='Status'"
            ),
            WireKind::Status
        );
        assert_eq!(
            classify("toast target=asus file=toast-1.md kind=toast open=chat result=shown"),
            WireKind::Toast
        );
        assert_eq!(classify("watch kind=events folder=/x"), WireKind::Info);
    }

    #[test]
    fn parses_time_and_pc() {
        let l = parse_line(
            "legion",
            "2026-12-29T00:20:30Z target=legion chat='Message Buffy' file=line-1.md result=sent",
        )
        .unwrap();
        assert_eq!(l.pc, "legion");
        assert_eq!(l.time, "2026-12-29T00:20:30Z");
        assert_eq!(l.kind, WireKind::Injection);
    }

    #[test]
    fn host_is_asus_only() {
        assert!(is_host("ASUS-TUF-Z790"));
        assert!(!is_host("Legion"));
        assert!(!is_host("AW"));
    }
}
