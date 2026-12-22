# ONE slice fixtures

| File / folder | What it is for |
| --- | --- |
| `demo-app/` | A small project folder: `AGENTS.md` map, `context.md`, one spec, four tickets in different stages (building, review + needs you, spec, inbox), one review, one run log, and `.agents/` sequence/shelf/catalog files. Used by the walk test and the BOARD. |
| `picker_freebuff_limit.txt` | Freebuff CLI model picker after a limit: paid rows on top, a free section, `> Beam 1.0` selected, one training-notice free row, footer current model. |
| `picker_no_free.txt` | The same picker with only `Paid plan` rows: the fallback must stop, never pick paid. |
| `picker_promo.txt` | Free picker with a promotional row: a plain free row wins. |
| `picker_no_picker.txt` | Plain terminal text: no picker detected. |
| `picker_session_busy.txt` | The "paid session is in use elsewhere" blocker from the user screenshot: detect and re-route, never auto-press "take over". |
