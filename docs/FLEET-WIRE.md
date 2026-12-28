# Fleet panel wire source

The FLOCK SYSTEM panel in BuffDeck is read-only. It reads the flock wire from:

- `FLOCK_ROOT` / `BUFFDECK_FLOCK_DIR`, defaulting to `<home>/flock`.
- `home/etc/flock.conf` (falling back to `etc/flock.conf`) for path overrides.
- `home/status/<pc>.txt` file modification times for heartbeat age.
- `inbox/<seat>/new/*.md` for unread note counts.

It does not write to the flock folder.
