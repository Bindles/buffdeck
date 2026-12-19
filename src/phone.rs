//! OpenSSH forced command. Treat SSH_ORIGINAL_COMMAND as data, never a shell script.
use crate::worker_queue as queue;

enum Request<'a> {
    Help,
    Status,
    Cancel(&'a str),
    Send(String, &'a str),
}

const HELP: &str = "BuffDeck phone: status | send <target> <prompt> | cancel <id> | help\ntargets: enabled non-Freebuff worker slots (opencode, kilo, antigravity, luna, local, heavy, support)\ndelivery needs BuffDeck running with the target slot enabled";

fn parse(raw: &str) -> Result<Request<'_>, String> {
    let raw = raw.trim();
    if raw == "help" {
        return Ok(Request::Help);
    }
    if raw == "status" {
        return Ok(Request::Status);
    }
    if let Some(id) = raw.strip_prefix("cancel ")
        && !id.is_empty()
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Ok(Request::Cancel(id));
    }
    if let Some((target, text)) = raw.strip_prefix("send ").and_then(|s| s.split_once(' '))
        && !text.trim().is_empty()
    {
        if text.chars().count() > queue::MAX_WORKER_TEXT {
            return Err("Prompt exceeds 8000 characters. Split it before sending.".into());
        }
        return Ok(Request::Send(queue::canonical_target(target)?, text));
    }
    Err("Use status, send <provider> <prompt>, cancel <job-id>, or help".into())
}

fn handle(raw: &str) -> Result<String, String> {
    let now = crate::util::now_ms();
    match parse(raw)? {
        Request::Help => Ok(HELP.into()),
        Request::Status => {
            let jobs = queue::jobs();
            let pending = jobs.iter().filter(|j| j.is_pending()).count();
            let mut lines = vec![format!("{pending} pending")];
            // Keep prompts, paths and diagnostic messages off phone notifications.
            for j in jobs.iter().rev().take(8) {
                lines.push(format!("{} {} {}", j.id, j.target, j.status));
            }
            Ok(lines.join("\n"))
        }
        Request::Cancel(id) => {
            if queue::cancel(id, now) {
                Ok(format!("Cancelled {id}"))
            } else {
                Err("Job is no longer pending or does not exist".into())
            }
        }
        Request::Send(target, text) => {
            queue::resolve_target(&target, &crate::config::load_settings().provider_slots)?;
            let job = queue::enqueue(&target, text, now)?;
            Ok(format!(
                "Queued {} for {}. Delivery requires BuffDeck running.",
                job.id, job.target
            ))
        }
    }
}

pub fn run() -> i32 {
    match handle(&std::env::var("SSH_ORIGINAL_COMMAND").unwrap_or_default()) {
        Ok(reply) => {
            println!("{reply}");
            0
        }
        Err(message) => {
            eprintln!("{message}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_worker_commands_are_accepted() {
        for req in [
            "",
            "status; ls",
            "cancel w1 extra",
            "send kilo  ",
            "send all hi",
            "send freebuff hi",
            "send desktop hi",
            "send reserved hi",
            "worker clear",
            "help; ls",
            "help now",
        ] {
            assert!(parse(req).is_err(), "{req}");
        }
        assert!(matches!(parse("help"), Ok(Request::Help)));
        assert!(matches!(parse("  status  "), Ok(Request::Status)));
        assert!(parse(&format!("send kilo {}", "x".repeat(8001))).is_err());
        assert!(matches!(
            parse("cancel w123-1"),
            Ok(Request::Cancel("w123-1"))
        ));
        for alias in [
            "heavy",
            "support",
            "junie",
            "local",
            "antigravity",
            "opencode",
            "kilo",
        ] {
            let message = format!("send {alias} test $HOME;\nstatus");
            assert!(matches!(
                parse(&message),
                Ok(Request::Send(_, "test $HOME;\nstatus"))
            ));
        }
    }
}
