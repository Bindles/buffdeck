"""Silent queue tests. Never start a real listener or a speech engine."""
import json
from pathlib import Path
import sqlite3
import tempfile
import threading
import unittest
from sayvelle_queue import SpeakerQueue, TOPIC, frames, configured


class TestQueue(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.a = self.new("a")
        self.b = self.new("b")

    def new(self, name):
        return SpeakerQueue(self.root/name, name, "a", ["a", "b", "c"])

    def test_replay_lost_ack(self):
        self.b.enqueue("hello", "job")
        self.assertFalse(self.b.play_next(self.fail))
        _, uid, line = self.new("b").next_line()
        ack = []
        self.a.send = lambda dest, data: ack.append(data)
        item = dict(type="message", topic=TOPIC, text=json.dumps(dict(id=uid, line=line)))
        self.a.receive({**item, "from": "unknown"})
        self.assertFalse(ack)
        out = []
        for _ in range(2):
            self.a.receive({**item, "from": "b"})
            self.a.play_next(out.append)
        self.assertEqual(out, ["hello"])
        self.assertEqual(len(ack), 2)
        packet = dict(type="message", topic=TOPIC, text=json.dumps(ack[-1]))
        self.b.receive({**packet, "from": "c"})
        self.assertTrue(self.b.next_line())
        self.b.receive({**packet, "from": "a"})
        self.assertIsNone(self.new("b").next_line())

    def test_fifo_and_busy_player(self):
        self.a.enqueue("one")
        other = self.new("a")
        started, release = threading.Event(), threading.Event()
        out = []
        def hold(text):
            out.append(text)
            started.set()
            release.wait(5)
        worker = threading.Thread(target=self.a.play_next, args=(hold,))
        worker.start()
        try:
            self.assertTrue(started.wait(2))
            other.store("c", "2", "two")
            with self.assertRaises(sqlite3.OperationalError):
                other.play_next(out.append)
        finally:
            release.set()
            worker.join()
        other.play_next(out.append)
        self.assertEqual(out, ["one", "two"])

    def test_failed_play_retained(self):
        self.a.enqueue("retry")
        with self.assertRaises(RuntimeError):
            self.a.play_next(lambda _: (_ for _ in ()).throw(RuntimeError()))
        self.assertEqual(self.new("a").next_line()[2], "retry")

    def test_size(self):
        text = ("\U0001f680" + "\x01" + '"') * 2000
        parts = list(frames(text))
        self.assertEqual("".join(parts), text)
        for part in parts:
            self.assertLessEqual(len(json.dumps(dict(id="x"*64, line=part),
                                                ensure_ascii=False).encode()), 4096)

    def test_disabled(self):
        self.assertIsNone(configured(self.root))
        with self.assertRaises(ValueError):
            self.new("other")


if __name__ == "__main__":
    unittest.main()
