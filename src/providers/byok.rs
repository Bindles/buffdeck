//! Local / BYOK slot: an explicitly configured local CLI command. The command
//! is split without a shell, so no pipes, redirects, or substitutions run.

use super::{LaunchContext, LaunchDecision, LaunchKind, LaunchSpec, split_command};

pub fn launch_decision(
    slot: &super::ProviderSlot,
    cwd: &str,
    ctx: &LaunchContext,
) -> LaunchDecision {
    let raw = slot.command_override.trim();
    if raw.is_empty() {
        return LaunchDecision::Refused(
            "Set a Local/BYOK command in CONFIG → ACCOUNTS (for example: ollama run llama3.2)."
                .into(),
        );
    }
    let Some((program, args)) = split_command(raw) else {
        return LaunchDecision::Refused("Local/BYOK command has an unclosed quote.".into());
    };
    let mut env = super::isolated_xdg_env(slot.provider, &ctx.buffdeck_home);
    env.push(("BUFFDECK_AGENT".into(), "local".into()));
    env.push((
        "BUFFDECK_HOME".into(),
        ctx.buffdeck_home.to_string_lossy().to_string(),
    ));
    LaunchDecision::Launch(LaunchSpec {
        kind: LaunchKind::Pty,
        program: program.into(),
        args,
        env,
        cwd: cwd.to_string(),
        warnings: vec![
            "Local/BYOK runs your own command. BuffDeck does not store or read API keys for it; keep keys in your local tool's own config."
                .into(),
        ],
    })
}
