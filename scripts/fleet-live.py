"""Two real BuffDeck test processes. Only loopback ports, linked by one SSH session.
Build cargo test --bin buffdeck --no-run on both PCs. Supply test executable
paths, a known SSH destination and the identity already configured for it.
"""
import argparse
import json
import os
from pathlib import Path
import queue
import secrets
import shlex
import subprocess
import tempfile
import threading
import time

TEST = ["--exact", "fleet_core::live_test::node", "--ignored", "--nocapture"]
REMOTE = """
import os,sys,tempfile,pathlib,subprocess
with tempfile.TemporaryDirectory(prefix='bd-peer-') as base:
    root=pathlib.Path(base)/'isolated-fleet-probe'
    root.mkdir()
    (root/'probe-marker').touch()
    os.environ.update(HOME=base,BUFFDECK_HOME=str(root),BUFFDECK_LOOP_DIR=base+'/loop')
    sys.exit(subprocess.call(sys.argv[1:],cwd=base))
"""


class Node:
    def __init__(self, command, env, base, setup):
        self.p = subprocess.Popen(command, cwd=base, env=env, stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, text=True, encoding="utf-8")
        self.events = queue.Queue()
        threading.Thread(target=self.collect, daemon=True).start()
        self.send(setup)

    def collect(self):
        for line in self.p.stdout:
            if "PROBE " in line:
                self.events.put(json.loads(line.split("PROBE ", 1)[1]))
        self.events.put(None)

    def send(self, data):
        self.p.stdin.write(json.dumps(data) + "\n")
        self.p.stdin.flush()

    def get(self):
        value = self.events.get(timeout=20)
        if value is None:
            raise RuntimeError("Probe exited before replying")
        return value

    def call(self, *args):
        self.send(args)
        return self.get()

    def stop(self):
        if self.p.poll() is None:
            try:
                self.send(["exit"])
                self.p.wait(timeout=6)
            except (OSError, subprocess.TimeoutExpired):
                self.p.kill()
                self.p.wait()


def wait(fn, seconds=25):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        value = fn()
        if value:
            return value
        time.sleep(.25)
    raise TimeoutError("No matching event within the deadline")


def run(opts, base):
    root = Path(base) / "isolated-fleet-probe"
    root.mkdir()
    (root / "probe-marker").touch()
    env = dict(os.environ, HOME=base, USERPROFILE=base, BUFFDECK_HOME=str(root),
               BUFFDECK_LOOP_DIR=str(root / "loop"), APPDATA=base, LOCALAPPDATA=base)
    key = secrets.token_hex(32)
    port = 30000 + secrets.randbelow(12000)
    other = port + 1
    tunnel = ["ssh", "-T", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes",
              "-o", "ConnectTimeout=10", "-o", "ExitOnForwardFailure=yes",
              "-i", str(opts.identity.resolve()),
              "-L", f"127.0.0.1:{other}:127.0.0.1:{other}",
              "-R", f"127.0.0.1:{port}:127.0.0.1:{port}", opts.destination,
              shlex.join(["python3", "-c", REMOTE, opts.remote, *TEST])]
    start = time.monotonic()

    def show(event, value):
        print(round(time.monotonic()-start, 3), event, value, flush=True)

    def local():
        return Node([str(opts.local.resolve()), *TEST], env, base,
                    ["asus", "aw", port, other, key])

    a = local()
    b = None
    try:
        show("local", a.get())
        b = Node(tunnel, os.environ.copy(), base, ["aw", "asus", other, port, key])
        show("remote", b.get())
        wait(lambda: a.call("state")["alive"] and b.call("state")["alive"])
        first = [a.call("state"), b.call("state")]
        show("joined", first)
        assert all(n["leader"] == "asus" for n in first)
        job = a.call("ask", "blue", "red@aw", "#probe", "Which PC received this?")
        show("asked", job)
        msg = wait(lambda: b.call("inbox", "red"))
        assert msg[0]["id"] == job["id"]
        b.call("reply", "red", job["id"], "AW received it")
        wait(lambda: a.call("inbox", "blue"))
        result = a.call("read", "blue", job["id"])
        assert result["answer"] == "AW received it"
        show("matched reply", result)
        second = [a.call("state"), b.call("state")]
        assert all(x["seen"] < y["seen"] for x, y in zip(first, second))
        show("moving heartbeats", second)
        a.p.kill()
        a.p.wait()
        show("ASUS test process stopped abruptly", None)
        wait(lambda: b.call("state")["leader"] == "aw")
        show("new lead", b.call("state"))
        queued = b.call("ask", "red", "blue@asus", "#probe", "Did the queued request survive?")
        show("queued while ASUS offline", queued)
        a = local()
        show("restarted", a.get())
        msg = wait(lambda: a.call("inbox", "blue"))
        assert len(msg) == 1 and msg[0]["id"] == queued["id"]
        a.call("reply", "blue", queued["id"], "Recovered once")
        wait(lambda: b.call("inbox", "red"))
        assert b.call("read", "red", queued["id"])["answer"] == "Recovered once"
        wait(lambda: all(n.call("state")["jobs"] == 2 for n in (a, b)))
        final = [a.call("state"), b.call("state")]
        assert all(n["leader"] == "asus" and n["alive"] for n in final)
        assert not a.call("inbox", "blue") and not b.call("inbox", "red")
        show("recovered both directions", final)
        for sender, target, name in [(a,b,"aw"), (b,a,"asus")]:
            pause = sender.call("pc",name,"pause")["id"]
            task = sender.call("pc",name,"job","Confirm delivery")["id"]
            wait(lambda:sender.call("result",pause)["answer"]=="Queue paused")
            assert not target.call("pending")
            show("paused with work waiting",name)
            resume = sender.call("pc",name,"resume")["id"]
            wait(lambda:sender.call("result",resume)["answer"]=="Queue resumed")
            assert wait(lambda:target.call("pending"))==["fleet-"+task]
            assert target.call("finish",task)["ok"]
            wait(lambda:sender.call("result",task)["answer"]=="Confirmed")
            show("resumed and answered",name)
    finally:
        a.stop()
        if b:
            b.stop()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("local", type=Path)
    parser.add_argument("destination")
    parser.add_argument("remote")
    parser.add_argument("identity", type=Path)
    with tempfile.TemporaryDirectory(prefix="bd-probe-") as directory:
        run(parser.parse_args(), directory)
