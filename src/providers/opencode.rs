//! OpenCode adapter: official `opencode` CLI in an isolated profile folder.

use super::{
    LaunchContext, LaunchDecision, LaunchKind, LaunchSpec, find_on_path, isolated_xdg_env,
};

pub fn launch_decision(
    slot: &super::ProviderSlot,
    cwd: &str,
    ctx: &LaunchContext,
) -> LaunchDecision {
    let Some(program) = find_on_path("opencode", &ctx.path_env, &ctx.path_extra) else {
        return LaunchDecision::Refused(
            "OpenCode CLI not found. Install the official OpenCode client and put `opencode` on PATH, or use the Local/BYOK slot."
                .into(),
        );
    };
    let mut env = isolated_xdg_env(slot.provider, &ctx.buffdeck_home);
    env.push(("BUFFDECK_AGENT".into(), "opencode".into()));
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
            "OpenCode free models are promotional and change weekly. Free access needs an OpenCode client; do not call the free API directly. Confirm the third-party PTY-host rule before enabling free Zen, otherwise use BYOK/local."
                .into(),
            format!("Model hint: {}", slot.model_preference),
        ],
    })
}
