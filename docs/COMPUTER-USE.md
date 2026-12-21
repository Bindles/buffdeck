# Computer use: one place to manage everything

Status date: **2026-12-21**. Core direction: [CORE-SPEC.md](../CORE-SPEC.md).

The user wants one workflow to manage all work in one place, and a good
computer-use agent. There are three paths now:

1. **Freebuff handoffs** (D20, D22): Freebuff CLI is the human-started
   computer-use driver; other agents queue tasks for the human to load into
   the Freebuff composer.
2. **Native computer-use bridge** (K7, 2026-12-20): an opt-in bridge for
   models with native tool calling (Kilo, Local BYOK). It captures the screen
   and sends mouse/keyboard actions only when the user allows it
   (`--allow-computer` or direct `buffdeck-msg computer ...`).
3. **In-app "Use this PC" agent** (CORE-1, 2026-12-21): the native tool loop
   with a screen and controls inside WORKBENCH: free vision+tool models with
   fallback, 24 steps / 10 minutes, and STOP.

Hosted helpers (ASK) stay text only, and provider CLIs are interactive
terminals without mouse or screen control from BuffDeck. This page records
both workflows and the alternatives that could replace or join them later.

## What works now: hand off computer-use work to Freebuff

Other agents cannot click, type, or browse on this PC. They ask Freebuff
instead. The **handoff queue** (`src/handoff.rs`, `<home>/handoffs.json`) is
one place for every such request:

1. **Create a handoff** in any of three ways:
   - In **ASK**, press **Hand to Freebuff** on any hosted reply. The reply
     text becomes the handoff (`from: hosted <agent>`).
   - In a provider terminal or any shell on this PC:
     `buffdeck-msg handoff send [--from NAME] "<task>"`. `--from NAME` must
     come before the task text; a `--from` inside the task stays part of it.
   - From the iPhone Shortcuts key: `handoff <task>` (see
     [IPHONE.md](IPHONE.md)).
2. **See it in one place:** WORKBENCH → Freebuff center has a **HANDOFFS ·
   FOR FREEBUFF** section. Each row shows the sender, the task text, and
   **Use in Freebuff**, **Done**, and **Cancel**. The FREEBUFF sidebar block
   shows the waiting count in every state, and the center header has a
   handoffs pill. `buffdeck-msg handoff
   status|done <id>|cancel <id>|clear` does the same from the CLI.
3. **Send it to Freebuff:** press **Use in Freebuff**. BuffDeck opens
   VISUAL → CHAT for a live Freebuff tab, puts the task text in the Freebuff
   chat composer, and marks the handoff **loaded** with its tab. If no Freebuff
   tab is alive, the normal Freebuff gate runs first (slot on, fair-use
   acknowledgement, 1 CLI / 2 Desktop limit). Pressing **Use in Freebuff**
   again on a loaded handoff returns to its tab and puts the text back if the
   composer no longer holds it. You check the text and press
   **Enter** to send it, then mark the handoff **Done**.

### Why the human presses Enter

Freebuff tabs stay human-started (D20). A handoff only stores text and loads
it into the composer; nothing types into a Freebuff terminal on its own, so
the double-ack automation gate is not weakened. The queue limits are 8,000
characters per handoff, 32 open handoffs, and 40 finished handoffs kept.
Control bytes are stripped (line breaks are kept), common secrets are
redacted, the file is `0600` with a short cross-process lock, a corrupt file
is moved aside as `handoffs.json.corrupt-<ms>`, and the phone reply never
echoes the task text.

## Native computer-use bridge (opt-in, K7 2026-12-20)

`src/computer/` is BuffDeck's own computer bridge. It is used two ways:

- **Through the native tool loop:** `buffdeck-msg tool run --allow-computer ...`
  exposes `computer_screenshot` (saves a PNG under `<buffdeck-home>/computer/`
  and returns path, width, height, bytes) and `computer_action` (one
  `click`, `doubleclick`, `move`, `scroll`, `type`, or `key` action). Without
  `--allow-computer` the tools are hidden and refused with an error naming the
  flag. Read-only tools need no flag; `--allow-write` and `--allow-shell` gate
  edits and commands.
- **Directly from the CLI:** `buffdeck-msg computer status | screenshot |
  click 640 400 | doubleclick 100 80 | move 200 200 | scroll 640 400 -3 | type
  "text" | key ctrl+s`. `status` prints the OS, backend, and whether screenshot
  and input are available.

Backends:

- **Windows:** hidden PowerShell (`powershell.exe`, then `pwsh.exe`;
  `BUFFDECK_POWERSHELL` overrides) with WinForms `CopyFromScreen`/`SendKeys`
  and user32 `SetCursorPos`/`mouse_event`/`keybd_event`; text and coordinates
  reach the script through hex environment variables and `-EncodedCommand`,
  never raw interpolation. Coordinates are primary-screen pixels.
