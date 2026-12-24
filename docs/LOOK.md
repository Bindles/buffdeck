# BuffDeck ONE look guide

Start with the folder. HOME shows what is running, BOARD shows what comes next, and TEAM shows who can do it. SETTINGS keeps appearance and consent controls together.

## Layout

- Keep the wordmark, PC, status and actions on one line. Shorten long PC names and show the full name on hover.
- Keep four labeled destinations in the rail. Mark the current one with a tinted surface and a border.
- Show up to four project tiles in reading order. Keep pins and the home PC on the tile. Put search below the strip.
- Give every ticket column the same width. Scroll the tickets under their heading. A ticket shows its title, stage, time since its last edit and ID.
- Keep the selected ticket and its note box inside BOARD.
- Put crew availability and Freecode counts before model choices. Keep failure reasons beside the work they describe.

## Type and spacing

Use the constants in [style.rs](../src/views_one/style.rs). All measurements are in pixels.

| Element | Size |
| --- | --- |
| Page title / section title | 20 / 14 |
| Body / small / mono label | 13 / 12 / 11 |
| Text line / heading line | 18 / 28 |
| Spacing | 4, 8, 12, 16, 24 |
| Control / card corners | 4 / 8 |

## Color and interaction

Unix is the default. Daylight uses light surfaces. Night mode uses Midnight while preserving the saved theme. Neon is also available.

Use the accent for the current selection, green for ready, amber for attention and red for errors. Include a text label for each state. Check body contrast at 4.5 to 1 and dim text at 3 to 1 or higher.

Use Tab and Shift+Tab to move focus. A contrasting outline marks focus. Hover highlights the target and pressing it changes the border and opacity. Feedback is immediate. Reduce motion is in SETTINGS under Appearance.

## Words

Lead with the number, as in **3 running** or **1 of 3 in use**. Give an empty list one short explanation. Say **Reset unknown** if the source supplies no time. Keep both ends of long worker titles visible.

## Release gallery

These Windows captures use sample folders, tickets and Freecode records. The Midnight example shows the palette without starting overnight work.

| | |
| --- | --- |
| ![HOME with four project tiles](screens/home.png) | ![BOARD with seven ticket columns](screens/board.png) |
| ![TEAM with crew and queue counts](screens/team.png) | ![PROJECT with a selected ticket in BOARD](screens/project.png) |
| ![SETTINGS with appearance controls](screens/settings.png) | ![NIGHT with HOME in Midnight](screens/night.png) |
