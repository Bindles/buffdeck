//! Opt-in local read of the human-started assignment protocol. Never opens a
//! message attachment, runs a command or writes a claim.
use super::collaboration::{Action, Correlated, Delivery, Message, correlate};
use std::{fs, io::Read, path::Path, time::UNIX_EPOCH};

fn field<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key == name).then(|| value.trim())
        })
}

fn message(id: &str, phase: &str, text: &str, modified: i64) -> Option<Message> {
    if id.is_empty()
        || id.len() > 80
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    {
        return None;
    }
    if text
        .lines()
        .any(|line| line.starts_with("Withdrawn by Astra before claim."))
    {
        return None;
    }
    let reply = phase == "replies";
    let (action, body) = if reply {
        let action = match field(text, "status")? {
            "claimed" => Action::Acknowledge,
            "done" => Action::Result,
            "blocked" => Action::Question,
            "declined" => Action::Reject,
            _ => return None,
        };
        (action, field(text, "proof").unwrap_or("No proof supplied"))
    } else {
        (Action::Request, field(text, "goal")?)
    };
    let at_ms = field(text, "time")
        .and_then(crate::workers::parse_iso_ms)
        .unwrap_or(modified);
    let source = if reply { "Buffy" } else { "Astra" };
    let target = if reply { "Astra" } else { "Buffy" };
    Some(Message {
        id: format!("{id}/{}", if reply { "reply" } else { "request" }),
        task_id: id.to_owned(),
        ticket_id: None,
        from_pc: source.into(),
        to_pc: Some(target.into()),
        at_ms,
        action,
        parent_id: reply.then(|| format!("{id}/request")),
        delivery: if phase == "new" {
            Delivery::Queued
        } else {
            Delivery::Delivered
        },
        purpose: None,
        attachment: None,
        body: body.into(),
        tool_update: false,
    })
}

pub fn load(flock: &Path) -> Result<Correlated, String> {
    let missing = "No Astra inbox found on this PC.";
    let base = flock.canonicalize().map_err(|_| missing)?;
    let inbox = base
        .join("inbox/astra")
        .canonicalize()
        .map_err(|_| missing)?;
    if !inbox.starts_with(&base) {
        return Err("Inbox outside the configured folder.".into());
    }
    let mut records = Vec::new();
    for phase in ["new", "doing", "done", "replies"] {
        let dir = inbox.join(phase);
        if dir.canonicalize().ok().as_ref() != Some(&dir) {
            return Err(format!("Cannot read the {phase} folder."));
        }
        for entry in fs::read_dir(&dir).map_err(|_| "Inbox unavailable.")? {
            let entry = entry.map_err(|_| "Could not list the inbox.")?;
            let path = entry.path();
            if !entry.file_type().is_ok_and(|t| t.is_file())
                || path.extension().is_none_or(|s| s != "md")
            {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let mut text = String::new();
            let Ok(file) = fs::File::open(&path) else {
                continue;
            };
            let time = file
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            if file.take(16384).read_to_string(&mut text).is_err() {
                continue;
            }
            if let Some(m) = message(id, phase, &text, time) {
                records.push(m);
            }
        }
    }
    let mut data = correlate(&records);
    data.map.sort_by_key(|c| std::cmp::Reverse(c.last_at_ms));
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inbox_roundtrip_exposes_only_goal_and_proof() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("inbox/astra");
        for phase in ["new", "doing", "done", "replies"] {
            fs::create_dir_all(dir.join(phase)).unwrap();
        }
        fs::write(
            dir.join("new/work.md"),
            "goal: Report progress\nfacts: hidden",
        )
        .unwrap();
        let first = load(home.path()).unwrap();
        assert_eq!(first.map[0].delivery, Delivery::Queued);
        fs::rename(dir.join("new/work.md"), dir.join("done/work.md")).unwrap();
        fs::write(
            dir.join("replies/work.md"),
            "status: done\nproof: checked a@example.com\nhidden",
        )
        .unwrap();
        let c = load(home.path()).unwrap();
        assert_eq!(c.edges.len(), 1);
        let rows = super::super::collaboration::text_path(&c).join(" ");
        assert!(rows.contains("Report progress") && rows.contains("checked"));
        assert!(!rows.contains("hidden") && !rows.contains("@"));
    }
}
