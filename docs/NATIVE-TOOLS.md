# Native tool calling and computer-use

Status date: **2026-12-21**. Core direction: [CORE-SPEC.md](../CORE-SPEC.md).

BuffDeck has a native tool-calling agent loop so models other than Freebuff
can do real work in a project — read, list, search, write, run commands, read
git state — and use the computer when the user allows it. Vision-capable
models can also see screenshots from the computer bridge as attached images.
Freebuff stays the human-started main driver; the tool loop is the "other
models do more than support" path. Everything here is opt-in and capped for
cost.

## Where it lives

| Piece | What it does |
| --- | --- |
| `src/toolcall/` | `mod.rs`: OpenAI-compatible `tools` / `tool_calls` loop, screenshot attach/trim helpers, Node transport; `tools.rs`: project-sandboxed tool specs and executor; `tests.rs`: module tests |
| `src/computer/` | Screenshot + input bridge (Windows PowerShell; Linux `grim` + `wtype`/`ydotool`) |
| `src/use_pc.rs`, `src/views_workbench/pc_agent.rs` | In-app **Use this PC** panel: opt-in switches, model picker + fallback, 24 steps / 10 min, STOP, live tool log (2026-12-21) |
| `hosted/tool_agent.mjs` | Standalone Node 22 helper: zero-price check, request build, retries, timeouts; `freeVisionToolModels` / `freeToolModels` / `listModels` for the picker |
| `hosted/tool_agent.test.mjs` | `node --test` tests with a fake fetch (no network) |
| `src/msg_cli/tool.rs` (re-exported by `src/msg_cli/mod.rs`) | `buffdeck-msg tool list|run` and `buffdeck-msg computer ...` |

The Rust side embeds `hosted/tool_agent.mjs` in the binary, the same way the
Studio helper embeds `hosted/providers.mjs`, so an installed BuffDeck needs
only Node 22+ on this PC.

## Quick start

```sh
# Read-only: list the tools, then ask a free model to explain a file.
buffdeck-msg tool list
buffdeck-msg tool run --project . "summarize src/main.rs and list its modules"

# Let the model edit files and run checks in this project.
buffdeck-msg tool run --project . --allow-write --allow-shell \
  "fix the failing test in src/foo.rs and run cargo test foo"

# Use a specific free gateway model, or a BYOK OpenAI-compatible endpoint.
buffdeck-msg tool run --model <free-model-id> "find where retries are configured"
BUFFDECK_TOOL_API_KEY=... buffdeck-msg tool run \
  --base-url https://example.test/v1 --model my-model "do the task"

# Machine-readable result: {"ok":true,"final_text":"...","steps":2,"tool_log":[...]}
buffdeck-msg tool run --json "list the project files"
```

`tool run` prints a trace line per tool call to stderr (`step 1 · read_file ·
ok · ...`) and the final answer to stdout. Errors go to stderr with exit code
1; with `--json` an error is also printed as `{"ok":false,"error":"..."}` on
stdout. The loop works with BuffDeck closed (it needs Node and network only
for the model call). The command is a `buffdeck-msg` subcommand: use the
`buffdeck-msg` wrapper, `buffdeck-msg.cmd` on Windows, or `buffdeck.exe msg
tool ...`; a top-level `buffdeck tool ...` would start the GUI. Workflow
presets ([WORKFLOW-PRESETS.md](WORKFLOW-PRESETS.md)) decide which provider
does heavy and support work; cost caps and the effort policy live in
[COST.md](COST.md).

## Models and BYOK

- **Default (no flags):** free zero-price models on the Kilo AI Gateway
  (`https://ai-gateway.kilo.ai/api/v1/`). Before every request the helper
  fetches the model catalog and checks the same zero-price rule as Studio
  (`prompt` and `completion` are `"0"` and every fee is zero, plus a known
  free id). Paid models and missing pricing are refused.
