# BuffDeck ONE · Astra design guide

31 December 2026 · Windows · [Open the comparison gallery](screens/astra/index.html)

Home answers two questions first. Which PC is working, and who is talking? Agents explains the work. Needs you explains the next decision. Board follows the selected project. Team, Workers and Settings keep operating details out of the way.

The [before](screens/astra/before/) and [after](screens/astra/after/) sets use the native application, isolated homes and sample data. Open the HTML file locally. Choose **Compare** to see both versions or select an image to inspect its pixels. Each screen has Midnight and Daylight captures at 1280 × 720, 1024 × 640, 1280 × 720 with the app scale set to 125%, and 404 × 720 with an 84 px rail and 320 px remaining. App scaling affects scale-aware controls. Windows display scaling was unchanged.

## Home · C1–C3

[Previous Home](screens/dashboard/home-midnight-1280x720-100.png) · [Current Home](screens/finish/C3/home-midnight-1280x720-100.png) · [Pinned Buffy](screens/finish/C3/buffy-midnight-1280x720-100.png) · [Narrow](screens/finish/C3/home-midnight-404x720-100.png)

Click Buffy to bring the existing question field above the PC rows. Click again to return it to its regular position. The pin lasts for the current session. The face reflects reported speech, pending decisions or an available shortcut. It never starts audio capture. The Home donut totals the three displayed current states. Done today stays separate. A missing or zero total has no donut. See [the handoff](BUFFDECK-FINISH.md) for the planned history and acceptance layers.

## Shared dashboard

[Dashboard pass screenshots](screens/dashboard/README.md) cover Home, Agents, Needs you and Team. The earlier comparison gallery preserves the first Astra pass.

Home links to Agents, Usage and Needs you. The update line identifies how many PCs have reported. The UI shares one in-memory snapshot, exported as `dashboard.json` in the Buffy loop directory. Read `captured_ms` for collection time and `decisions_read_ms` for decision updates. Existing CLI files remain available. The project directory still owns the work. Sending an answer checks the live source.

Shared questions can include `project`, `chat`, `owner: assisted`, `recommendation: Retry` and `reason: Keep the draft` in front matter. The guide names the sender as the source only when the reply path exists and one option matches. Previous and next move the current question to the top without answering it.

Team and Needs you share usage reports from `flock/home/status/usage.md`. For example, `Kilo - 73% left | pc: asus | reset: 19:30` gives a measured balance. `Grok - out | pc: legion | next try: 21:45` gives a retry time. A retry does not predict the reset. A missing report stays unknown. Unknown activity history has no chart.

## Design language

Use the shared [type and spacing](../src/views_one/style.rs) and [palettes](../src/theme.rs). Measurements are logical pixels. In Windows use Segoe UI for actions and headings, and Cascadia Mono for compact times. Use the platform fallback if unavailable.

| Token | Value | Purpose |
| --- | --- | --- |
| Spacing | 4 / 8 / 12 / 16 / 24 | Icon gap, controls, panels, page, closing space |
| Radius | 4 / 8 | Controls and cards |
| Page | 20 bold / 28 | Page name |
| Section | 14 semibold / 20 | Card label |
| Body | 13 / 18 | Choices, actions, descriptions |
| Small / mono | 12 / 11 | Source, time, chart key |
| Emphasis | 15 / 16 / 18 / 24 | PC name, question, load, Home count |

| Role | Midnight | Daylight |
| --- | --- | --- |
| Base / inset | #08090C / #040507 | #F4F3FB / #ECEAF6 |
| Panel / hover | #111318 / #1A1D24 | #FFFFFF / #F2F5FC |
| Line / strong line | #282C35 / #454B58 | #DDD9EE / #B6C2D8 |
| Text / secondary / quiet | #F7F8FB / #CDD1DC / #A0A7B6 | #131A2A / #37435C / #4D576A |
| Primary / supporting | #FF5263 / #81DCFF | #6238BC / #125F94 |
| Success / attention / problem | #68E6B2 / #FFD073 / #FF8995 | #436A0D / #9A4608 / #B4173A |
| ASUS / AW | #BDA4FF / #79DBFF | #6337BF / #00698C |
| Legion / additional PC | #FF99B3 / #83EAC2 | #A7355B / #146845 |

### Interaction and wording

Use the panel and fine line at rest. Tint the active destination. On interactive controls, brighten the border or surface on hover, use an amber keyboard focus outline and lower opacity on press. Unavailable actions are omitted or shown as secondary text. Read-only values do not behave like buttons. Keep the original record available when shortening a title. A missing report is **Unknown**. Show zero only for an observed count. Use a reading message while loading, a short empty explanation when a scan finishes, and the actual reason on error. Keep motion local to the leader, heavy load and Buffy. Reduce motion freezes all three. No spinner.