- **Linux (Omarchy/Hyprland):** screenshots use `grim` (fallback `scrot`,
  `gnome-screenshot`); mouse input uses `ydotool`; typing and key combos use
  `wtype` (typing falls back to `ydotool type`). Missing tools return a clear
  error naming what to install.
- **Tests:** `BUFFDECK_SCREENSHOT_CMD` and `BUFFDECK_INPUT_CMD` replace the
  backend with a fake command; unit tests never take a real screenshot or send
  real input.

Limits: the zero-price Studio/text models are **text only** — a screenshot
returns the file path and dimensions, not pixels, so a text model cannot read
an image. Input is one action per tool call, opt-in per run, and looped only
within the tool loop's caps (`max_steps` 6, 60 s tool timeout; see
[`COST.md`](COST.md)). Nothing types into Freebuff: Freebuff stays
human-started, and handoffs remain the way to ask Freebuff for computer work.
Full reference: [`NATIVE-TOOLS.md`](NATIVE-TOOLS.md).

## In-app computer-use agent: Use this PC (CORE-1, 2026-12-21)

WORKBENCH → Freebuff center header → **Use this PC** (`fb-use-pc`) opens an
opt-in computer-use agent panel (`src/use_pc.rs`,
`src/views_workbench/pc_agent.rs`). It replaces the Freebuff center while
open; **Freebuff** (`pc-back`) returns. Narrow mode has a **USE PC** chip.

- **Switches (all OFF at start):** `pc-access` (PC ACCESS: screenshots, mouse,
  keyboard), `pc-write`, `pc-shell`. START requires PC ACCESS; write and shell
  stay separate grants. The switches lock while a run is busy.
- **Models:** `pc-models-refresh` fetches the verified zero-price vision+tool
  models from the Kilo catalog (2 were listed on 2026-12-21:
  `nvidia/nemotron-3.5-super-vl:free` and
  `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free`). `pc-model` cycles
  AUTO and each listed model; `pc-model-auto` returns to AUTO. AUTO lets the
  helper pick, and every step falls back across up to 4 verified candidates
  when a model call fails. No paid model and no non-vision model once a
  screenshot exists.
- **Task and controls:** `pctask` input (single line; Enter or `pc-start`
  runs), `pc-stop` while busy. STOP sets a flag checked before every model
  call and every tool call, so the run ends at the next check point (one
  model call can take up to 2 minutes). Status, step count, live tool rows,
  the final answer and readable errors show in the panel.
- **Caps:** 24 steps (hard limit 40), 10 minutes wall time, 8,000-char task,
  newest 2 screenshots at 2 MB each (same attach rules as the CLI).
- **Privacy and limits:** screenshots go to the model provider (the free
  gateway). While PC ACCESS is on, the agent may click and type on vendor
  desktop app windows (Freebuff Desktop, freecode Desktop) — user direction
  2026-12-21. It never auto-types into Freebuff CLI terminal tabs, and the
  panel sends input only through a model's `computer_action` while PC ACCESS
  is on. Tests: `use_pc::` 8, `toolcall::` 16, `node --test
  hosted/tool_agent.test.mjs` 11. The panel was compile-checked and
  unit-tested, not viewed on screen; no real mouse/keyboard input yet. Live
  test 2026-12-21: `buffdeck-msg tool run --allow-computer` took a real
  1920x1080 screenshot and called a free vision model; the image was not
  attached because a 2 MB pre-check skipped `fit_screenshot` (fixed in
  `src/toolcall/mod.rs` and tested with the real PNG). Freecode automatic
  sends are allowed (user direction 2026-12-21) through its interactive CLI
  in a real PTY; not built yet (CORE-9).

## Alternatives that can really use a computer

Researched on 2026-12-19 from vendor docs and current comparison pages.
BuffDeck's own opt-in bridge (above) is wired; the third-party tools below are
not wired, and each needs a live test before it could take slot 7 (the
reserved slot).

