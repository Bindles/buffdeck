//! Junie Lite adapter: official interactive CLI, free tier currently runs
//! GPT-6 Luna. No headless/API-key path is promised.

use super::{
    LaunchContext, LaunchDecision, LaunchKind, LaunchSpec, find_on_path, isolated_xdg_env,
};

pub fn launch_decision(
    slot: &super::ProviderSlot,
    cwd: &str,
    ctx: &LaunchContext,
) -> LaunchDecision {
    let Some(program) = find_on_path("junie", &ctx.path_env, &ctx.path_extra) else {
        return LaunchDecision::Refused(
            "Junie CLI not found. Install the official JetBrains Junie CLI and put `junie` on PATH.".into(),
        );
    };
    let mut env = isolated_xdg_env(slot.provider, &ctx.buffdeck_home);
    env.push(("BUFFDECK_AGENT".into(), "luna".into()));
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
            "Junie Lite: choose the Lite preset (GPT-6 Luna / mix.lite) inside the TUI if needed. The offer page said valid until 31 Dec 2026 (checked 2026-12-18; re-verify). Interactive only; 1 slot max."
                .into(),
            format!("Model hint: {}", slot.model_preference),
        ],
    })
}
