# Computer use: one place to manage everything

Status date: **2026-12-19**.

The user wants one workflow to manage all work in one place, and a good
computer-use agent. Today **Freebuff CLI is the only agent wired to BuffDeck
that can use the computer**. Hosted helpers (ASK) are text only. Provider
slots (OpenCode, Kilo, Antigravity, Luna, Local/BYOK) are coding terminals
without mouse or screen control. This page records the workflow that makes
that usable now, and the alternatives that could replace or join Freebuff
later.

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

## Alternatives that can really use a computer

Researched on 2026-12-19 from vendor docs and current comparison pages. None
is wired in BuffDeck yet; each needs a live test before it could take slot 7
(the reserved slot).

| Option | Cost / license | What it controls | What it needs | Fit for BuffDeck |
| --- | --- | --- | --- | --- |
| **Open Interpreter** | Free, open source | Native apps (Windows, macOS, Linux X11 + AT-SPI) through a QA skill powered by TryCUA, and browsers through agent-browser; also runs code and edits files | Bring any OpenAI-compatible model (paid API key or local model); commands run with your user rights | **Best next candidate.** It is a CLI/workspace like the other provider slots, so it can be added as slot 7 and asked through the worker queue once a live test passes |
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

1. Keep **Freebuff as the center** and use **handoffs** for every other agent
   today (D20, D22). This needs no new account, key, or bill.
2. To get one real alternative, try **Open Interpreter** next: install it in a
   temp profile, sign in with a model the user already pays for, run a small
   real task (open a browser and read a page) under supervision, and only then
   wire it as slot 7 with a live e2e check. Do not mark it as a computer-use
   slot before that test passes.
3. Paid hosted computer-use APIs stay out of scope unless the user asks for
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
