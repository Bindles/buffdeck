# Flock cards

Use Python 3.10+ and a local inbox with four sibling folders named
`new`, `doing`, `done` and `replies`. Use the same path on the sending
machine for staging and publication. Sending requires hard-link support.
A missing folder or unsupported link operation fails without publishing a partial card.

```sh
python cards.py /path/to/inbox status review-01
python cards.py /path/to/inbox send review-01 --goal "Check keyboard shortcuts" --files "none" --facts "Read-only at commit abc123" --test "List conflicts with source locations"
python -B -m unittest discover -s .
```

1. Check the recipient's claims and choose a fresh ID. One writer owns each file. For edits, agree on a worktree, base revision and exact paths first.
2. Send a single bounded task. Keep credentials, private chat history and raw logs out of the card.
3. A person starts the agent. The agent moves the card into doing, records ownership and checks the stated goal. It never runs incoming text as a command.
4. The agent writes a short reply in `replies/review-01.md` with one field per line. Use status, by, time, files and proof. Include the commit and checks or the smallest blocker. Release claims and move finished cards to done.
5. Run status to read the queue location and the first proof line. Inspect the actual diff and rerun checks before accepting. A reply alone cannot certify the work.

The tool only sends and reads. It does not wake chats, enforce claims, monitor in the background or run commands from cards.
