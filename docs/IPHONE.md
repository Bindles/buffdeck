# iPhone support: run BuffDeck from Shortcuts

The iPhone talks to the PC over SSH with one restricted key. That key can run
only one command on the PC: `buffdeck-msg phone`. It cannot open a shell, read
files, or forward ports. The Shortcuts app sends the script text as
`SSH_ORIGINAL_COMMAND`, and BuffDeck treats it as data, never as shell.

The key gives two paths. `send` queues a prompt for a non-Freebuff provider
slot (**worker queue**). `handoff` asks Freebuff to do a computer-use task:
the request waits in WORKBENCH → Freebuff center → **HANDOFFS · FOR
FREEBUFF**, and the user on the PC presses **Use in Freebuff** and then Enter in
the Freebuff chat. Freebuff stays manual on the PC. The hosted web workbench at
`hosted/` also works in iPhone Safari and can be added to the Home Screen; it
is a text-only helper with no computer use.

## Commands the phone key accepts

| Script (Shortcuts) | Result |
| --- | --- |
| `status` | `N pending` plus the last 8 jobs as `<id> <target> <status>`, then `N handoffs for Freebuff`. Prompt text is never shown. |
| `send <target> <prompt>` | Queues one job and prints `Queued <id> for <target>. Delivery requires BuffDeck running.` |
| `cancel <id>` | Cancels a pending job. Finished jobs cannot be cancelled. |
| `handoff <text>` | Saves a computer-use handoff for Freebuff and prints `Handoff <id> saved for Freebuff. ...`. The text is never echoed; it waits for **Use in Freebuff** on the PC. |
| `help` | One-line usage and the target list. |

- Targets: enabled non-Freebuff worker slots (`kilo`, `opencode`, `antigravity`,
  `luna`, `local`) or role targets (`heavy`, `support`). `freebuff`, `desktop`,
  `reserved`, and `all` are refused. A disabled slot is refused.
- Limits: 8,000 characters per prompt, 32 pending jobs, one target per job.
- Handoff limits: 8,000 characters, 32 open handoffs, line breaks kept,
  control bytes stripped, common secrets redacted. A handoff never types into
  a Freebuff tab by itself; it only waits for the PC user in the Freebuff
  center ([docs/COMPUTER-USE.md](COMPUTER-USE.md)).
- Delivery: the running BuffDeck app auto-launches the target's isolated
  provider terminal and types the prompt. With BuffDeck closed the job waits
  as pending. Prompts are collapsed to one line, control bytes are stripped,
  and common secrets are redacted before saving.
- A refusal exits with status 1 and prints the reason on stderr.

## 1. PC setup (Linux, or WSL Ubuntu on Windows)

Run these steps as the same Linux user that runs BuffDeck. The worker queue and
settings live in that user's BuffDeck home folder, so the key must belong to
that user.

1. Install the helper so `buffdeck-msg` exists:

   ```sh
   scripts/install.sh          # installs buffdeck-msg in ~/.local/bin
   ```

2. Install and start an SSH server in the Linux environment (WSL Ubuntu):

   ```sh
   sudo apt install -y openssh-server
   sudo service ssh start      # or: sudo systemctl enable --now ssh
   ss -ltn | grep ':22'
   ```

3. Make the SSH port reachable from the iPhone on your home LAN.

   - **Linux PC:** use the PC's LAN IP. Allow port 22 in the firewall for the
     local network only.
   - **WSL2 on Windows:** LAN traffic to port 22 reaches Windows, not WSL, by
     default. Pick one option:
     - **Mirrored networking (Windows 11 22H2+):** add to
       `%USERPROFILE%\.wslconfig`:

       ```ini
       [wsl2]
       networkingMode=mirrored
       ```

       Then run `wsl --shutdown`, start WSL again, and start `ssh` inside WSL.
       Windows Firewall must allow TCP 22 on the Private network.
     - **Port proxy:** forward a Windows port (for example 2222) to the WSL sshd:

       ```powershell
       $wsl = (wsl hostname -I).Trim().Split(' ')[0]
       netsh interface portproxy add v4tov4 listenport=2222 listenaddress=0.0.0.0 connectport=22 connectaddress=$wsl
       New-NetFirewallRule -DisplayName "BuffDeck phone SSH" -Direction Inbound -Protocol TCP -LocalPort 2222 -Profile Private -Action Allow
       ```

       Use Port `2222` in Shortcuts. The WSL IP can change after a restart; run
       the `netsh` line again if the phone cannot connect.

   Keep this port on your private network. Do not expose SSH to the internet.

4. In the iPhone **Shortcuts** app, add **Run script over SSH**. Tap **Show
   More**, set Host, Port, and User, then change Authentication from Password
   to **SSH Key**, tap the key, and tap **Copy Public Key**.

5. On the PC, install that key as a phone-only command:

   ```sh
   bash scripts/iphone-ssh-setup.sh --key 'ssh-ed25519 AAAA... Shortcuts'
   ```

   `--print` shows the fields and the exact forced-command line without
   changing anything. The script is idempotent and refuses a key that is
   already in `authorized_keys` without the restriction. It adds one line:

   ```text
   command="/home/<you>/.local/bin/buffdeck-msg phone",restrict ssh-ed25519 AAAA... Shortcuts # buffdeck-phone
   ```

