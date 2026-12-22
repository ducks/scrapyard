import os
from pathlib import Path
import secrets
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from scripts.backup import verify, snapshot


class Backup(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.source = self.root / "source.sqlite3"
        self.dest = self.root / "restored.sqlite3"
        self.db = sqlite3.connect(self.source)
        self.addCleanup(self.db.close)
        self.db.execute("PRAGMA journal_mode=WAL")
        for path in sorted(Path("migrations").glob("*.sql")):
            self.db.executescript(path.read_text())
        with self.db:
            self.db.executescript("""
              INSERT INTO settings VALUES('USD');
              INSERT INTO users VALUES(1,'fixture','fake');
              INSERT INTO sessions VALUES(x'0123',1,'unused',9999999999);
              INSERT INTO mcp_tokens(owner,digest) VALUES(1,x'1234');
              INSERT INTO builds VALUES(1,'one','Example','Planning','',NULL);
              INSERT INTO items VALUES(1,'part','Board','Motherboard',NULL,'',NULL);
              INSERT INTO assignments VALUES(1,'part','one');
            """)

    def test_live_snapshot(self):
        self.db.execute("UPDATE items SET model='Uncommitted'")
        snapshot(self.source, self.dest)
        verify(self.dest)
        with sqlite3.connect(self.dest) as restored:
            self.assertEqual(restored.execute("SELECT model FROM items").fetchone(), ("Board",))
        restored.close()
        with self.assertRaises(sqlite3.Error):
            verify(self.root / "missing")

    @unittest.skipUnless(shutil.which("restic"), "run in the Nix development shell for restic")
    def test_encrypted_roundtrip(self):
        env = {k: v for k, v in os.environ.items() if not k.startswith("RESTIC_")}
        env.update(RESTIC_REPOSITORY=str(self.root / "repo"), RESTIC_PASSWORD=secrets.token_hex(32),
                   RESTIC_CACHE_DIR=str(self.root / "cache"))
        def run(*args, success=True):
            res = subprocess.run(args, env=env, capture_output=True)
            self.assertEqual(res.returncode == 0, success, res.stderr.decode())
        run("restic", "init")
        run(sys.executable, "scripts/backup.py", "backup", self.source)
        run("restic", "check", "--read-data")
        run(sys.executable, "scripts/backup.py", "restore", self.dest)
        run(sys.executable, "scripts/backup.py", "restore", self.dest, success=False)
        with sqlite3.connect(self.dest) as restored:
            self.assertEqual(restored.execute("SELECT * FROM assignments").fetchall(), [(1,"part","one")])
            for table in ("sessions","mcp_tokens"):
                self.assertFalse(restored.execute(f"SELECT * FROM {table}").fetchall())
        restored.close()
        env["RESTIC_PASSWORD"] = "wrong"
        run("restic", "snapshots", success=False)
