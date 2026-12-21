//! OpenSSH forced command. Treat SSH_ORIGINAL_COMMAND as data, never a shell script.
use crate::handoff;
use crate::worker_queue as queue;

enum Request<'a> {
    Help,
    Status,
    Cancel(&'a str),
    Send(String, &'a str),
    Handoff(&'a str),
}

const HELP: &str = "BuffDeck phone: status | send <target> <prompt> | cancel <id> | handoff <text> | help\ntargets: enabled non-Freebuff worker slots (opencode, kilo, antigravity, luna, local, heavy, support) or freecode (official interactive CLI)\nhandoff queues a computer-use task for Freebuff; the PC user loads it in WORKBENCH and presses Enter\ndelivery needs BuffDeck running with the target slot enabled";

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
    if let Some(text) = raw.strip_prefix("handoff ")
        && !text.trim().is_empty()
    {
        if text.chars().count() > handoff::MAX_HANDOFF_TEXT {
            return Err("Handoff exceeds 8000 characters. Shorten it before sending.".into());
        }
        return Ok(Request::Handoff(text));
    }
    Err("Use status, send <provider> <prompt>, cancel <job-id>, handoff <text>, or help".into())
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
            lines.push(format!("{} handoffs for Freebuff", handoff::open_count()));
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
            if !queue::is_freecode_target(&target) {
                let settings = crate::config::load_settings();
                queue::resolve_target_for(
                    settings.workflow_preset,
                    &target,
                    &settings.provider_slots,
                )?;
            }
            let job = queue::enqueue(&target, text, now)?;
            Ok(format!(
                "Queued {} for {}. Delivery requires BuffDeck running.",
                job.id, job.target
            ))
        }
        Request::Handoff(text) => {
            let item = handoff::enqueue("phone", text, now)?;
            Ok(format!(
                "Handoff {} saved for Freebuff. It waits in the Freebuff center on the PC.",
                item.id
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
            "handoff",
            "handoff   ",
            "handoff; ls",
            "help; ls",
            "help now",
        ] {
            assert!(parse(req).is_err(), "{req}");
        }
        assert!(matches!(parse("help"), Ok(Request::Help)));
        assert!(matches!(parse("  status  "), Ok(Request::Status)));
        assert!(parse(&format!("send kilo {}", "x".repeat(8001))).is_err());
        assert!(parse(&format!("handoff {}", "x".repeat(8001))).is_err());
        assert!(matches!(
            parse("handoff open the browser and download the invoice"),
            Ok(Request::Handoff(
                "open the browser and download the invoice"
            ))
        ));
        // Handoff text is data: shell symbols are kept as plain words.
        assert!(matches!(
            parse("handoff now; ls"),
            Ok(Request::Handoff("now; ls"))
        ));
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
