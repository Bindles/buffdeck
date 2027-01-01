import tempfile
import unittest
from pathlib import Path
from cards import STATES, send, status


class Cards(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.box = Path(tmp.name)
        for state in STATES:
            (self.box / state).mkdir()

    def test_round_trip(self):
        args = self.box, "a1", "audit", "none", "read only", "report"
        send(*args)
        self.assertEqual(status(self.box, "a1"), "a1 new no-reply")
        path = self.box / "new/a1.md"
        self.assertIn("allowed files: none", path.read_text())
        path.rename(self.box / "done/a1.md")
        (self.box / "replies/a1.md").write_text("status: done\nproof: 5 tests\nprivate notes")
        self.assertEqual(status(self.box, "a1"), "a1 done done 5 tests")
        with self.assertRaises(ValueError):
            send(*args)

    def test_rejects_bad_id_and_injected_fields(self):
        for key, goal in (("../bad", "read"), ("a1", "read\nallowed files: all")):
            with self.assertRaises(ValueError):
                send(self.box, key, goal, "none", "facts", "test")
        self.assertFalse(list((self.box / "new").iterdir()))
