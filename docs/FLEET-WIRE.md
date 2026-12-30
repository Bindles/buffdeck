# Fleet panel wire source

The FLOCK SYSTEM panel in BuffDeck is read-only. It reads the flock wire from:

- `FLOCK_ROOT` / `BUFFDECK_FLOCK_DIR`, defaulting to `<home>/flock`.
- `home/etc/flock.conf` (falling back to `etc/flock.conf`) for path overrides.
- `home/status/<pc>.txt` file modification times for heartbeat age.
- `home/accounts.json` `inboxes` map for the seat list: one row per seat, grouped under its PC (the PC's own seat when the file has no entry).
- `inbox/<seat>/new/*.md` for unread note counts. `~syncthing~*.tmp` files in `new/` are not notes: they never count as unread and show as `syncing` only when a real note sits beside them.
- `inbox/<seat>/done/*.md` for the age of the last answer (`last answer Nm`), shown apart from the PC heartbeat age.
- `inbox/<seat>/failed/*.md` for failed note counts.
- `worker/<pc>/inbox-worker/outbox/<note>.answer.md` for the first line of the auto-failure answer (`FAILED: ...`). A member with notes in `failed/` shows a red `FAILED` mark, the count, and the first line of the error of the newest failed note instead of a plain answer.

It does not write to the flock folder.
