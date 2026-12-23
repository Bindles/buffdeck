# Start my tools on launch

BuffDeck can start this PC's tools once when it launches. This replaces the old
ssh bring-up after wake. There is no ssh and no remote run. Wake on LAN in
Fleet stays as it is: it only sends the magic packet.

## How it works

1. Open **CONFIG** and turn **START MY TOOLS ON LAUNCH** to **ON**. It is OFF by
   default.
2. Edit `<buffdeck_home>/pcs.json` (same folder as `settings.json` and
   `network_macs.json`).
3. On the next BuffDeck launch, BuffDeck finds this PC's entry by local IP, then
   by host name, and starts the tools in its `tools` list once.

It stays light: no watcher, no polling, no timer, no background thread and no
daemon. BuffDeck starts the listed programs once in the existing startup path,
then does nothing. Missing tools are skipped silently. Each skipped tool gets
one line in the app log only, for example `tool missing, skipped: ...`. The
Fleet card does not show a line or toast for tool starts.

Each tool line is a path or a command line with optional arguments. Quotes
group paths with spaces. `%VAR%`, `$VAR`, `${VAR}` and a leading `~` or `$HOME`
expand from the running environment. If a tool is missing, BuffDeck logs it and
continues to the next tool.

## Starter `pcs.json`

This example has Nick's tools for the three PCs. ASUS gets Freebuff Desktop and
freecode. aurora13 gets lan-mouse, Helium with freecode.sh, and Freebuff Desktop
if present. The legion gets Freebuff Desktop only. Replace paths if a tool is
installed in a different place. If Helium's command is `helium` on aurora13,
change `helium-browser` to `helium`.

```json
{
  "version": 1,
  "pcs": [
    {
      "name": "ASUS",
      "ip": "10.0.0.184",
      "mac": "60-CF-84-A9-FA-A0",
      "os": "windows",
      "tools": [
        "%LOCALAPPDATA%\\Programs\\@codebufffreebuff-desktop\\Freebuff.exe",
        "freecode"
      ]
    },
    {
      "name": "aurora13",
      "ip": "10.0.0.157",
      "mac": "",
      "os": "linux",
      "tools": [
        "lan-mouse",
        "helium-browser https://freecode.sh/",
        "~/.local/bin/freebuff.AppImage"
      ]
    },
    {
      "name": "legion",
      "ip": "",
      "mac": "",
      "os": "windows",
      "tools": [
        "%LOCALAPPDATA%\\Programs\\@codebufffreebuff-desktop\\Freebuff.exe"
      ]
    }
  ]
}
```

Fields: `name`, `ip`, `mac`, `os`, and `tools` (one tool per line). IP and MAC
may be empty when the host name is enough, as for the legion until its IP and
MAC are known. Old E3 fields `user` and `bringup` are ignored. If there is no
entry for this PC, or `tools` is empty, nothing starts.

## Wake status today

- ASUS (`10.0.0.184`, `60-CF-84-A9-FA-A0`) is the only box that currently has
  wake armed in Windows.
- aurora13 now has BIOS wake enabled.
- The legion still needs its BIOS and Windows wake settings.

Wake-on-LAN must be enabled in the target PC BIOS and Windows. The old
`scripts/bringup` scripts and ssh bring-up were removed in E4 so there is one
clear path: wake is a wake packet, and tools start locally when BuffDeck opens.