| Use | Avoid in new UI |
| --- | --- |
| Working, Waiting, Blocked, Off, Unknown, Needs you, Done, Running, Queued | BUSY, STALE, MISSING, NOT CHECKED, READY as a replacement for missing data |
| 3 running, 2 waiting, 1 blocked, 4 done today | running 3, total 0 when a report is absent |
| Home, Board, Team, Agents, Workers, Settings, Needs you | destination IDs and internal module names |
| Start, Open folder, Pin, This PC, Ask, Refresh, Send, Cancel | dispatch, inject, reroute, PTY |
| Only Alex decides, Buffy can help, Buffy handles this, Buffy’s pick | escalation level, ownership tier, auto-approval |
| Chat, Project, PC, Talking now, beat 30 s ago | inbox path as a project, heartbeat timestamp as a job age |

These are the preferred labels for shared states and controls. Service names, quoted questions, answer choices, job titles, paths, diagnostic messages and legacy tools retain their source wording. Worker availability labels such as “Not found” describe installation separately.

## Home

[Before](screens/astra/before/home-midnight-1280x720-100.png) · [Day](screens/astra/after/home-daylight-1280x720-100.png) · [Narrow](screens/astra/after/home-midnight-404x720-100.png)

![Live board at night](screens/astra/after/home-midnight-1280x720-100.png)

Draw **Live board** above projects. Keep **PC workload** and **Agents** together, stacked below 970 px. Show ASUS, AW, Legion, then other PCs. Use the trusted CPU reading as the meter length and the existing job count beside it. An unconfirmed reading leaves the track empty with Unknown. Old beats retain age and lose live load. Age fades to quiet over three minutes. Use yellow at 50%, green at the high end and moving rainbow digits strictly above 50%. An explicit live work report beginning “Out of usage” takes priority in red, including any time supplied there. Never derive quota from CPU. Hover for reported work, job and hardware details.

Center the crown above the reported leader. Cycle its hue and brightness over 1.6 seconds. With reduced motion use steady gold. A recent unmuted voice snapshot can replace the wide header status with the channel and **Talking now**. No waveform. Local tab activity and the reported agent counts have different scopes. See the sample talking state in [Midnight](screens/astra/states/talking-midnight-1280x720-100.png) and [Daylight](screens/astra/states/talking-daylight-1280x720-100.png).

Project tiles show folder state and pins. Keep **Find a project**, **Open folder**, **Start a project** and **Assistant** below the board. A search miss reads “No project matches that name.” Freebuff chats, Freecode queue and Chat activity remain below. Missing histories get an explanation.

## Agents

[Before](screens/astra/before/agents-midnight-1280x720-100.png) · [Day](screens/astra/after/agents-daylight-1280x720-100.png) · [Narrow](screens/astra/after/agents-midnight-404x720-100.png)

![Activity and agents by PC](screens/astra/after/agents-midnight-1280x720-100.png)

Read **Activity** and **Agents by PC** from the same agent report. Show four counts, named missing sources, blocked reasons, and a 24-hour **Finished by hour** chart scaled to the busiest hour. Hover for an exact count. Missing completion history gets an explanation. An observed empty hour gets a baseline. With no rows show “No agents yet.” A selected row opens Name, Detail, Since, State file, Last line and Job or file in place. The list preserves every reported type, including chats, local tools, service workers and twins. Time fades with age. A missing time reads Unknown.

## Needs you

[Before](screens/astra/before/needs-midnight-1280x720-100.png) · [Day](screens/astra/after/needs-daylight-1280x720-100.png) · [Narrow before](screens/astra/before/needs-midnight-404x720-100.png) · [Narrow after](screens/astra/after/needs-midnight-404x720-100.png)

![Question guide and inline answer](screens/astra/after/needs-midnight-1280x720-100.png)

“Tap a question for help. Answer right here.” Buffy’s guide follows the selected question. Label each item individually so the order stays aligned with the arrow keys. The colored label, project and PC precede the chat and time. An inbox path supplies no project name. Long questions wrap. Show choices beneath the consequence. One tap sends the chosen option. Number keys 1–9 apply to the selected item. Free text opens here, Enter sends and Esc cancels. An unanswered item stays in place after an error. Recent answers show the sent choice.