- **Empty `--model`:** the helper picks the first zero-price model whose
  catalog entry lists `tools` in `supported_parameters`. With computer use on
  (`--allow-computer`), it first tries a free model that also shows image
  input (`architecture.input_modalities` or `architecture.modality`, a
  `capabilities.vision` flag, or `vision` in `supported_parameters`) and falls
  back to a text tool model before any screenshot exists. If no free model
  fits, it stops and asks for `--model <free-model-id>`.
- **Screenshots need a vision model on the free gateway:** once a screenshot
  image is in the conversation, an empty `--model` picks only a zero-price
  vision+tool model, and an explicit free model whose catalog entry shows no
  image input is refused before the chat call. With `--base-url` (BYOK) the
  catalog is not checked, so the endpoint and model must accept `image_url`
  content parts themselves.
- **`--base-url URL` (BYOK):** any OpenAI-compatible `/chat/completions`
  endpoint. The zero-price catalog check is skipped, an explicit `--model` is
  required, and the helper sends `Authorization: Bearer <key>` only when the
  `BUFFDECK_TOOL_API_KEY` environment variable is set. Keys are never put in
  command-line arguments or logs.

## Tools

Read-only tools (always available):

| Tool | Arguments | Result |
| --- | --- | --- |
| `read_file` | `path`, optional `start_line`, `end_line` | Numbered lines of a text file |
| `list_dir` | optional `path` | Folders first, then files with sizes |
| `search_files` | `query`, optional `path` | Case-insensitive matches (`path:line: text`, max 50); skips `.git`, `target`, `node_modules`, `.venv`, `dist`, `build` and other build folders |
| `git_status` | none | `git status --short --branch` |
| `git_diff` | optional `path` | Working-tree diff for the project or one path |

Gated tools (shown and callable only with the matching flag):

| Tool | Flag | Notes |
| --- | --- | --- |
| `write_file` | `--allow-write` | Creates parent folders; refuses paths outside the project and anything inside `.git` |
| `run_command` | `--allow-shell` | Runs in the project folder (`sh -c` on Unix, `cmd /C` on Windows); timeout kills it; returns exit code, stdout and stderr |
| `computer_screenshot` | `--allow-computer` | Saves a PNG under `<buffdeck-home>/computer/`, returns path, width, height, bytes, and attaches the PNG as an `image_url` part for vision-capable models |
| `computer_action` | `--allow-computer` | One mouse/keyboard action: `click`, `doubleclick`, `move`, `scroll`, `type`, `key` (combo like `ctrl+s`) |

Every file path is resolved inside `--project` (default: current folder).
Absolute paths, `..` escapes, and symlinks that point outside the project are
rejected. Even if a model calls a gated tool without its flag, the call fails
with an error that names the flag, and that error is shown back to the model.

## Computer-use

`buffdeck-msg computer` gives direct access to the same bridge:

```sh
buffdeck-msg computer status
buffdeck-msg computer screenshot
buffdeck-msg computer click 640 400
buffdeck-msg computer doubleclick 100 80
buffdeck-msg computer move 200 200
buffdeck-msg computer scroll 640 400 -3
buffdeck-msg computer type "hello from BuffDeck"
buffdeck-msg computer key ctrl+s
```

Backends:

- **Windows:** hidden PowerShell (`powershell.exe`, then `pwsh.exe`;
  `BUFFDECK_POWERSHELL` overrides) with WinForms (`CopyFromScreen`,
  `SendKeys`) and `user32` P/Invoke (`SetCursorPos`, `mouse_event`,
  `keybd_event`). Text is passed in an environment variable as hex; nothing is
  interpolated into the script. `screen` coordinates are primary-screen
  pixels.
- **Linux (Omarchy/Hyprland):** screenshots use `grim` (fallback `scrot`,
  `gnome-screenshot`); mouse input uses `ydotool`; typing and key combos use
  `wtype` (typing falls back to `ydotool type`). Scroll is not supported by
  the Linux bridge yet; the command returns a clear error.
- **Overrides (tests and custom setups):** `BUFFDECK_SCREENSHOT_CMD` runs a
  command with the output PNG path as the last argument;
  `BUFFDECK_INPUT_CMD` runs a command with the action name and its arguments
  (`click 10 20`, `type hello`, `key ctrl+s`).

