//! Antigravity CLI adapter: official CLI in an isolated profile folder.
//! Quota wording and login flow must be verified by the live spike.

use super::{
    LaunchContext, LaunchDecision, LaunchKind, LaunchSpec, find_on_path, isolated_xdg_env,
};

pub fn launch_decision(
    slot: &super::ProviderSlot,
    cwd: &str,
    ctx: &LaunchContext,
) -> LaunchDecision {
    let program = ["antigravity", "antigravity-cli", "agy"]
        .iter()
        .find_map(|name| find_on_path(name, &ctx.path_env, &ctx.path_extra));
    let Some(program) = program else {
        return LaunchDecision::Refused(
            "Antigravity CLI not found. Install the official Google Antigravity CLI and put it on PATH (checked 2026-12-18; command name may change)."
                .into(),
        );
    };
    let mut env = isolated_xdg_env(slot.provider, &ctx.buffdeck_home);
    env.push(("BUFFDECK_AGENT".into(), "antigravity".into()));
    env.push((
        "BUFFDECK_HOME".into(),
        ctx.buffdeck_home.to_string_lossy().to_string(),
    ));
    LaunchDecision::Launch(LaunchSpec {
        kind: LaunchKind::Pty,
        program,
        args: Vec::new(),
        env,
        cwd: cwd.to_string(),
        warnings: vec![
            "Antigravity personal quota is unpublished and refreshed weekly. Verify login, live quota, and terms in a temporary home before relying on it; 1 slot max."
                .into(),
            format!("Model hint: {}", slot.model_preference),
        ],
    })
}
