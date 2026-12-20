//! `buffdeck-msg flow ...`: standalone Flowkit workflow kit bridge.

use serde_json::Value;

/// Args for `buffdeck-msg flow ...`: no args shows the kit help.
fn flow_args_or_help(args: &[String]) -> Vec<String> {
    if args.is_empty() {
        vec!["--help".to_string()]
    } else {
        args.to_vec()
    }
}

/// Terminal text for Flowkit stdout: pass text through and add only the
/// missing trailing newline (`--json` stays one valid JSON object).
fn flow_stdout_text(text: &str) -> String {
    if text.is_empty() || text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{}\n", text)
    }
}

/// `--json` errors from Flowkit are a JSON object on stdout; keep them
/// machine-readable on stdout instead of prefixing them on stderr.
fn flow_error_goes_to_stdout(args: &[&str], stdout: &str) -> bool {
    args.contains(&"--json") && serde_json::from_str::<Value>(stdout.trim()).is_ok()
}

/// `buffdeck-msg flow ...`: run the standalone Flowkit CLI locally in the
/// current folder. Works with BuffDeck closed; `--json` output is untouched.
pub(super) fn flow_cli(args: &[String]) -> i32 {
    let owned = flow_args_or_help(args);
    let refs: Vec<&str> = owned.iter().map(|s| s.as_str()).collect();
    match crate::flowkit::run_flow_cli_status(&refs) {
        Ok((true, stdout, _)) => {
            print!("{}", flow_stdout_text(&stdout));
            0
        }
        Ok((false, stdout, stderr)) => {
            if flow_error_goes_to_stdout(&refs, &stdout) {
                print!("{}", flow_stdout_text(stdout.trim()));
            } else {
                let msg = if stderr.trim().is_empty() {
                    stdout.trim()
                } else {
                    stderr.trim()
                };
                eprintln!("buffdeck-msg: {}", msg);
            }
            1
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}

#[cfg(test)]
mod flow_cli_tests {
    use super::*;
    use crate::msg_cli::help::FLOW_HELP;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn flow_help_lists_the_kit_commands_and_examples() {
        let help = FLOW_HELP.join("\n");
        assert!(help.contains("buffdeck-msg flow <command> [args...]"));
        assert!(help.contains("works with BuffDeck closed"));
        assert!(help.contains("flow status --json"));
        assert!(help.contains("flow prompt grill"));
        assert!(help.contains("flow implement"));
        assert!(help.contains("flow --help"));
    }

    #[test]
    fn flow_args_default_to_kit_help_and_keep_given_args() {
        assert_eq!(flow_args_or_help(&[]), vec!["--help".to_string()]);
        let given = args(&["status", "--json"]);
        assert_eq!(flow_args_or_help(&given), given);
    }

    #[test]
    fn flow_json_errors_stay_machine_readable_on_stdout() {
        let json = "{\"ok\": false, \"error\": \"blocked\"}";
        assert!(flow_error_goes_to_stdout(&["implement", "--json"], json));
        assert!(flow_error_goes_to_stdout(
            &["ticket", "set", "--json"],
            "  {\"ok\":false}  "
        ));
        assert!(!flow_error_goes_to_stdout(&["implement"], json));
        assert!(!flow_error_goes_to_stdout(
            &["implement", "--json"],
            "usage: flow.py"
        ));
    }

    #[test]
    fn flow_stdout_text_adds_only_a_missing_newline() {
        assert_eq!(flow_stdout_text(""), "");
        assert_eq!(flow_stdout_text("ok\n"), "ok\n");
        assert_eq!(flow_stdout_text("ok"), "ok\n");
        assert_eq!(flow_stdout_text("{\"ok\":true}"), "{\"ok\":true}\n");
        assert_eq!(flow_stdout_text("a\nb\n"), "a\nb\n");
    }
}
