//! Verify command guard and runner for build tasks.

use super::*;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

/// Tail helper: keep the last `max` characters (errors matter most).
fn tail_chars(s: &str, max: usize) -> String {
    let count = s.chars().count();
    if count <= max {
        return s.to_string();
    }
    let skip = count - max;
    let tail: String = s.chars().skip(skip).collect();
    format!("…{}", tail)
}

/// Common automation-danger patterns rejected in verify commands. This is a
/// guard against obvious accidents, not a sandbox: only run builds and verify
/// commands you trust.
pub fn verify_block_reason(command: &str) -> Option<&'static str> {
    let lower = crate::control::collapse_text(command).to_ascii_lowercase();
    let norm = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    const BLOCKED: &[(&str, &str)] = &[
        ("git push", "git push is not allowed"),
        ("git reset", "git reset is not allowed"),
        ("git clean", "git clean is not allowed"),
        ("git rebase", "git rebase is not allowed"),
        ("git checkout", "git checkout is not allowed"),
        ("git restore", "git restore is not allowed"),
        ("git switch", "git switch is not allowed"),
        ("git commit", "git commit is not allowed"),
        ("git tag", "git tag is not allowed"),
        ("rm -rf", "recursive force delete is not allowed"),
        ("rm -fr", "recursive force delete is not allowed"),
        ("rm -r -f", "recursive force delete is not allowed"),
        ("rm -f -r", "recursive force delete is not allowed"),
        ("rm --recursive", "recursive delete is not allowed"),
        ("sudo", "sudo is not allowed"),
        ("doas", "doas is not allowed"),
        ("pkexec", "pkexec is not allowed"),
        ("mkfs", "mkfs is not allowed"),
        ("dd if=", "dd is not allowed"),
        ("shutdown", "shutdown is not allowed"),
        ("reboot", "reboot is not allowed"),
        ("poweroff", "poweroff is not allowed"),
        ("deploy", "deploy commands are not allowed"),
        ("publish", "publish commands are not allowed"),
        ("docker push", "docker push is not allowed"),
        ("kubectl", "kubectl is not allowed"),
        ("terraform apply", "terraform apply is not allowed"),
        ("terraform destroy", "terraform destroy is not allowed"),
        ("helm upgrade", "helm upgrade is not allowed"),
        ("chmod -r 777", "chmod -R 777 is not allowed"),
        (":(){", "fork bomb is not allowed"),
    ];
    for (needle, why) in BLOCKED {
        if norm.contains(needle) {
            return Some(why);
        }
    }
    if norm.contains("rm ") && (norm.contains(" -rf") || norm.contains(" -fr")) {
        return Some("recursive force delete is not allowed");
    }
    None
}

#[cfg(unix)]
fn kill_process_tree(child: &mut std::process::Child) {
    let pid = child.id();
    if pid > 0 && pid <= i32::MAX as u32 {
        // SAFETY: the child was started with process_group(0), so its pid is
        // also its process group id; a negative pid signals the whole group.
        unsafe {
            libc::kill(-(pid as i32), libc::SIGKILL);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(not(unix))]
fn kill_process_tree(child: &mut std::process::Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Run a task's verify command in `folder`. Output is redacted, trimmed, and
/// capped. A missing folder fails without running anything. Commands that
/// match [`verify_block_reason`] are rejected before the shell starts.
pub fn run_verify(command: &str, folder: &str, timeout_ms: u64) -> VerifyOutcome {
    let command = command.trim();
    if command.is_empty() {
        return VerifyOutcome {
            ok: true,
            output: "no verify command".into(),
        };
    }
    if let Some(why) = verify_block_reason(command) {
        return VerifyOutcome {
            ok: false,
            output: format!("blocked verify command: {}", why),
        };
    }
    let folder = folder.trim();
    if folder.is_empty() || !Path::new(folder).is_dir() {
        let shown = if folder.is_empty() { "(empty)" } else { folder };
        return VerifyOutcome {
            ok: false,
            output: format!("task folder missing: {}", shown),
        };
    }
    let log_path = std::env::temp_dir().join(format!(
        "buffdeck_verify_{}_{}.log",
        std::process::id(),
        crate::util::now_ms()
    ));
    #[cfg(unix)]
    let log_file = {
        use std::os::unix::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&log_path)
    };
    #[cfg(not(unix))]
    let log_file = fs::File::create(&log_path);
    let log = match log_file {
        Ok(f) => f,
        Err(e) => {
            return VerifyOutcome {
                ok: false,
                output: format!("could not create verify log: {}", e),
            };
        }
    };
    let log_err = match log.try_clone() {
        Ok(f) => f,
        Err(e) => {
            let _ = fs::remove_file(&log_path);
            return VerifyOutcome {
                ok: false,
                output: format!("could not create verify log: {}", e),
            };
        }
    };
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("cmd");
        c.arg("/C").arg(command);
        c
    } else {
        let mut c = std::process::Command::new("sh");
        c.arg("-c").arg(command);
        c
    };
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.current_dir(folder)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::from(log))
        .stderr(std::process::Stdio::from(log_err));
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = fs::remove_file(&log_path);
            return VerifyOutcome {
                ok: false,
                output: format!("could not start verify: {}", e),
            };
        }
    };
    let start = Instant::now();
    let mut ok = false;
    let mut timed_out = false;
    let mut wait_err = String::new();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                ok = status.success();
                break;
            }
            Ok(None) => {
                if start.elapsed().as_millis() as u64 >= timeout_ms.max(1) {
                    kill_process_tree(&mut child);
                    timed_out = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                kill_process_tree(&mut child);
                wait_err = format!("verify wait failed: {}", e);
                break;
            }
        }
    }
    let raw = fs::read(&log_path).unwrap_or_default();
    let _ = fs::remove_file(&log_path);
    let text = String::from_utf8_lossy(&raw);
    let mut output = crate::control::redact_secrets(text.trim());
    if timed_out {
        output = format!("timed out after {} ms", timeout_ms.max(1));
    } else if !wait_err.is_empty() {
        output = wait_err;
    } else if output.is_empty() {
        output = if ok {
            "verify passed".into()
        } else {
            "verify failed (no output)".into()
        };
    }
    VerifyOutcome {
        ok,
        output: tail_chars(&output, MAX_VERIFY_OUTPUT),
    }
}