Limits:

- Text-only models cannot read screenshots. A screenshot returns only the
  saved file path and metadata for them; see **Screenshots and vision** below.
- Computer input is never automatic: it requires `--allow-computer` (tool
  loop) or an explicit `buffdeck-msg computer <action>` call by the user.
- The bridge drives the interactive desktop of the current user session. It
  does not work from a service or a locked screen.
- `buffdeck-msg computer status` shows what this PC can do right now.

## Screenshots and vision

With `--allow-computer`, `computer_screenshot` saves a PNG and the loop adds
it to the conversation as an OpenAI-style `image_url` part
(`data:image/png;base64,...`) in a `user` message after the tool result. A
vision-capable model can then see the screen and choose the next
`computer_action`.

- **Model choice:** on the default zero-price gateway the helper prefers a
  free model that supports both tools and image input. Once an image is in the
  conversation, an explicit free model with no image input in the catalog is
  refused with a clear error instead of sending a request it cannot read.
  BYOK endpoints are not catalog-checked; the endpoint and model must accept
  `image_url` content.
- **Size cap:** only PNG files up to **2,000,000 bytes** (about 1.9 MiB,
  before Base64) are attached. On Windows, a larger PNG is first downscaled
  with hidden PowerShell System.Drawing (`shrink_png`, scales 0.75, 0.5, 0.33,
  0.25, 0.15) until it fits. A file that still does not fit (or any oversized
  file on Linux, which has no downscale step yet), a missing file, or a non-PNG
  file is not attached; the model gets a short note instead.
- **Image cap:** at most the **2 newest** screenshots stay as images in one
  request. Older screenshots are replaced by the text note
  `[earlier screenshot omitted]`, so long computer-use loops do not grow
  without a limit. The saved PNG files stay on disk under
  `<buffdeck-home>/computer/`.
- **What the model sees:** the image plus the tool result JSON (path, width,
  height, bytes). A text-only model on the free gateway is refused once an
  image is attached, so it never sees the pixels; a BYOK endpoint receives
  the image parts and decides.
- **Privacy:** `--allow-computer` sends the screen image to the model provider
  (the free gateway or your BYOK endpoint). `buffdeck-msg tool help` and the
  `tool run` usage state this.

Limits: vision quality and whether a given free model really accepts images
depend on the provider; the helper checks only catalog metadata. Live vision
calls and real screen capture were not run in this pass (tests use a fake
screenshot command, a synthetic PNG, and a fake transport or local fake
server). On Linux there is no downscale step, so a screenshot over 2 MB is not
attached.

## In-app panel: Use this PC (2026-12-21)

WORKBENCH → Freebuff center header → **Use this PC** opens the in-app
computer-use agent. It runs the same tool loop on a background thread through
`toolcall::run_loop_with` (STOP checks and live log callbacks).

- **Permissions:** PC ACCESS (`allow_computer`), WRITE FILES (`allow_write`)
  and SHELL (`allow_shell`) all start OFF. START is refused until PC ACCESS is
  on; write and shell stay separate. The switches lock during a run.
- **Models:** `list_free_vision_models()` runs the embedded helper to list
  verified zero-price vision+tool models from the Kilo catalog (up to 8; 2 on
  2026-12-21: `nvidia/nemotron-3.5-super-vl:free`,
  `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free`). AUTO picks the first;
  a chosen model is tried first. Each step falls back across up to 4 verified
  candidates when a call fails.
- **Caps:** 24 steps (hard limit 40), 10 minutes wall time, 8,000-char task,
  newest 2 screenshots, 2 MB per image. The CLI default stays 6 steps.
- **STOP:** `pc-stop` sets an atomic flag checked before every model call and
  every tool call; the run ends with `Stopped by user.` at the next check
  point (a model call can take up to 120 s).
- **Vendor windows:** while PC ACCESS is on, the agent may click and type on
  vendor desktop app windows (Freebuff Desktop, freecode Desktop); Freebuff
  CLI terminal tabs stay human-started. Screenshots go to the model provider.
