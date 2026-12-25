# BuffDeck next roadmap: visuals, layout and UI (Group F)

Ready for Astra 6.3. Same card shape as rules/ROADMAP.md. Every card is safe without Nick.

## Hand-off block

- Repo: Bindles/buffdeck, local clone on the ASUS at C:\Users\B1NDL\OneDrive\Documents\ChatGPT\buffdeck (branch rules/night-project, push HEAD to origin/main).
- Start point: the newest origin/main commit after card P1 (polish pass), commit 064e971. Do not start on top of uncommitted work.
- Do not touch: the uncommitted edits in src/project/projmap.rs, src/desktop_pane/win/winapi.rs and projmap-win/src/main.rs.
- Checks for every card: cargo fmt --check, cargo clippy --all-targets -- -D warnings, cargo test --bin buffdeck, and one screenshot per touched screen.
- Commit rule: one card = one commit, fast-forward push to origin/main, no force-push, no GitHub comments, no posting.
- Tick each card in rules/ROADMAP.md and rules/TASKS.md in the same commit.
- Report after each card: what changed, test counts, commit, screenshot paths, what could not be checked.
- Reasoning level: these are multi-file UI and layout cards, so run them at max effort.

## Goal

BuffDeck looks good and reads cleanly on every screen in the ONE layout. Simple and elegant. No new features, no new views, no behavior change beyond what a card names. Two rules of taste: plain words on screen (no jargon), and counts written as "3 running".

## F1 VIS-TOKENS: one small style file (1h)

- files: src/views_one/style.rs (new), src/views_one/mod.rs, docs/ONE-SPEC.md
- what: one place for the look. Spacing steps (4, 8, 12, 16, 24), type scale (title, section, body, small, mono), radii (4, 8), line heights, and a light and night palette (bg, panel, panel hover, border, text, dim text, accent, ok, warn, bad). All hard-coded colors and paddings inside views_one are replaced by these names.
- done when: style tests pass (palette keys in both modes, spacing and type only from the steps), grep for raw rgb( / 0x colors in views_one is empty, and every screen looks the same as before on the default mode (screenshot compare).

## F2 VIS-HEADER: top bar and rail (1h)

- files: src/views_one/mod.rs, src/views_one/header.rs (new or existing), docs/ONE-SPEC.md
- what: BUFFDECK wordmark, ONE pill, PC name, READY chip, COMMAND Ctrl+K, NIGHT MODE, bell and clock on one baseline with even gaps. Long PC names shorten with a tooltip. Rail buttons get one icon + label, active state, hover state and a clear focus ring.
- done when: row tests cover the header parts in order, a shortened PC name, the active rail item; screenshot of HOME top 160 px; no clipped text at 1280x720 or 1024x640.

## F3 VIS-HOME: HOME layout pass (2h)

- files: src/views_one/mod.rs, src/views_one/factories.rs, docs/ONE-SPEC.md
- what: HOME reads top to bottom: status line, the 4-slot factory strip, the +N next up line and Find a project, then the cards in a grid that never exceeds the width. Equal card heights per row, one-line titles shorten with ..., counts as plain numbers with words (3 running). Empty state is one calm line and a button.
- done when: row tests cover the 4-slot cap, the next-up line, a shortened title, empty-state text, the grid order; screenshots at 1280x720 and 1024x640 with no clipped or overlapping text.

## F4 VIS-BOARD: BOARD and PROJECT (2h)

- files: src/views_one/mod.rs, src/views_one/board.rs (new or existing), docs/ONE-SPEC.md
- what: BOARD columns share one width rule, one header style, and one card shape (title, state pill, age, one meta line). Long lists scroll inside the column, the header stays put. An empty column shows one plain line. PROJECT header: name, pin, home PC chip, then tickets with the same pill and spacing.
- done when: row tests cover column widths, card parts in order, an empty column, and pill names for every state; screenshot of BOARD and PROJECT; no clipped text at 1280x720.

## F5 VIS-TEAM: TEAM, FREE CODE and fleet cards (2h)

- files: src/views_one/mod.rs, src/views_one/factories.rs, src/views_one/engine.rs (or where SUPPLY-1 draws), docs/ONE-SPEC.md
- what: one card language across TEAM: CREW as four tidy rows with engine and state; FREE CODE workers and queue show counts first then rows, one pill per state (running, waiting, done, failed), failed rows dimmed with a reason; free supply pool shows each source with a state and reset time; long titles shorten in the middle.
- done when: row tests cover each pill name, counts line, shortened middle title, failed-row reason, supply row with reset time; screenshots of ONE TEAM top and bottom; counts match freecode data (1 of 3 in use, running, waiting, done).

## F6 VIS-POLISH: states, night mode, motion (1h)

- files: src/views_one/style.rs, src/views_one/mod.rs, docs/ONE-SPEC.md
- what: same focus ring, hover and pressed state on every screen. Night mode uses the night palette with contrast checked (body 4.5:1 or more, dim text 3:1 or more). No animation longer than 120 ms; a reduced-motion switch turns transitions off. Resize, minimize and restore without jump or lost scroll.
- done when: contrast test passes on both palettes, focus ring and reduced-motion tests pass on one sample view, day and night screenshots of HOME and TEAM, resize and restore done by hand and written down.

## F7 VIS-DOCS: a screenshot gallery and a look guide (1h)

- files: docs/screens/ (new, 6 PNGs), docs/LOOK.md (new, <= 80 lines), rules/ROADMAP.md, rules/TASKS.md, TASKS.md
- what: one page for the look (tokens, card language, wording rules). A screenshots folder with HOME, BOARD, TEAM, PROJECT, SETTINGS and NIGHT in the release build. Docs link them.
- done when: docs/LOOK.md is <= 80 lines, all 6 PNGs exist and are linked, git diff --check is clean, cards ticked and pushed.

## Order and size

F1 first, then F2, F3, F4, F5, F6, F7. About 10 hours. Fleet cards (E group) stay as they are. B2 still waits on Nick and is not part of this group.

## Not for Astra now

P2 NEEDS YOU and P3 agent stats driving BuffDeck stay with buffy-0. Do not touch them.