| Group | Treatment | Decision |
| --- | --- | --- |
| Only Alex decides | Amber | Approvals, free text and other choices without a supported suggestion |
| Buffy can help | Accent | Buffy suggests Retry for blocked local jobs. Shared questions can carry a sender suggestion. Alex chooses. |
| Buffy handles this | Green | A read-only shared blocker has no reply action. Its sender clears it. |

Power, Agents, Usage, Connections and Latest notices stack below the questions under 900 px. Missing status reads Unknown. Use “Reading questions…” before the first scan and “Nothing needs you” with the last read time after a confirmed empty scan.

## Board

[Before](screens/astra/before/board-midnight-1280x720-100.png) · [After](screens/astra/after/board-midnight-1280x720-100.png) · [Day](screens/astra/after/board-daylight-1280x720-100.png)

See the populated board in [Midnight](screens/astra/states/board-midnight-1280x720-100.png) and [Daylight](screens/astra/states/board-daylight-1280x720-100.png). Keep the project name and folder first. **Project steps** leads into seven wrapping ticket columns and **Live agents**. Display the next action, a Needs you link when applicable, and ticket age. Open selected detail and notes in place. A missing folder offers **Go to Home**. Empty columns say “No tickets”. Unavailable activity stays unknown. Folder checks and failed actions retain their messages.

## Team

[Before](screens/astra/before/team-midnight-1280x720-100.png) · [After](screens/astra/after/team-midnight-1280x720-100.png) · [Day](screens/astra/after/team-daylight-1280x720-100.png)

Repeat the PC rows above **Availability**. Keep **Freecode**, **Free sources**, **Models**, **Roles** and **Project settings** below. Use the existing engine checks, provider availability and reset time. Without a provider show “Availability unknown”. Show sign-in and failure reasons beside the affected engine. Refresh repeats the existing check.

## Workers

[Before](screens/astra/before/workers-midnight-1280x720-100.png) · [After](screens/astra/after/workers-midnight-1280x720-100.png) · [Day](screens/astra/after/workers-daylight-1280x720-100.png)

**Workers by activity** orders reported slots by recency. Put job and source beside the state, with elapsed time when supplied. Keep the selected border. **Open job** appears for a job file and **Send job** for an eligible target. The draft is inline. A slot without an action stays read-only. Show missing activity separately from a missing installation. Preserve open and send errors.

## Settings

[Before](screens/astra/before/settings-midnight-1280x720-100.png) · [After](screens/astra/after/settings-midnight-1280x720-100.png) · [Day](screens/astra/after/settings-daylight-1280x720-100.png)

Pair **Accounts** with **Privacy and consent**. Place **Appearance** across the page, followed by **Models** and **Advanced**. Show actual account and consent settings including Off. **Open team** goes to model choices. Night mode uses Midnight without changing the saved theme. Existing account, privacy and workbench tools remain accessible.

## Choices and limits for Alex

- Midnight uses red for actions and ice blue for supporting detail. Daylight keeps its violet accent. The fourth PC gets mint. Later PCs reuse it.
- New profiles start on Home in Midnight. An explicit saved layout or theme still wins. The seven ONE destinations share one shell. The older workbench remains accessible for tools outside this pass.
- Show CPU and provider percentages only with supporting reports. Quota resets, historical work and current load are distinct. The UI cannot supply a per-PC exhaustion time when the source lacks one.
- Decision records carry the owner, recommendation, reason and source. Sender-owned items without a reply path are read-only. No automatic reply, retry or approval was added.
- The gallery uses sample data and a fixed, read-only agent report in temporary homes. It demonstrates presentation, not a live three-PC test. Some tools are detected locally. No real messages were sent.
- One idle sample on Home with motion on, Windows unoptimized debug build, 1280 × 720, hidden desktop, five seconds, measured 37.2% of one logical CPU and 95.9 MiB working set. The fixed sample report prevented the test instance from replacing it. This is a baseline only. No speed work in this pass.

## First Astra pass verification

Windows passed cargo fmt --check, cargo clippy --all-targets -- -D warnings and cargo test --bin buffdeck with 1,331 passed, 0 failed and 9 ignored. The clean PATH included the Rust toolchain, Windows system tools, Git for Windows including its usr/bin utilities, Python and Node. The test suite calls true, false and sleep. The screenshot check verified dimensions and the selected rail destination for all 112 comparisons. Four extra pictures demonstrate speech and a populated board. The final lint simplification to the age-color fallback has no visual effect.

The gallery is a visual check. Linux rendering, physical cross-PC synchronization, voice playback, a real exhaustion event, every keyboard and pointer state and delivery to live accounts were outside the checks performed.
