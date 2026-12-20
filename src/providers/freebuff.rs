//! Freebuff adapters: official CLI in a passive PTY, read-only Desktop
//! monitor. Freebuff is human-started only; this module never automates it.

use super::{
    FAIR_USE_WARNING, LaunchContext, LaunchDecision, LaunchKind, LaunchSpec, ProviderId,
    ProviderSlot, find_on_path,
};
use std::path::PathBuf;

fn freebuff_binary(ctx: &LaunchContext) -> Option<PathBuf> {
    if let Ok(v) = std::env::var("BUFFDECK_CLI_BIN")
        && !v.trim().is_empty()
        && std::path::Path::new(v.trim()).is_file()
    {
        return Some(PathBuf::from(v.trim()));
    }
    find_on_path("freebuff", &ctx.path_env, &ctx.path_extra)
}

/// Official Freebuff CLI. Refuses to start without the fair-use checkbox.
pub fn launch_decision_cli(slot: &ProviderSlot, cwd: &str, ctx: &LaunchContext) -> LaunchDecision {
    if slot.provider != ProviderId::FreebuffCli {
        return LaunchDecision::Refused("not the Freebuff CLI slot".into());
    }
    if !ctx.freebuff_ack {
        return LaunchDecision::Refused(
            "Acknowledge the Freebuff fair-use warning in CONFIG → ACCOUNTS before signing in or launching. One Freebuff CLI account only; extra accounts are unfair, break the terms, and can be suspended."
                .into(),
        );
    }
    let Some(program) = freebuff_binary(ctx) else {
        return LaunchDecision::Refused(
            "Freebuff CLI not found. Install it from CONFIG or put `freebuff` on PATH.".into(),
        );
    };
    let mut env = vec![("BUFFDECK_AGENT".to_string(), "freebuff".to_string())];
    env.push((
        "BUFFDECK_HOME".to_string(),
        ctx.buffdeck_home.to_string_lossy().to_string(),
    ));
    LaunchDecision::Launch(LaunchSpec {
        kind: LaunchKind::Pty,
        program,
        args: Vec::new(),
        env,
        cwd: cwd.to_string(),
        warnings: vec![
            FAIR_USE_WARNING.to_string(),
            "Freebuff CLI is interactive only. Type prompts yourself; away/night/auto-dispatch never send to Freebuff.".to_string(),
            super::model_hint_line(slot),
        ],
    })
}

/// Read-only Desktop monitor. No process is ever spawned for Desktop.
pub fn launch_decision_desktop(slot: &ProviderSlot) -> LaunchDecision {
    if slot.provider != ProviderId::FreebuffDesktop {
        return LaunchDecision::Refused("not the Freebuff Desktop slot".into());
    }
    LaunchDecision::Launch(LaunchSpec {
        kind: LaunchKind::ReadOnlyDesktop,
        program: PathBuf::new(),
        args: Vec::new(),
        env: Vec::new(),
        cwd: String::new(),
        warnings: vec![
            "Freebuff Desktop is a read-only monitor. BuffDeck never changes Desktop sign-in files, never starts Desktop sessions, and never allows 2 Desktop accounts."
                .to_string(),
        ],
    })
}
