"""Sayvelle single-speaker transport. Standard library, existing Lan Mouse TLS link.
No chat injection, model API, microphone, or automatic speaker fallback.
"""
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import sqlite3
import subprocess
import sys
import threading
import time
import uuid

TOPIC = "sayvelle.v1"
HIDDEN = getattr(subprocess, "CREATE_NO_WINDOW", 0)


def frames(text):
    # Keep UTF-8 and JSON escaping inside Lan Mouse's 4096 byte limit.
    while text:
        n = min(len(text), 900)
        while len(json.dumps(text[:n], ensure_ascii=False).encode()) > 3600:
            n //= 2
        yield text[:n]
        text = text[n:]


class SpeakerQueue:
    def __init__(self, home, local, speaker, members):
        self.home = Path(home)
        self.local = local.lower()
        self.speaker = speaker.lower()
        self.members = {x.lower() for x in members}
        if self.local not in self.members or self.speaker not in self.members:
            raise ValueError("Both PCs must be in the speaker group")
        self.path = self.home / "sayvelle.sqlite3"
        self.lock = self.home / "playback.sqlite3"
        self.home.mkdir(mode=0o700, parents=True, exist_ok=True)
        self.signal = threading.Event()
        self.lm = shutil.which("lan-mouse") or (
            r"C:\Apps\Lan Mouse\lan-mouse.exe" if os.name == "nt"
            else str(Path.home()/".local/bin/lan-mouse"))
        with closing(sqlite3.connect(self.path)) as db:
            db.execute("""CREATE TABLE IF NOT EXISTS lines(
                seq INTEGER PRIMARY KEY, source TEXT, id TEXT, text TEXT,
                finished REAL, UNIQUE(source,id))""")
        if os.name != "nt":
            self.path.chmod(0o600)

    def store(self, source, uid, text):
        if source not in self.members or not uid or len(uid)>128 or not text.strip():
            raise ValueError("Invalid speech item")
        with closing(sqlite3.connect(self.path)) as db, db:
            db.execute("INSERT OR IGNORE INTO lines(source,id,text) VALUES(?,?,?)",
                       (source, uid, text))
        self.signal.set()

    def enqueue(self, text, event=None):
        if not text.strip():
            return
        event = event or uuid.uuid4().hex
        with closing(sqlite3.connect(self.path)) as db, db:
            for i, part in enumerate(frames(text)):
                uid = hashlib.sha256(f"{event}/{i}".encode()).hexdigest()
                db.execute("INSERT OR IGNORE INTO lines(source,id,text) VALUES(?,?,?)",
                           (self.local, uid, part))
        self.signal.set()

    def next_line(self):
        with closing(sqlite3.connect(self.path)) as db:
            return db.execute("SELECT source,id,text FROM lines WHERE finished IS NULL ORDER BY seq LIMIT 1").fetchone()

    def finish(self, source, uid):
        with closing(sqlite3.connect(self.path)) as db, db:
            db.execute("UPDATE lines SET finished=?,text='' WHERE source=? AND id=?",
                       (time.time(),source,uid))
            db.execute("DELETE FROM lines WHERE finished<?",(time.time()-7*86400,))

    def play_next(self, play):
        if self.local != self.speaker:
            return False
        # Hold a separate OS-backed lock for the whole utterance, including
        # synthesis. Writers can still append while a long answer plays.
        with closing(sqlite3.connect(self.lock,timeout=.5)) as lock:
            lock.execute("BEGIN IMMEDIATE")
            row = self.next_line()
            if not row:
                return False
            source, uid, line = row
            play(line)
            self.finish(source, uid)
            return True

    def send(self, target, message):
        data = json.dumps(message, ensure_ascii=False).encode()
        subprocess.run([self.lm,"send","--to",target,"--topic",TOPIC,"-"],
                       input=data, timeout=8, check=True, creationflags=HIDDEN,
                       stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)

    def receive(self, packet):
        if packet.get("type")!="message" or packet.get("topic")!=TOPIC:
            return
        source = packet["from"].lower()
        if source not in self.members or source == self.local:
            return
        data = json.loads(packet["text"])
        if self.local==self.speaker and "line" in data:
            self.store(source,data["id"],data["line"])
            self.send(source,{"ack":data["id"]})
        elif source==self.speaker and "ack" in data:
            self.finish(self.local,data["ack"])
            self.signal.set()

    def listen(self):
        while True:
            try:
                with subprocess.Popen([self.lm,"listen","--json","--topic",TOPIC],
                                      stdin=subprocess.PIPE,stdout=subprocess.PIPE,
                                      stderr=subprocess.DEVNULL,creationflags=HIDDEN) as proc:
                    for raw in proc.stdout:
                        try:
                            self.receive(json.loads(raw))
                        except (OSError,sqlite3.Error,ValueError,KeyError,AttributeError,
                                TypeError,subprocess.SubprocessError):
                            continue
            except OSError:
                pass
            time.sleep(5)

    def worker(self, play, enabled):
        while True:
            self.signal.clear()
            try:
                if enabled():
                    if self.local==self.speaker:
                        if self.play_next(play):
                            continue
                    else:
                        row = self.next_line()
                        if row:
                            source, uid, line = row
                            if source==self.local:
                                self.send(self.speaker,{"id":uid,"line":line})
            except Exception as exc:
                print("Speech queued for retry:",type(exc).__name__,file=sys.stderr,flush=True)
            self.signal.wait(3)

    def start(self, play, enabled):
        threading.Thread(target=self.listen,daemon=True).start()
        threading.Thread(target=self.worker,args=(play,enabled),daemon=True).start()


def configured(base):
    path = Path(base)/"speaker-route.json"
    if not path.exists():
        return None
    config = json.loads(path.read_text(encoding="utf-8-sig"))
    if not config.get("speaker"):
        return None
    return SpeakerQueue(Path.home()/".config"/"buffdeck"/"speech",
                        socket.gethostname(),config["speaker"],config["members"])
