# Agent interface research map

Date: 2026-12-23.

- **rs-rdm path: NOT FOUND on this PC.** Searched `C:/projects`, `C:/projects/contrib`, `C:/Project`, `C:/Users/B1NDL` (incl. `.config`, `freebuff-desktop/local-projects`, `Projects`, `Work`, `Documents`, `OneDrive`, `Downloads`), the a2a mailbox, and GitHub (`Bindles` repos, `gh search`). No `rs-rdm/agent-interface-reports/` was written because the repo does not exist here. See `findings/repo-compare.md` §1.
- **rs-sdk clone path:** `C:/Users/B1NDL/.config/freebuff-desktop/local-projects/747770a6-e83f-441d-a2c5-3c4c71a3bfd2/rs-sdk` (fork `Bindles/rs-sdk`, branch `fix/good-first-issues`).

## Reports (all in `research/agent-interface/`)

| Report | What it covers |
| --- | --- |
| `README.md` | One paragraph: what this research is. |
| `MAP.md` | This file: every report path and where rs-rdm / rs-sdk live. |
| `findings/video-1.md` | Full watch, take 1 of the talk "RuneScape Bench: MMOs for Agents" by Max Bittker (38 frames viewed). |
| `findings/video-2.md` | Full watch, take 2 of the same talk (OCR of 188 frames, 20 viewed). |
| `findings/video-3.md` | Full watch, take 3 of the same talk (20 frames viewed, plus web sources). |
| `findings/video-merged.md` | What the three watches agree on, what they disagree on, real numbers vs the missing "10000x+" claim, best quotes with timestamps. |
| `findings/repo-compare.md` | rs-rdm (not found) vs rs-sdk: what the rs-sdk interface gives an agent, where the idea came from, lessons for Buffy. |
| `findings/buffy-current.md` | What Buffy has now (C:\projects\buffy, voice, freecode, a2a, buffdeck ctl) and 15 places where Buffy acts blind or through clicks. |
| `findings/design-notes.md` | Working notes for the agentview design. |
| `DESIGN.md` | Recommended interface: one state, two doors (humanview and agentview), state shape, reads, actions, events, ledger, hard rules, and the ordered build plan for the agent part in buffdeck. |

When copied to rs-rdm (`<rs-rdm>/agent-interface-reports/`), every file is copied with the same name and folder shape.

## Other places

- Talk: https://www.youtube.com/watch?v=cNm4zyUtWj0 (46:54, Recurse Center, Max Bittker).
- Local video and transcript used by the video cards (temp, not in the repo): `C:/Users/B1NDL/AppData/Local/Temp/agent-interface-video/` (`video.mp4`, `transcript.txt`).
- rs-sdk bench repo named in its README: https://github.com/MaxBittker/rs-bench
