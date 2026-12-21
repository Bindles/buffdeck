# Workflow presets

A **workflow preset** picks the main driver of the workflow and who does the
automatic heavy and support work. It changes only two things: role routing
(`target_for_role_for`) and the summary shown in CONFIG. The Freebuff account
warning does **not** depend on the preset (user direction 2026-12-21): the
same Freebuff account on Desktop + CLI shows no warning in every preset; a
different account on each platform shows `ACCOUNT_MISMATCH_WARNING`.

Hard caps, the human-started Freebuff gate, and automation opt-ins are the same
in every preset:

- At most **1 Freebuff CLI + 1 Freebuff Desktop** account. **2 Desktop accounts
  are never allowed.**
- Freebuff Desktop + Freebuff CLI on the **same account** is fine and shows no
  warning. Different accounts on each platform show
  `ACCOUNT_MISMATCH_WARNING` (`freebuff_identity_warning`).
- Freebuff CLI and Freebuff Desktop are **human-started only**. Automatic
  pickers (`human_present = false`) never return a Freebuff slot, and
  Freebuff Desktop is never returned at all.
- BuffDeck never launches, signs in, signs out, or types into Freebuff Desktop.
- Freebuff automation stays off unless the fair-use acknowledgement **and** the
  explicit automation opt-in are both on. No preset changes them.
- Presets only change routing. They do not start processes or send prompts.

## The three presets

| Preset | `as_str()` | Main driver | Automatic heavy | Automatic support | CLI + Desktop warning |
| --- | --- | --- | --- | --- | --- |
| Freebuff center (default) | `freebuff_center` | Human-started Freebuff CLI | Kilo → Antigravity → OpenCode → Junie Lite → Local BYOK | OpenCode → Junie Lite → Local BYOK → Kilo → Antigravity | No warning when the same account is signed in on both; `ACCOUNT_MISMATCH_WARNING` when the accounts differ; 2 Desktop always warns |
| Desktop + models | `desktop_models` | Freebuff Desktop (human-driven, 1 max) + other models | Kilo → Antigravity → OpenCode → Junie Lite → Local BYOK | Kilo → OpenCode → Junie Lite → Local BYOK → Antigravity | Same as above (preset does not change the warning) |
| Desktop + CLI (same account) | `desktop_cli_same_account` | Freebuff Desktop + Freebuff CLI on the same account (1 Desktop + 1 CLI max) | Kilo → Antigravity → OpenCode → Junie Lite → Local BYOK | Kilo → OpenCode → Junie Lite → Local BYOK → Antigravity | Same as above (preset does not change the warning) |

In every order, **Freebuff CLI is last** in the desktop presets and is eligible
only when `human_present` is true. With `human_present = false`, Freebuff CLI is
skipped in every preset. `SlotRole::Monitor` has no target.

`desktop_cli_same_account` keeps its name and routing for compatibility. It
does not raise any cap and does not make Freebuff automatic. Since 2026-12-21
the same-account rule applies in **every** preset: `freebuff_identity_warning`
returns `None` for matching Desktop and CLI emails, `ACCOUNT_MISMATCH_WARNING`
for different emails, and `TWO_DESKTOP_WARNING` for two Desktop accounts in
every preset (`freebuff_account_warning_for` ignores the preset).

Default preset: `freebuff_center`. `target_for_role(role, slots, human_present)`
is kept as a wrapper for `freebuff_center`.

## Provider capabilities

`providers::capabilities(id)` describes what BuffDeck's own bridges can do with
a provider. It is not a claim about the provider's own app.

| Provider | Native tool loop (`buffdeck-msg tool run`) | Computer-use bridge (opt-in) | Interactive only | Freebuff |
| --- | --- | --- | --- | --- |
| Kilo | yes | yes | no | no |
| Local BYOK | yes | yes | no | no |
| OpenCode | no | no | yes | no |
| Antigravity | no | no | yes | no |
| Junie Lite | no | no | yes | no |
| Freebuff CLI | no (has its own agent tools) | no | yes | yes |
| Freebuff Desktop | no | no | yes | yes |
| Reserved | no | no | no | no |

- **Native tool loop**: the provider speaks the OpenAI-compatible chat
  completions API with `tools`. Kilo is driven through the free, zero-price
  gateway; Local BYOK uses the user's own endpoint. See
  [`NATIVE-TOOLS.md`](NATIVE-TOOLS.md).
- **Computer-use**: `src/computer.rs` screenshots and input actions are
  available to the native tool loop **only** with the explicit
  `--allow-computer` flag. Default is off. See
  [`COMPUTER-USE.md`](COMPUTER-USE.md).
