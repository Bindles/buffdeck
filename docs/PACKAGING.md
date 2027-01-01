# Packaging BuffDeck

Status: **2026-12-19**. `scripts/package.sh` builds local release packages.
It never downloads binaries, reads secrets, signs, uploads, or publishes.
Release creation stays a human step.

## Quick start

```sh
cargo build --release
scripts/package.sh --linux-binary target/release/buffdeck --out dist
```

Add `--deb` to build a Debian package too (skipped with a clear note when
`dpkg-deb` is not installed):

```sh
scripts/package.sh --linux-binary target/release/buffdeck --deb --out dist
```

Build the Windows zip on Windows (or on any PC that has a Windows
`buffdeck.exe`):

```sh
bash scripts/package.sh --windows-only --windows-binary target/release/buffdeck.exe --out dist
```

Run `scripts/package.sh --help` for every option.

## Outputs

| Output | Where | Notes |
| --- | --- | --- |
| `buffdeck-<version>-x86_64-linux.tar.gz` (+ `.sha256`) | `--out` (default `dist/`) | Linux bundle: `buffdeck`, the `buffdeck-msg` wrapper, `install.sh`, `buffdeck.desktop`, `buffdeck.svg`, `README.md`, `LICENSE`, `docs/PACKAGING.md` |
| `buffdeck_<version>_amd64.deb` | `--out` | Only with `--deb` and `dpkg-deb`; installs `/usr/bin/buffdeck`, `/usr/bin/buffdeck-msg`, the desktop entry, the icon, and docs |
| `buffdeck-<version>-x86_64-windows.zip` (+ `.sha256`) | `--out` | Only with `--windows-binary` or `--windows-only`: `buffdeck.exe`, `buffdeck-msg.cmd`, `README.md`, `PACKAGING.md`, `install-windows.ps1`, `INSTALL-WINDOWS.txt`, `LICENSE` |

The default version comes from `Cargo.toml`; pass `--version X.Y.Z` to
override it. The Linux binary defaults to `target/release/buffdeck`.

## What each package does

- **Linux archive:** unpack it and run `./install.sh` from the top folder.
  `install.sh` copies the binary, the `buffdeck-msg` wrapper, the desktop
  entry, and the icon into `~/.local` (or `--prefix DIR`) without `sudo`.
- **Debian package:** `sudo dpkg -i buffdeck_<version>_amd64.deb` installs
  the same files system-wide. The package has no maintainer scripts and does
  not start services, change logins, or touch user data.
- **Windows zip:** unpack and run `buffdeck.exe`. `buffdeck-msg.cmd` calls
  `buffdeck.exe msg ...`. For a per-user installation, close the app and
  run `./install-windows.ps1` from the extracted zip in PowerShell. Run it
  again from a newer zip to upgrade or pass `-Uninstall` to remove the app.
  It installs under `%LOCALAPPDATA%/Programs/BuffDeck`. Use the same absolute
  `-Prefix` on each invocation to change the parent directory. No elevation
  or PATH changes. Keep profile data outside the managed folder. The installer
  refuses unexpected files, modified binaries and linked directories.
  If your organization blocks scripts, use portable mode.
- **macOS:** there is no packaged macOS app. Build from source with
  `cargo build --release`; the desktop UI targets Linux and the cross-platform
  pieces (CLI helpers, tests) build where Cargo and the toolkit support them.

## Install notes

The archives carry `install.sh` next to the binary and the desktop files, so
the layout matches what `scripts/install.sh` looks for. The installed
`buffdeck-msg` wrapper finds `buffdeck` through `BUFFDECK_BIN`, then `PATH`,
then next to the wrapper. Packaging scripts never write outside `--out` and a
temporary staging folder, and they never use `sudo`.

## CI checks

`.github/workflows/ci.yml` runs the packaging script without publishing:

- **Linux job:** after `cargo build --release`, runs
  `scripts/package.sh --linux-binary target/release/buffdeck --deb --out dist`
  and uploads the `.tar.gz`, its `.sha256`, and the `.deb` as workflow
  artifacts (kept 14 days).
- **Windows job:** builds a binary, runs
  `bash scripts/package.sh --windows-only --windows-binary target/debug/buffdeck.exe --out dist`
  and uploads the zip artifacts (kept 14 days). This checks the zip contents;
  it does not publish a release.

The release workflow builds locked release binaries for both platforms. It
stages a Windows x64 zip, Linux x64 tarball and Debian amd64 package with
SHA-256 checksums. Manual dispatch only uploads workflow artifacts. A pushed
`v*` tag matching Cargo.toml publishes the verified set with release notes.

## Limits

- No code signing (Linux, Windows, or macOS).
- No AppImage, Flatpak, Snap, MSI, or macOS app bundle.
- No auto-upload or release publishing from `scripts/package.sh`.
- No binary download: build the binaries first, then pass their paths.
- Packages are thin: they ship the binary, wrapper, desktop entry, icon, and
  docs. Settings, chats, and logins stay on each PC.