- **Tests:** `use_pc::` 8, `toolcall::` 17, `node --test
  hosted/tool_agent.test.mjs` 11. Live test 2026-12-21 (`tool run
  --allow-computer` with `nvidia/nemotron-3.5-super-vl:free`): a real
  1920x1080 screenshot (3,236,717 bytes) was saved, but the image was not
  attached because a pre-check rejected files over the 2 MB limit before
  `fit_screenshot` ran. Fixed in `src/toolcall/mod.rs` (shrink before
  rejecting; text reports the shrunk size) and tested with the real PNG via
  `oversized_screenshot_is_shrunk_and_attached_when_enabled`
  (`BD_TEST_LARGE_PNG`). Not verified: the panel on screen, real
  mouse/keyboard input, a full live vision rerun after the fix.

## Cost caps

The tool loop is built for cheap/free work:

- Default wall timeout per model call: 120 s (Node helper: 60 s per request,
  up to 2 retries on 429/5xx with 800/1600 ms backoff).
- `--max-steps` default **6** (range 1–20) for the CLI; the in-app **Use this
  PC** panel uses **24** steps (hard limit 40) and a 10-minute wall cap. When
  the step cap is hit without a final answer, the loop stops with an error.
- `max_tokens` **2048** per response (helper clamps 256–4096); tool output is
  capped at 8,000 characters (`max_output`) before it goes back to the model.
- Screenshot images: PNG attach limit 2,000,000 bytes, at most 2 images per
  request (newest kept; older ones become a text note).
- Run commands get a 60 s timeout by default; git commands share it.
- On the default gateway only verified zero-price models run. Freebuff
  Desktop/CLI is never started or driven by this loop, so Freebuff usage is
  not spent by background tool calls.

See [`COST.md`](COST.md) for the app-wide effort and cost policy.

## Tie-in with workflow presets

The workflow presets in [`WORKFLOW-PRESETS.md`](WORKFLOW-PRESETS.md) pick who
does heavy and support work. In `desktop_models` and
`desktop_cli_same_account`, Freebuff Desktop is the main human-driven surface
and other providers handle more than support work; Kilo and Local BYOK are
the slots that can be driven by this native tool loop (capability flags in
`src/providers/`). Freebuff desktop tabs remain human-started and no
prompt is sent automatically.

## Tests and checks

- `cargo test --bin buffdeck toolcall::` — 16 tests: tool specs, sandbox,
  gated tools, command timeout, git tools, response parsing, loop behavior,
  Node lookup, screenshot attachment/trimming, a fake-screenshot loop that
  checks the image is attached and old screenshots are dropped, a
  `node_transport` round trip through the embedded Node runner against a
  local fake server (skipped when Node is not installed), and the controlled
  loop / model fallback helpers (`model_attempts`, `try_models`).
- `cargo test --bin buffdeck use_pc::` — 8 tests: defaults off, START guards,
  STOP and time cap, mid-run stop, live log streaming, event polling, model
  cycling and catalog refresh.
- `cargo test --bin buffdeck computer::` — 11 tests on Windows (10 on Linux):
  action parsing, PNG header, Base64/hex helpers, key-code mapping, PowerShell
  script builders, Linux plan builders, fake-command screenshot/input path,
  and the Windows `shrink_png` script string plus a synthetic 64x32 → 32x16
  resize with real hidden PowerShell (no desktop capture or input is run).
- `node --test hosted/tool_agent.test.mjs` — 11 tests: zero-price rule,
  catalog pick, request body caps, retries, custom base URL + auth header,
  tool_calls echo, vision capability, image detection and trimming, vision
  model preference and refusal of non-vision explicit models once a
  screenshot is attached, and the free vision+tool picker lists.
- Not covered by unit tests: live model calls (including vision) and real
  mouse/keyboard/screen capture. Run `buffdeck-msg computer status` and a
  small `tool run --allow-computer` by hand to check those on a desktop.