- **Interactive only**: BuffDeck launches the CLI/GUI and the human drives it.
  BuffDeck never injects tool calls into it.

The CONFIG legend comes from `providers::capabilities_line()` so the list stays
in sync with the capability table.

## How to switch

1. **CONFIG → PROVIDERS → WORKFLOW** card: click one of the three pills
   (`FREEBUFF CENTER`, `DESKTOP + MODELS`, `DESKTOP + CLI (SAME ACCOUNT)`).
   `AppView::set_workflow_preset` saves settings and shows a toast.
2. **`settings.json`**: set `"workflow_preset": "desktop_models"` (or
   `"desktop_cli_same_account"`). Old files without the key load as
   `freebuff_center`. Unknown values are rejected by serde on load.
3. **CLI** (works with BuffDeck closed; with the app open the CONFIG pill is
   the live switch): `buffdeck-msg workflow status [--json]` and
   `buffdeck-msg workflow set <freebuff_center|desktop_models|desktop_cli_same_account>`
   (or `buffdeck.exe msg workflow ...` on Windows). `set` writes
   `settings.json`; if BuffDeck is running, pick the same preset in CONFIG so
   the open window applies it now. `WorkflowPreset::parse` accepts the
   snake_case names, hyphen/space variants, and short aliases (`center`,
   `desktop`, `same account`, `desktop+cli`).

## Worker routing

The preset also drives automatic provider work: `worker_queue::resolve_target_for`
(role targets `heavy`/`support`, used by worker jobs, dispatch, phone and the
WORKBENCH delivery loop) and `worker_queue::pick_auto_worker_for` (away/night
auto-dispatch, brain readiness, task dispatch) follow `role_order(preset, role)`.
`freebuff_center` keeps the original slot-order pick; the desktop presets use
the preference order in the table above (Kilo first for heavy and support).

## Tie-in with the rest of the workflow

- **Native tool loop**: presets decide *who* gets work; the tool loop
  (`buffdeck-msg tool run`, see [`NATIVE-TOOLS.md`](NATIVE-TOOLS.md)) lets Kilo
  and Local BYOK read, search, edit, run commands, and use computer-use with
  explicit flags. That is how other models do more than support in the desktop
  presets.
- **Freebuff Desktop stays human-driven**: the desktop presets make Freebuff
  Desktop the main *app* the human works in; BuffDeck still only reads its
  thread state and queues handoffs for the human to load. It never sends.
- **Routing code**: `src/providers/mod.rs` holds the presets and orders;
  `src/config/` stores `workflow_preset`; `src/views_accounts.rs` renders the
  selector; `src/worker_queue.rs` implements preset-aware `resolve_target_for`
  and `pick_auto_worker_for`; `src/msg_cli/workflow.rs` (RF wave split) implements the `workflow` CLI.
- **Computer-use**: handoffs for Freebuff stay in `docs/COMPUTER-USE.md`; the
  opt-in `computer` bridge is separate and off by default.
- **Cost and effort**: routing bulk/support work to free or local providers is
  part of the cost policy in [`COST.md`](COST.md). Effort stays medium by
  default and for code exploration, high only for deep tasks (research,
  debugging, performance, verification), max/ultra reserved. Presets do not
  change the effort level.
- **Flowkit**: the standalone workflow (`docs/WORKFLOW.md`) is provider neutral.
  A ticket can be run by the human in Freebuff Desktop/CLI or by the native
  tool loop on a free provider; merge and deploy stay human-approved.

## Windows provider isolation

`providers::isolated_xdg_env` sets per-provider folders under
`<buffdeck_home>/providers/<alias>/`:

- All OSes: `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`,
  `XDG_STATE_HOME`.
- Windows also: `APPDATA` → `win/roaming`, `LOCALAPPDATA` → `win/local`,
  `USERPROFILE` → `win/home`.

Isolation is **best effort**. A provider that ignores these variables (or
hard-codes a profile folder) still shares the real Windows profile. BuffDeck
never edits or deletes the real profile folders.

## Code map

- `src/providers/mod.rs`: `WorkflowPreset`, `WORKFLOW_PRESETS`, `role_order`,
  `target_for_role_for`, `freebuff_account_warning_for`, `capabilities`,
  `ProviderCaps`, `preset_summary`, `capabilities_line`, `isolated_env_vars`.
- `src/config/`: `Settings.workflow_preset` (serde default
  `freebuff_center`).
- `src/views_accounts.rs`: WORKFLOW selector in the PROVIDERS card,
  `AppView::set_workflow_preset`.
