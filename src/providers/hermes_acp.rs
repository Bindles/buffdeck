//! Hermes ACP trial: optional, disabled by default, and only for non-Freebuff
//! providers that support ACP (OpenCode and Kilo). Freebuff is never eligible.
//!
//! Research note: Hermes's ACP client is currently Copilot-specific and
//! multi-agent ACP orchestration is an open proposal. This helper only gates
//! the trial; the live spike must prove Hermes can drive `opencode acp` or
//! `kilo acp` before this is wired to launch.

use super::{
    LaunchContext, LaunchDecision, LaunchKind, LaunchSpec, ProviderId, ProviderSlot, find_on_path,
    isolated_xdg_env,
};

/// Hermes trial is off unless the user explicitly enables it.
#[allow(dead_code)]
pub fn default_enabled() -> bool {
    false
}

/// Only non-Freebuff providers with a documented ACP mode are eligible.
#[allow(dead_code)]
pub fn eligible(provider: ProviderId) -> bool {
    matches!(provider, ProviderId::OpenCode | ProviderId::Kilo)
}

/// Build a disabled-by-default trial plan. Never returns a launch spec for
/// Freebuff, the Desktop monitor, Reserved, Junie, or Local/BYOK.
#[allow(dead_code)]
pub fn trial_launch(
    slot: &ProviderSlot,
    cwd: &str,
    ctx: &LaunchContext,
    enabled: bool,
) -> LaunchDecision {
    if !enabled {
        return LaunchDecision::Parked(
            "Hermes ACP trial is off by default. Enable it only after the spike proves Hermes can drive `opencode acp` or `kilo acp`."
                .into(),
        );
    }
    if !eligible(slot.provider) {
        return LaunchDecision::Refused(format!(
            "Hermes trial is only for OpenCode and Kilo (ACP-capable, non-Freebuff); {} is not eligible.",
            slot.label
        ));
    }
    let Some(hermes) = find_on_path("hermes", &ctx.path_env, &ctx.path_extra) else {
        return LaunchDecision::Refused(
            "Hermes Agent is not installed on PATH. Install it in an isolated environment before the trial."
                .into(),
        );
    };
    let acp_arg = match slot.provider {
        ProviderId::OpenCode => "opencode acp",
        ProviderId::Kilo => "kilo acp",
        _ => unreachable!(),
    };
    let mut env = isolated_xdg_env(slot.provider, &ctx.buffdeck_home);
    env.push(("BUFFDECK_AGENT".into(), slot.provider.alias().into()));
    env.push(("BUFFDECK_HERMES_TARGET".into(), acp_arg.to_string()));
    LaunchDecision::Launch(LaunchSpec {
        kind: LaunchKind::Pty,
        program: hermes,
        args: vec!["acp".into()],
        env,
        cwd: cwd.to_string(),
        warnings: vec![
            "Hermes ACP trial is experimental and disabled by default. It never runs Freebuff. Stop and use a direct ACP client if Hermes cannot drive the provider."
                .into(),
        ],
    })
}
