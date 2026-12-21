/// Hard slot ceiling on this PC.
pub const MAX_SLOTS: usize = 8;
/// Freebuff allows one CLI account per person on this PC.
pub const MAX_FREEBUFF_CLI: usize = 1;
/// Freebuff Desktop: one account. Two Desktop accounts are never allowed.
pub const MAX_FREEBUFF_DESKTOP: usize = 1;
/// Freebuff CLI + Desktop = at most 2 Freebuff accounts on this PC.
pub const MAX_FREEBUFF_ACCOUNTS: usize = 2;
/// Every other provider gets exactly one slot per PC.
#[allow(dead_code)]
pub const NON_FREEBUFF_SLOT_CAP: usize = 1;
/// Fixed input ids for the Accounts editor.
pub const SLOT_INPUT_IDS: [&str; MAX_SLOTS] = [
    "slot0", "slot1", "slot2", "slot3", "slot4", "slot5", "slot6", "slot7",
];

/// Plain-language fair-use warning shown beside Freebuff sign-in.
pub const FAIR_USE_WARNING: &str = "Freebuff allows one Freebuff CLI account and one Freebuff Desktop account per person. The same account on Desktop and CLI is fine. Using a different account on each platform is risky. Extra free usage is unfair, breaks Freebuff's terms, and can suspend the account. Use one CLI account. BuffDeck never allows 2 Freebuff Desktop accounts. A third-party terminal host such as BuffDeck may itself be viewed as a wrapper, so keep BuffDeck passive and human-started.";
/// Legacy neutral note for the CLI + Desktop pair. Same-account Desktop + CLI
/// needs no warning; see `ACCOUNT_MISMATCH_WARNING` for the risky case. Kept
/// exported for callers and tests; no longer returned by the warning helper.
#[allow(dead_code)]
pub const SIMULTANEOUS_WARNING: &str = "Freebuff CLI and Freebuff Desktop are both signed in. The same Freebuff account on both is fine; a different account on each platform is risky. BuffDeck never signs out Freebuff Desktop for you.";
/// Shown when the signed-in Freebuff CLI account and the signed-in Freebuff
/// Desktop account are different (user direction 2026-12-21: same account is
/// fine, a different account on each platform is risky).
pub const ACCOUNT_MISMATCH_WARNING: &str = "Freebuff Desktop and Freebuff CLI are signed in with different accounts. The same account on both is fine. Using a different account on each platform is risky. Sign in to the same Freebuff account on both, or use one at a time. BuffDeck never signs out Freebuff Desktop for you.";
/// Shown when more than one Freebuff Desktop account is found.
pub const TWO_DESKTOP_WARNING: &str = "CAP EXCEEDED: 2 Freebuff Desktop accounts are signed in. BuffDeck never allows 2 Freebuff Desktop accounts. Sign out the extra account in Freebuff Desktop → Settings → Account now. BuffDeck will not launch or promote any Freebuff slot until you do.";
/// Default model role hints (live models stay editable and are never fetched).
pub const FREEBUFF_MODEL_HINT: &str = "Freebuff top current model";
pub const KILO_MODEL_HINT: &str = "Kilo Auto Free";
pub const ANTIGRAVITY_MODEL_HINT: &str = "Gemini 4 Hydrogen";
pub const OPENCODE_MODEL_HINT: &str = "OpenCode live free roster / BYOK";
pub const JUNIE_MODEL_HINT: &str = "GPT-6 Luna (mix.lite)";
pub const BYOK_MODEL_HINT: &str = "Local model (ollama / llama.cpp / endpoint)";
