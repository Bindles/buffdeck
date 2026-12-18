//! Kilo Code adapter: official CLI with Auto Free routing in an isolated folder.

use super::{
    LaunchContext, LaunchDecision, LaunchKind, LaunchSpec, find_on_path, isolated_xdg_env,
};

pub fn launch_decision(
    slot: &super::ProviderSlot,
    cwd: &str,
    ctx: &LaunchContext,
) -> LaunchDecision {
    let program = ["kilo", "kilocode"]
        .iter()
        .find_map(|name| find_on_path(name, &ctx.path_env, &ctx.path_extra));
    let Some(program) = program else {
        return LaunchDecision::Refused(
            "Kilo Code CLI not found. Install the official Kilo CLI and put `kilo` on PATH.".into(),
        );
    };
    let mut env = isolated_xdg_env(slot.provider, &ctx.buffdeck_home);
    env.push(("BUFFDECK_AGENT".into(), "kilo".into()));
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
            "Kilo Auto Free: some free models log data for training. Do not paste secrets into free-routed chats. One account per person; 1 Kilo slot max."
                .into(),
            format!("Model hint: {}", slot.model_preference),
        ],
    })
}