6. Test on the PC, then from another computer on the same LAN:

   ```sh
   SSH_ORIGINAL_COMMAND=status buffdeck-msg phone     # prints "0 pending"
   ssh -p 22 <user>@<pc-ip> status                    # with the Shortcuts key
   ```

   The e2e `phone` suite checks the setup script (install, idempotency, refused
   malformed key, refused existing unrestricted key, uninstall), runs the
   installed forced-command line against `status` and `handoff`, and checks the
   handoff queue (`send --from`, `list`, `done`, `cancel`, `clear`). A real `sshd` login from an
   iPhone was not run in this environment; if `ssh` prints a permission error,
   check `chmod 700 ~/.ssh` and `chmod 600 ~/.ssh/authorized_keys`, and that
   the forced command path has no spaces and is executable by the SSH user.

## 2. Shortcuts recipes

Set **Script** in the Run script over SSH action to the text below. Do not add
shell quotes or a shell pipeline; the script is the forced-command request.

- **BuffDeck status:** Script = `status`, then **Show Notification** with the
  Script Result.
- **Ask a worker:** add **Ask for Input** (Text), then **Text** with
  `send kilo [Provided Input]`, then Run script over SSH with Script = the
  Text variable, then **Show Result** or **Show Notification**.
- **Ask Freebuff (computer use):** add **Ask for Input** (Text), then **Text**
  with `handoff [Provided Input]`, then Run script over SSH with Script = the
  Text variable, then **Show Notification**. The task then waits in the
  Freebuff center on the PC for **Use in Freebuff**.
- **Cancel a job:** run `status`, pick the `w...` id, then Script = `cancel w...`.

Tap the shortcut from the Home Screen, the Lock Screen, or Siri. The phone can
send a prompt while the screen is locked; BuffDeck delivers it when the PC app
is running.

## 3. Limits and safety

- Shortcuts is a human-started remote control. Do not loop it or drive it from
  another automation; Freebuff terms and the worker queue rules still apply.
- The phone key cannot type into Freebuff tabs. It only queues non-Freebuff
  worker jobs (the same as `buffdeck-msg worker send`) and handoffs (the same
  as `buffdeck-msg handoff send`), which load into the Freebuff chat composer
  only when the PC user presses **Use in Freebuff** and then Enter.
- `status` never returns prompt text, paths, or error details, so lock-screen
  notifications stay safe.
- Jobs and keys are local to this PC. Extra keys can be removed with
  `bash scripts/iphone-ssh-setup.sh --uninstall`.

## 4. Hosted web workbench on iPhone

`hosted/` is a static browser page (Kilo AI Gateway free models and AI Horde)
that works in iPhone Safari. Open it, tap **Share → Add to Home Screen** for a
standalone icon. History stays in the browser. It is a text-only helper with
no access to the PC; use the SSH shortcut above when you want the PC to run a
provider worker.

The web manifest, 180/192/512 icons and safe-area CSS ship in `hosted/`. If
you open the old `gh-pages` URL, iOS uses a page screenshot as the icon until
`hosted/` is published to the `gh-pages` branch again (BuffDeck does not push
without your OK). Opening the page itself works either way.

## 5. Phone page on the PC (LAN web door, TCP 8792)

The running BuffDeck app serves a small phone page on this PC's LAN address,
only (never `0.0.0.0`). The default port is **8792**; `BUFFDECK_PHONE_PORT` or
`phone.env` changes it. `%USERPROFILE%\.config\buffdeck\phone.env` holds the
long token and port, and the app prints the ready link (with token) in its
log and at startup. Routes: `/` (page), `/state`, `/pcs`, `POST /cmd` (one
`buffy ctl` command line).

On the ASUS, Windows Firewall blocks the port until one inbound rule exists
for the exact exe path. Run this once in an **Administrator PowerShell**
(right-click PowerShell, **Run as administrator**):

```powershell
netsh advfirewall firewall add rule name="BuffDeck Phone Web" dir=in action=allow protocol=TCP localport=8792 profile=private remoteip=localsubnet program="C:\Users\B1NDL\OneDrive\Documents\ChatGPT\system\fleet\target\release\buffdeck.exe"
```

Check the rule:

```powershell
netsh advfirewall firewall show rule name="BuffDeck Phone Web"
```

If the exe path changes, delete the old rule and add it for the new path:

```powershell
netsh advfirewall firewall delete rule name="BuffDeck Phone Web"
(Get-Process buffdeck).Path     # copy this into program="..."
```

The rule allows TCP 8792 on **Private** networks from **LocalSubnet** only.
Public and Domain networks stay blocked.

The app also tries to add this rule itself on first start (best effort), but
that works only when BuffDeck runs as an Administrator. Without admin the log
shows `firewall rules for TCP 8792 need admin once ...`.

When the port is blocked, the app logs and prints a clear line:

```text
BuffDeck phone: port 8792 is blocked (no local answer on 10.0.0.184:8792). Allow inbound TCP 8792 on Private for LocalSubnet with this rule in an Administrator PowerShell: netsh advfirewall firewall add rule name="BuffDeck Phone Web" dir=in action=allow protocol=TCP localport=8792 profile=private remoteip=localsubnet program="<exe path>"
```
