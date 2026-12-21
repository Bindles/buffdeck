use super::*;

/// What a provider can do inside BuffDeck's own tool loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProviderCaps {
    /// Can be driven by BuffDeck's native tool loop (`buffdeck-msg tool run`)
    /// over an OpenAI-compatible API (Kilo gateway, Local BYOK endpoint).
    pub native_tool_loop: bool,
    /// Can use BuffDeck's computer-use bridge with explicit opt-in flags
    /// (`--allow-computer`). Never enabled automatically.
    pub computer_use: bool,
    /// Runs as an interactive CLI/GUI that the human drives. BuffDeck never
    /// sends tool calls into it.
    pub interactive_only: bool,
    /// Official Freebuff app: human-started only, never auto-targeted.
    pub freebuff: bool,
}

/// Capability flags per provider. These describe BuffDeck's own bridges, not
/// what the provider's own app can do.
pub fn capabilities(id: ProviderId) -> ProviderCaps {
    let none = ProviderCaps {
        native_tool_loop: false,
        computer_use: false,
        interactive_only: false,
        freebuff: false,
    };
    match id {
        ProviderId::Kilo | ProviderId::LocalByok => ProviderCaps {
            native_tool_loop: true,
            computer_use: true,
            interactive_only: false,
            freebuff: false,
        },
        ProviderId::FreebuffCli | ProviderId::FreebuffDesktop => ProviderCaps {
            native_tool_loop: false,
            computer_use: false,
            interactive_only: true,
            freebuff: true,
        },
        ProviderId::OpenCode | ProviderId::Antigravity | ProviderId::JunieLite => ProviderCaps {
            native_tool_loop: false,
            computer_use: false,
            interactive_only: true,
            freebuff: false,
        },
        ProviderId::Reserved => none,
    }
}

/// One-line capability legend shown under the preset selector.
pub fn capabilities_line() -> String {
    let native: Vec<&str> = ProviderId::ALL
        .iter()
        .filter(|p| capabilities(**p).native_tool_loop)
        .map(|p| match p {
            ProviderId::Kilo => "Kilo",
            ProviderId::LocalByok => "Local BYOK",
            other => other.alias(),
        })
        .collect();
    format!(
        "Native tool loop + computer-use (opt-in, default off): {} · Provider CLIs: interactive only · Freebuff Desktop: 1 max, human-started only",
        native.join(", ")
    )
}
