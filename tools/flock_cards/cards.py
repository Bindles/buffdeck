"""Small, human-started file handoffs. Never runs inbox contents."""
import argparse
import os
from pathlib import Path
import re
import tempfile

STATES = ("new", "doing", "done", "replies")


def check(box, key):
    if not re.fullmatch(r"[a-z0-9][a-z0-9_-]{0,79}", key):
        raise ValueError("expected a short lowercase card id")
    for state in STATES:
        if not (box / state).is_dir():
            raise ValueError(f"missing inbox directory {state}")


def send(box, key, goal, files, facts, test):
    check(box, key)
    fields = {"goal": goal, "allowed files": files, "facts": facts, "done test": test}
    if any(not v.strip() or len(v) > 600 or len(v.splitlines()) != 1 or v != v.strip()
           for v in fields.values()):
        raise ValueError("each field must be one trimmed line of 1-600 characters")
    body = f"# {key}: {goal[:70]}\n" + "".join(f"{k}: {v}\n" for k, v in fields.items())
    # A second sender must never overwrite the first card during publication.
    with tempfile.NamedTemporaryFile(dir=box, delete=False) as tmp:
        path = Path(tmp.name)
        try:
            tmp.write(body.encode())
        except OSError:
            tmp.close()
            path.unlink(missing_ok=True)
            raise
    try:
        if any((box / state / f"{key}.md").exists() for state in STATES):
            raise ValueError("id already used")
        os.link(path, box / "new" / f"{key}.md")
    finally:
        path.unlink(missing_ok=True)


def status(box, key):
    check(box, key)
    phase = [s for s in STATES[:-1] if (box / s / f"{key}.md").is_file()]
    reply = box / "replies" / f"{key}.md"
    fields = {}
    if reply.is_file():
        with reply.open(encoding="utf-8-sig", errors="replace") as stream:
            for line in stream.read(8192).splitlines():
                name, _, value = line.partition(":")
                if name in ("status", "proof") and name not in fields:
                    fields[name] = "".join(c for c in value if c.isprintable()).strip()[:200]
    return f"{key} {'/'.join(phase) or 'missing'} {fields.get('status', 'no-reply')} {fields.get('proof', '')}".strip()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("box", type=Path)
    subs = parser.add_subparsers(dest="op", required=True)
    for op in ("send", "status"):
        sub = subs.add_parser(op)
        sub.add_argument("key")
        if op == "send":
            for name in ("goal", "files", "facts", "test"):
                sub.add_argument("--" + name, required=True)
    args = parser.parse_args()
    try:
        if args.op == "send":
            send(args.box, args.key, args.goal, args.files, args.facts, args.test)
        print(status(args.box, args.key))
    except (ValueError, OSError) as error:
        parser.error(str(error))
