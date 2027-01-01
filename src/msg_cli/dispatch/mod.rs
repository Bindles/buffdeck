//! Top-level `buffdeck-msg` command dispatch (`cli`).

mod accounts;
mod brain;
mod messaging;
mod setup;

use super::autonomy::autonomy_cli;
use super::autonomy::goal_cli;
use super::autonomy::night_cli;
use super::build::build_cli;
use super::bus::bus_cli;
use super::bus::claims_cli;
use super::bus::coord_cli;
use super::bus::memory_cli;
use super::code::code_cli;
use super::code::worktree_cli;
use super::common::read_ctl_env;
use super::flow::flow_cli;
use super::freecode::freecode_cli;
use super::help::print_help;
use super::mail::a2a_cli;
use super::mail::mail_cli;
use super::mesh::mesh_cli;
use super::one::one_cli;
use super::queue::queue_cli;
use super::task::task_cli;
use super::team::team_cli;
use super::tool::computer_cli;
use super::tool::tool_cli;
use super::worker::handoff_cli;
use super::worker::worker_cli;
use super::workflow::workflow_cli;
use crate::config::MAX_PROFILES;
use accounts::accounts_cli;
use brain::brain_cli;
use messaging::{
    cancel_cli, followup_cli, list_cli, pair_cli, pair_show_cli, reply_cli, retry_cli, send_cli,
    send_now_cli,
};
use setup::{new_project_cli, open_folder_cli, projmap_cli, send_to_pc_cli};

/// Entry point for `buffdeck msg ...` (called by the `buffdeck-msg` wrapper).
pub fn cli(args: &[String]) -> i32 {
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("help");
    if matches!(cmd, "help" | "-h" | "--help" | "?") {
        print_help();
        return 0;
    }
    let rest = if args.len() > 1 { &args[1..] } else { &[][..] };
    // Team management edits settings.json directly, so it works even when BuffDeck
    // is closed. The app reloads teams from disk before it saves settings.
    if cmd == "evidence" {
        return crate::finish::evidence::verify_cli(rest);
    }
    if cmd == "team" {
        return team_cli(rest);
    }
    // Code workspace helpers read the local folder and git directly, so they
    // work even when BuffDeck is closed.
    if cmd == "code" {
        return code_cli(rest);
    }
    if cmd == "worktree" {
        return worktree_cli(rest);
    }
    // Flowkit is a standalone local kit (`flowkit/flow.py`), so its workflow
    // commands run locally and work even when BuffDeck is closed.
    if cmd == "flow" {
        return flow_cli(rest);
    }
    // Native tool calling and the computer bridge work locally and may run
    // with BuffDeck closed (model calls still need network access).
    if matches!(cmd, "tool" | "tools") {
        return tool_cli(rest);
    }
    if cmd == "computer" {
        return computer_cli(rest);
    }
    // Workflow presets live in settings.json, so status and set work even
    // when BuffDeck is closed.
    if cmd == "workflow" {
        return workflow_cli(rest);
    }
    // Goal templates live in a local file, so saving, listing, and removing
    // them works even when BuffDeck is closed.
    if cmd == "goal" {
        return goal_cli(rest);
    }
    // Agent mesh notes are local file operations on the shared bus, so they
    // work for every provider tab even when BuffDeck is closed.
    if cmd == "mesh" {
        return mesh_cli(rest);
    }
    // freecode.sh (freecode) reader is local and read-only, so it works even
    // when BuffDeck is closed.
    if cmd == "freecode" {
        return freecode_cli(rest);
    }
    // ONE thin-slice checks read the folder and text files only, so they work
    // with BuffDeck closed.
    if cmd == "one" {
        return one_cli(rest);
    }
    // Freebuff account → project ownership reads each PC's state and cached
    // peer indexes, so it works with BuffDeck closed.
    if cmd == "accounts" {
        return accounts_cli(rest);
    }
    // Native Buffy control (same as `buffdeck ctl ...`): drive the app and
    // read its state through the loop folder; read/note/ask work closed.
    if cmd == "ctl" {
        return crate::buffy_ctl::cli(rest);
    }
    // agentview (same as `buffdeck agent ...`): one compact JSON read of state.
    if cmd == "agent" {
        return crate::buffy_agent::cli(rest);
    }
    if cmd == "ask-free" {
        return crate::studio::cli(rest);
    }
    if cmd == "phone" {
        return crate::phone::run();
    }
    // Provider worker jobs are stored in a local file, so queueing works even
    // when BuffDeck is closed; the running app drains them into non-Freebuff PTYs.
    if matches!(cmd, "worker" | "workers") {
        return worker_cli(rest);
    }
    // Handoffs for Freebuff (computer-use requests from other agents) also
    // live in a local file, so they queue while BuffDeck is closed.
    if matches!(cmd, "handoff" | "handoffs") {
        return handoff_cli(rest);
    }
    let env = match read_ctl_env() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            return 1;
        }
    };
    let from_slot = std::env::var("BUFFDECK_SLOT")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|n| (1..=MAX_PROFILES).contains(n))
        .map(|n| n - 1);
    // Extra chat tab of the sending CLI (0-based), set by BuffDeck.
    let from_tab = std::env::var("BUFFDECK_TAB")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|n| *n < crate::config::MAX_CHAT_TABS)
        .filter(|n| !crate::config::is_primary_tab(*n))
        .filter(|n| from_slot.is_some_and(|s| crate::config::tab_account(*n) == s));
    match cmd {
        "brain" => brain_cli(&env, rest),
        "queue" | "q" => queue_cli(&env, rest),
        "open-folder" | "openfolder" => open_folder_cli(&env, rest),
        "new-project" | "new_project" | "newproject" => new_project_cli(&env, rest),
        "projmap" | "open-projmap" | "openprojmap" => projmap_cli(&env),
        "send-to-pc" | "sendtopc" => send_to_pc_cli(&env, rest),
        "list" | "ls" | "targets" => list_cli(&env, rest),
        "send" | "ask" => send_cli(&env, rest, cmd, from_slot, from_tab),
        "followup" | "follow" => followup_cli(&env, rest, from_slot, from_tab),
        "pair-show" | "pairshow" => pair_show_cli(&env),
        "pair" => pair_cli(&env, rest),
        "send-now" | "sendnow" => send_now_cli(&env, rest),
        "retry" => retry_cli(&env, rest),
        "cancel" => cancel_cli(&env, rest),
        "reply" => reply_cli(&env, rest, from_slot),
        "night" => night_cli(&env, rest),
        "autonomy" | "autonomous" | "auto" => autonomy_cli(&env, rest),
        "bus" => bus_cli(&env, rest, from_slot),
        "coord" => coord_cli(&env, rest, from_slot),
        "claim" => claims_cli(&env, rest, "claim", from_slot),
        "claims" => claims_cli(&env, rest, "claims", from_slot),
        "unclaim" => claims_cli(&env, rest, "unclaim", from_slot),
        "memory" => memory_cli(&env, rest, from_slot),
        "build" => build_cli(&env, rest, from_slot),
        "task" => task_cli(&env, rest, from_slot),
        "a2a" => a2a_cli(&env, rest),
        "mail" => mail_cli(&env, rest, from_slot),
        other => {
            eprintln!("buffdeck-msg: unknown command '{}'", other);
            print_help();
            1
        }
    }
}
