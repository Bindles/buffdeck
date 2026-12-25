# buffdeck-mcp: flock tools over MCP

`buffdeck-mcp` is a small local MCP server (stdio JSON-RPC 2.0, `tools/list` and `tools/call`) for the flock folder. Any agent that speaks MCP can drive cards, workers and inbox messages through it.

It reads and writes the flock files on disk. Default root: `C:\Users\B1NDL\flock` (also `--root PATH`, `BUFFDECK_FLOCK_DIR` or `FLOCK_ROOT`).

## Paths used

- `home/leader` - leader name (crown flag)
- `home/accounts.json` - machines `asus`/`aw`/`legion`, accounts, inbox seats, seat aliases
- `home/paths/<machine>.json` - real paths per machine (worker `path` must be inside one)
- `home/presence.txt`, `home/pcs/<pc>.md`, `home/status/<seat>.json` - presence, load, seat state
- `home/jobs/queue.md` - the one queue (`# open | ID | owners | body [| Project: ...]` cards and job rows)
- `home/jobs/ledger.md` - card states `queued | running | done | blocked` and the blocked reason
- `inbox/<seat>/` - messages (`send_message` writes one file here)
- `jobs/<machine>/{new,cur,dead}/` - remote worker job files and dead jobs
- `jobs/<machine>/workers/` - worker records (`<id>.json`) and logs (`<id>.log`)
- `home/etc/flock.conf` - optional path list (read when present)

## Tools

| Tool | What it does |
| --- | --- |
| `flock_status` | Machines `asus`/`aw`/`legion`: presence, box state, load (cpu/ram), accounts, inbox seats, paths, leader. |
| `cards_list` | Queue cards with state `queued`/`running`/`blocked`/`done` and blocked reason. Optional `state`, `machine`. |
| `card_take` | Take one queued card for a machine (`card`, optional `machine`). Refuses done, blocked or already running cards. Sets ledger and queue header to `running`. |
| `card_done` | Finish a card as `done`, or as `blocked` when `reason` is given. Updates ledger and queue header. |
| `worker_start` | Start a `kilo`/`opencode`/`freecode` worker on a card for a machine (`machine`, `card`, `kind`, optional `path`, `prompt`). Local machine opens one tab in the `buffy-workers` Windows Terminal window (tmux session on Linux), titled with the card id and started in the worker's folder; a remote machine gets a job file in `jobs/<pc>/new/`. |
| `worker_stop` | Stop a worker by `id` or by `card` (`machine` optional). Kills the local process or moves the queued job file to `jobs/<pc>/dead/`. |
| `worker_logs` | Last lines of a worker log (`id` or `card`, optional `tail`). Remote queued jobs show the job or answer file. |
| `send_message` | Write a message to a box inbox (`to`, `text`, optional `subject`, `from`). `to` is a machine id or an inbox seat. |
| `find_work` | Next queued cards for a machine (default: local machine). Optional `machine`, `limit`. |
| `last_try` | Recent tries: worker records, dead job files, box tries and blocked ledger rows. Optional `machine`, `card`, `limit`. |

Workers use shell and files only. There is no screen capture and no desktop control.

## Example

Start the server (newline-delimited JSON-RPC on stdin/stdout):

```sh
buffdeck-mcp --root C:\Users\B1NDL\flock
```

Configure an MCP client:

```json
{
  "mcpServers": {
    "buffdeck": {
      "command": "buffdeck-mcp",
      "args": ["--root", "C:\\Users\\B1NDL\\flock"]
    }
  }
}
```

One session, one `tools/call` per line:

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"agent","version":"1"}}}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"flock_status","arguments":{}}}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"find_work","arguments":{"machine":"aw","limit":3}}}
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"card_take","arguments":{"card":"VC-3","machine":"aw"}}}
{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"send_message","arguments":{"to":"aw","text":"started on VC-3"}}}
```

Each `tools/call` reply is `{"jsonrpc":"2.0","id":N,"result":{"content":[{"type":"text","text":"<JSON>"}],"isError":false}}`. On a tool error `isError` is `true` and the text is `{"ok":false,"error":"..."}`.

## Environment

- `BUFFDECK_FLOCK_DIR` / `FLOCK_ROOT` - flock root
- `BUFFDECK_MCP_MACHINE` - local machine id (default `asus`)
- `BUFFDECK_MCP_KILO` / `BUFFDECK_MCP_OPENCODE` / `BUFFDECK_MCP_FREECODE` - worker binary per kind (default: the kind name)
- `buffdeck-mcp --help` lists the tools and environment

Local workers run `<kind> run [--auto] <prompt>` in the given path with stdout and stderr in `jobs/<machine>/workers/<id>.log`. Each live worker gets one tab in the one terminal container (`buffy-workers`); the tab closes when the worker exits or its card ends, and closing the window ends all its workers. The window starts minimized and only comes forward from the FOCUS button in the WORKERS card. Set `BUFFDECK_WORKER_TABS=off` (or `BUFFDECK_MCP_TABS=off`) to use the direct hidden spawn fallback. A worker record stays `running` until `worker_stop`; `worker_start` refuses a second active worker for the same card and machine.
