# BuffDeck ONE look guide

Start with the project. Home shows recent folders and activity. Board shows the next step. Agents shows who is working and who needs help. The [layout contract](ONE-SPEC.md#20-one-layout-and-reading-order) covers how each view adapts.

## Frame and type

Keep the top bar on one line. Leave room for commands and alerts before adding the PC name, clock or longer labels. Hover over a shortened message to read it. Keep the seven rail icons labeled, tint the current destination and let the rail scroll in short windows.

Use the [shared style values](../src/views_one/style.rs) in pixels. Use the UI font for names and actions. Reserve monospace for IDs, times and shortcuts.

| Element | Size |
| --- | --- |
| Page title / section title | 20 / 14 |
| Body / small / mono label | 13 / 12 / 11 |
| Text line / heading line | 18 / 28 |
| Spacing | 4, 8, 12, 16, 24 |
| Page edge / card gap / card padding | 16 / 12 / 12 |
| Control / card corners | 4 / 8 |

## Reading order

- **Home** shows up to four projects, then search and open folder. The start and assistant cards share a row. Chats and Queue share another. At smaller widths each pair stacks. Indent queued work under its parent and put failures beside the work.
- **Board** keeps the next step and any waiting question above the tickets. Give each column equal space. Wrap the columns in order if seven cannot fit. Put the worker and its state on separate lines. **Project** shows the selected ticket and note box above Live agents.
- **Agents** leads with working, waiting, blocked and done today. Keep missing sources and blockers beside the counts. Put working rows first on each PC. Align state and age on the right. At narrow widths stack the details and use two counts per row. Selecting an agent opens the full details directly below it.
- **Team** puts availability and the queue before models and roles. **Workers** keeps the job, state, reason and action together. **Settings** pairs accounts with privacy and keeps appearance in its own row.
- **Needs you** uses a quiet inbox when empty. Show the alert badge and answer controls only while items wait. Keep a long question and its options together.

## Words and evidence

Lead with the number, as in **3 running**. Distinguish open tabs, active work and queued messages. A reserved worker is part of the free count. Separate waiting workers from busy ones. Say **Unknown** for missing data. Name unavailable sources beside partial counts. Show a target as a target and keep the actual limit unknown until reported.

Board and Agents share one chart design. Each uses its own existing data. Scale 24 bars to the busiest local hour. Label single digits above the bars and include an hour key for larger counts. Hover for an exact hour and count. A confirmed empty hour has a baseline. Missing history gets an explanation.

## Color and interaction

Daylight uses pale surfaces with teal accents. Midnight uses dark surfaces with cyan accents. Night mode uses Midnight and keeps the saved theme. Unix and Neon remain available. Use an accent for selection, green for ready, amber for attention and red for errors or questions that need a response. Always include a state label.

Check body text at 4.5 to 1 or higher and dim text at 3 to 1 or higher. Keep the focus border in place so Tab and Shift+Tab leave the layout steady. Hover and press feedback is immediate. Keep motion within 120 ms and respect Reduce motion in Settings.

## Windows gallery

The native app ran with temporary homes, sample projects, chats, workers and status files. Local process detection can also reflect tools running on the test PC. The night examples use the Midnight palette with overnight work off. Chats and Queue are scrolled positions on Home. Project is the selected ticket on Board.

| View | Day | Night |
| --- | --- | --- |
| Home | [Daylight](screens/2026-12-25/home-day.png) | [Midnight](screens/2026-12-25/home-night.png) |
| Chats | [Daylight](screens/2026-12-25/chats-day.png) | [Midnight](screens/2026-12-25/chats-night.png) |
| Queue | [Daylight](screens/2026-12-25/queue-day.png) | [Midnight](screens/2026-12-25/queue-night.png) |
| Board | [Daylight](screens/2026-12-25/board-day.png) | [Midnight](screens/2026-12-25/board-night.png) |
| Project | [Daylight](screens/2026-12-25/project-day.png) | [Midnight](screens/2026-12-25/project-night.png) |
| Team | [Daylight](screens/2026-12-25/team-day.png) | [Midnight](screens/2026-12-25/team-night.png) |
| Agents | [Daylight](screens/2026-12-25/agents-day.png) | [Midnight](screens/2026-12-25/agents-night.png) |
| Agent detail | [Daylight](screens/2026-12-25/agent-detail-day.png) | [Midnight](screens/2026-12-25/agent-detail-night.png) |
| Workers | [Daylight](screens/2026-12-25/workers-day.png) | [Midnight](screens/2026-12-25/workers-night.png) |
| Settings | [Daylight](screens/2026-12-25/settings-day.png) | [Midnight](screens/2026-12-25/settings-night.png) |
| Needs you | [Daylight](screens/2026-12-25/needs-you-day.png) | [Midnight](screens/2026-12-25/needs-you-night.png) |
| Needs you with questions | [Daylight](screens/2026-12-25/questions-day.png) | [Midnight](screens/2026-12-25/questions-night.png) |

[Earlier polish captures](screens/2026-12-26/) include a running side agent.