| Option | Cost / license | What it controls | What it needs | Fit for BuffDeck |
| --- | --- | --- | --- | --- |
| **BuffDeck native bridge** (`src/computer/`) | Built in, free (uses the model you already run) | Screenshot + mouse/keyboard on Windows (PowerShell); screenshot (`grim`/`scrot`/`gnome-screenshot`) + input (`ydotool`/`wtype`) on Linux | `--allow-computer` on `tool run`, or `buffdeck-msg computer ...`; screenshots go to vision-capable models as attached images (newest 2 per request, 2 MB limit with Windows PowerShell downscale for larger PNGs); on the free gateway an explicit text-only model is refused once a screenshot is attached | **Wired (opt-in, 2026-12-20):** one action per tool call, capped, off by default; the loop attaches the screenshot PNG when the model supports images |
| **Open Interpreter** | Free, open source | Native apps (Windows, macOS, Linux X11 + AT-SPI) through a QA skill powered by TryCUA, and browsers through agent-browser; also runs code and edits files | Bring any OpenAI-compatible model (paid API key or local model); commands run with your user rights | **Best next third-party candidate.** It is a CLI/workspace like the other provider slots, so it can be added as slot 7 and asked through the worker queue once a live test passes |
| **UI-TARS Desktop** (ByteDance) | Apache-2.0 app and UI-TARS-1.5-7B open weights | Mouse and keyboard on Windows/macOS desktop and browser, from screenshots only | A local GPU server for the 7B vision model, or a paid hosted endpoint; community reports say the desktop repository was archived on 2026-10-09 (check GitHub for current status) | Poor: archived app, heavy model, no Linux desktop app |
| **Agent S3** (Simular) | Open source | Desktop apps on Windows, macOS, Linux | A vision model (local or API) | Weak: a Python framework to build agents, not a ready CLI slot |
| **Browser Use** | MIT (cloud plan paid) | Web pages only (Chrome/Chromium), any LLM | Python and a model API key; no desktop apps | Good for web-only tasks; not a full computer-use agent |
| **Cua** (trycua) | Open core | Desktop driver, sandbox SDK and VMs for building agents | Your own agent loop and models | It is infrastructure, not a finished agent |
| **Midscene.js** | Open source | Web, mobile, and desktop GUI automation for tests | A vision model (local or API) | Good for scripted UI tests, not a general assistant |
| **Gemini Computer Use API** | Paid API tokens (GA since 2026-10-30) | Browser, Android, desktop; the model returns clicks/keys and BuffDeck would have to carry them out | Google API key and billing; screenshots go to Google | Would need a new action-execution layer and costs per step |
| **OpenAI computer tool** | Paid API tokens | Your browser or desktop (your code executes actions); the Agents API beta can host its own browser | OpenAI API key and billing; screenshots go to OpenAI | Same: a new action-execution layer, paid per step |
| **Claude computer use** | Paid API tokens | A VM, container, or desktop that you provide and run | Anthropic API key and billing; screenshots go to Anthropic | Same: a new action-execution layer, paid per step |

Notes:

- Hosted computer-use APIs are not free alternatives. Google's, OpenAI's, and
  Anthropic's pages price computer use as normal model tokens, and screenshots
  are image input on every step, so cost grows with each click.
- UI-TARS Desktop, Open Interpreter, Browser Use, Cua, Midscene, and Agent S3
  are free and open source, but you still pay for the model (or need a GPU to
  run a local one).

## Recommendation

1. Keep **Freebuff as the center** and use **handoffs** for Freebuff
   computer-use requests (D20, D22). This needs no new account, key, or bill.
2. For models with native tool calling (Kilo, Local BYOK), use the opt-in
   **native bridge** (`buffdeck-msg computer ...`, `buffdeck-msg tool run
   --allow-computer ...`) or the in-app **Use this PC** panel for supervised
   computer-use runs. It is capped (24 steps / 10 min in the panel) and off by
   default; do not leave PC ACCESS on for unattended runs.
3. To get one real third-party alternative, try **Open Interpreter** next:
   install it in a temp profile, sign in with a model the user already pays
   for, run a small real task (open a browser and read a page) under
   supervision, and only then wire it as slot 7 with a live e2e check. Do not
   mark it as a computer-use slot before that test passes.
4. Paid hosted computer-use APIs stay out of scope unless the user asks for
   one and accepts the per-step cost and cloud screenshots.

## Sources (read 2026-12-19)

- Open Interpreter: <https://github.com/OpenInterpreter/open-interpreter>,
  <https://www.openinterpreter.com/>
- UI-TARS Desktop: <https://github.com/bytedance/UI-TARS-desktop>
- Agent S3: <https://github.com/simular-ai/Agent-S>
- Browser Use: <https://github.com/browser-use/browser-use>
- Cua: <https://github.com/trycua/cua>
- Midscene.js: <https://github.com/web-infra-dev/midscene>
- Gemini computer use:
  <https://ai.google.dev/gemini-api/docs/computer-use>
- OpenAI computer use:
  <https://platform.openai.com/docs/guides/tools-computer-use>
- Claude computer use:
  <https://docs.claude.com/en/docs/agents-and-tools/computer-use>
- Comparison articles and blog posts (klymentiev.com, turingpost.com,
  lomivu.com, 9io.ai) were also read for the UI-TARS, Gemini, and OpenAI
  notes; check the vendor docs above before you rely on a claim.
