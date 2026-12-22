"""Take a consistent SQLite snapshot and exercise authenticated restic restores."""
import argparse
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile
from contextlib import closing


def connect(path):
    return sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True, timeout=10)


def verify(path):
    with closing(connect(path)) as db:
        if db.execute("PRAGMA application_id").fetchone() != (1396920882,):
            raise ValueError("Expected Scrapyard accounts database")
        if db.execute("PRAGMA user_version").fetchone() != (1,):
            raise ValueError("Unknown schema version")
        if db.execute("PRAGMA integrity_check").fetchall() != [("ok",)]:
            raise ValueError("Database integrity failed")
        if db.execute("PRAGMA foreign_key_check").fetchone():
            raise ValueError("Foreign key violation")
        for table in ("users", "builds", "items", "assignments", "acquisitions", "settings"):
            db.execute(f"SELECT 1 FROM {table} LIMIT 1")


def snapshot(source, dest):
    with closing(connect(source)) as db, closing(sqlite3.connect(dest)) as target:
        db.backup(target)
    verify(dest)


def restore(target, revision):
    if target.exists() or target.is_symlink():
        raise FileExistsError("Choose a fresh restore path")
    with tempfile.TemporaryDirectory(dir=target.parent) as work:
        copy = Path(work) / "accounts.sqlite3"
        with copy.open("xb") as output:
            subprocess.run(["restic", "dump", "--tag", "scrapyard", revision,
                            "/accounts.sqlite3"], stdout=output, check=True)
        verify(copy)
        # The restored installation must never accept stale sessions or API credentials.
        with closing(sqlite3.connect(copy)) as db, db:
            for table in ("sessions", "mcp_tokens", "challenges", "invitations"):
                if db.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name=?", (table,)).fetchone():
                    db.execute(f"DELETE FROM {table}")
        verify(copy)
        os.link(copy, target)


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["backup", "restore", "verify"])
    parser.add_argument("database", type=Path)
    parser.add_argument("--snapshot", default="latest")
    args = parser.parse_args()
    if args.action == "verify":
        verify(args.database)
    elif args.action == "restore":
        restore(args.database, args.snapshot)
    else:
        with tempfile.TemporaryDirectory() as work:
            copy = Path(work) / "accounts.sqlite3"
            snapshot(args.database, copy)
            with copy.open("rb") as source:
                subprocess.run(["restic", "backup", "--tag", "scrapyard", "--stdin",
                                "--stdin-filename", "accounts.sqlite3"], stdin=source, check=True)


if __name__ == "__main__":
    main()
