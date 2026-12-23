# ProjMap for Windows

`projmap-win/` is the Windows build of ProjMap: a small GPUI desktop app that
keeps a simple local map of your coding projects (`README.md`, `AGENTS.md`,
`TODO.md` checks, git status, one folder = one repo). It is a separate program
from BuffDeck and is not embedded in the BuffDeck binary.

## Build

```sh
cargo build --release --manifest-path projmap-win/Cargo.toml
cargo test --manifest-path projmap-win/Cargo.toml
```

The binary is written to `projmap-win/target/release/projmap.exe` (or
`projmap-win/target/debug/projmap.exe` for a debug build).

## Where BuffDeck looks for ProjMap (Windows)

BuffDeck's WORKBENCH MAP button, command palette action, `buffdeck-msg` and
the control API call `project::open_projmap()`. On Windows it looks in this
order and uses the first file that exists:

1. `BUFFDECK_PROJMAP_BIN` (then `PROJMAP_BIN`) environment variable when it
   points to a file.
2. `projmap.exe` in any folder on `PATH`.
3. Next to the BuffDeck binary: `<buffdeck.exe folder>\projmap.exe`, then
   `projmap-win\target\{release,debug}\projmap.exe` under the BuffDeck folder
   and the three folders above it (so `<repo>\target\debug\buffdeck.exe` finds
   `<repo>\projmap-win\target\debug\projmap.exe`, and a packaged `projmap.exe`
   next to `buffdeck.exe` is found first).
4. Under the user profile: `%USERPROFILE%\Projects\projmap\target\{release,debug}\projmap.exe`
   and `%USERPROFILE%\Projects\projmap-win\target\{release,debug}\projmap.exe`.

On Linux the order is the same as before: `PROJMAP_BIN`, `projmap` on `PATH`,
then `~/Projects/projmap/target/{release,debug}/projmap`.

## Launch and focus

- Not running: BuffDeck starts `projmap.exe` detached (no console window, working
  folder = the home folder from `config::home_dir()`) and returns.
- Already running: BuffDeck finds the running PIDs with
  `tasklist /FI "IMAGENAME eq projmap.exe" /FO CSV /NH`, looks for a visible
  top-level window of that process (title containing "ProjMap"), restores it
  if minimized and brings it to the front with `SetForegroundWindow`. If no
  window matches yet, it falls back to a hidden PowerShell
  `AppActivate('ProjMap')` call. Linux keeps the Hyprland `hyprctl` focus.
- Helper commands (`tasklist`, PowerShell) run with `CREATE_NO_WINDOW`, so no
  console window flashes on the desktop.

### Project actions (Windows)

- **New Freebuff chat**: `wt.exe -w new new-tab -d "<path>" cmd.exe /K freebuff`.
  `-w new` always opens a real new Windows Terminal window; `cmd.exe /K`
  resolves the npm `freebuff.cmd` shim and keeps the window open if the CLI
  exits with an error. If `wt.exe` is missing: `cmd.exe /C start "" freebuff`
  with the project folder as the working folder.
- **Terminal here**: `wt.exe -w new new-tab -d "<path>"`. Fallback when
  `wt.exe` is missing: `cmd.exe /C start "" cmd.exe /K cd /d "<path>"`. The
  fallback passes every token as its own argument, so Windows quotes paths
  with spaces (a hand-built `cmd` string with quotes breaks through
  `cmd.exe /C`).
- **Open folder** and **Open GitHub**: `explorer.exe "<target>"` with one
  quoted argument. Explorer opens folders in File Explorer and plain http(s)
  URLs (no query string or fragment, such as the normalised
  `https://github.com/...` link) in the default browser. Explorer can mishandle
  URLs with `?` on some Windows builds; ProjMap strips any query string or
  fragment from web links. Open GitHub is enabled only for GitHub or other
  plain http(s) remotes; an ssh/git remote gets no web link.

## Freebuff Desktop state (read-only)

The **Freebuff** tab reads the Freebuff Desktop project index. The packaged
Windows app (Electron, `%LOCALAPPDATA%\Programs\@codebufffreebuff-desktop`)
resolves its state with `os.homedir()` and writes
`%USERPROFILE%\.config\freebuff-desktop\state.json`. Its Electron `userData`
folder is `%APPDATA%\Freebuff` (cache, preferences, logs, orchestrator
bundles). `freebuff_state_path()` therefore looks at these candidates in
order and picks the first one that has `state.json` or `state.json.bak`. When
none has a state file, it keeps the profile default (an existing AppData
folder alone, such as the Electron userData folder, never selects a state
path):

1. `FREEBUFF_DESKTOP_STATE_PATH` when set (the override the official app
   honors and hands to its agent shells). It is the first candidate; if it has
   no state file, the normal order continues.
2. `%USERPROFILE%\.config\freebuff-desktop\state.json` (verified real path of
   the Windows app), then the home folder's
   `.config\freebuff-desktop\state.json` when it differs from `%USERPROFILE%`.
3. `%APPDATA%\freebuff-desktop\state.json`.
4. `%APPDATA%\Freebuff\state.json` (Electron userData folder).

Linux/macOS use the same override and `$HOME/.config/freebuff-desktop/state.json`.
An empty `.config\freebuff-desktop` folder no longer hides a real state file
under AppData. `state.json.bak` is used when `state.json` is missing or
broken, and `local-projects/` next to the chosen state file is scanned too.

## Tests

Run `cargo test --manifest-path projmap-win/Cargo.toml`. Tests use temp folders,
fake process output and a headless test binary; they never start a visible
ProjMap window.

- **projmap-win tests cover:** map load/save/backup (including plain Windows
  paths from verbatim canonical paths) and discovery; project
  create (with Windows-safe name checks: no device names or trailing dots/spaces),
  existing-folder link (full Windows paths, printable characters and `~`/`~\`
  home shortcuts) and remove (present or missing entry, folder untouched,
  removed entry stays off the map after reload); checks and structure repair; git
  info and branch counts (origin/upstream remote, reflog, worktree `.git` +
  `commondir`, packed refs, detached HEAD); stats scans, formatting and health;
  Freebuff Desktop state path/candidates (including missing-override fallback),
  local-projects scan and lock strip;
  project list views, fuzzy search (full names and Windows paths), sort modes,
  palette (selection window and row count), frecency and status lines; and the
  Windows Terminal / `cmd.exe` /
  Explorer argument builders.
- **BuffDeck-side claims:** the lookup order in "Where BuffDeck looks for
  ProjMap (Windows)" and the launch/focus steps in "Launch and focus" describe
  BuffDeck's `src/project/projmap.rs`; their tests live in the BuffDeck tree,
  not in projmap-win.
- BuffDeck never sends prompts to ProjMap; it only opens and focuses the app.
