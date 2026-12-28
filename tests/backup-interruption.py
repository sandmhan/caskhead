"""Linux #16 (F16, N07): interrupt a real CLI ZIP write, then recover both generations.

On Ubuntu from the repository root (skip the build for an existing matching CLI):
    cargo build --locked --no-default-features --bin caskhead
    python3 -I -B tests/backup-interruption.py target/debug/caskhead

Requires Python 3.10+, SQLite 3.37+, util-linux prlimit and local scratch space.
The only data are a synthetic purchase and one edit in a private temporary
folder. No server, mounts, root privileges or existing collection. A pass
requires SIGXFSZ during staging, rejection of the incomplete ZIP, and intact
old and retried restores with the source moved aside. This is process death,
not physical power loss, disk exhaustion or cross-platform qualification.
"""

import json
import os
import shutil
import signal
import sqlite3
import subprocess
import sys
from contextlib import closing
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile


DATABASE = "caskhead.sqlite3"
MIGRATIONS = Path(__file__).resolve().parents[1] / "migrations"
ORIGINAL = (1, "sealed", 750)
UPDATED = (2, "opened", 625)


def seed(db):
    db.execute("PRAGMA foreign_keys=ON")
    for script in sorted(MIGRATIONS.glob("*.sql")):
        db.executescript(script.read_text(encoding="utf-8"))
    db.execute("INSERT INTO release(id, name) VALUES (zeroblob(16), 'Synthetic rye')")
    db.execute("""INSERT INTO bottle(id, release_id, capacity_ml, remaining_ml, status)
                  VALUES (?, zeroblob(16), 750, 750, 'sealed')""", (bytes([1]) * 16,))
    db.commit()
    assert db.execute("PRAGMA journal_mode=WAL").fetchone() == ("wal",)
    db.execute("PRAGMA wal_autocheckpoint=0")


def check_rows(db, expected):
    assert db.execute("PRAGMA integrity_check").fetchall() == [("ok",)]
    assert not db.execute("PRAGMA foreign_key_check").fetchall()
    columns = "revision, status, remaining_ml"
    assert db.execute(f"SELECT {columns} FROM bottle").fetchall() == [expected]
    history = db.execute(f"SELECT {columns} FROM bottle_history").fetchall()
    assert history == ([ORIGINAL] if expected == UPDATED else [])


def drill(root, binary):
    live = root / "live"
    live.mkdir()
    database = live / DATABASE
    wal = live / (DATABASE + "-wal")
    old, retry = root / "old.zip", root / "retry.zip"
    interrupted = root / "interrupted"
    interrupted.mkdir()
    target = interrupted / "never-published.zip"

    prlimit = shutil.which("prlimit")
    if not prlimit:
        sys.exit("This drill needs util-linux prlimit")

    def cli(*args, limit=None, status=0):
        command = [binary, *args, "--json"]
        if limit is not None:
            command = [prlimit, "--core=0:0", f"--fsize={limit}:{limit}", "--", *command]
        result = subprocess.run(
            command, cwd=root, timeout=30, capture_output=True, stdin=subprocess.DEVNULL,
            env={"HOME": str(root), "TMPDIR": str(root), "CASKHEAD_DATA_DIR": str(live)},
        )
        assert result.returncode == status, (args[0], result.returncode, status)
        if status:
            assert not result.stdout
        else:
            return json.loads(result.stdout)

    with closing(sqlite3.connect(database)) as db:
        seed(db)
        assert cli("backup", "--output", old) == {"created": True}
        previous = old.read_bytes()
        # Format 1 stores the compact database first. A single revision fits
        # existing pages. Allow the full snapshot but only part of the ZIP.
        with ZipFile(old) as archive:
            limit = archive.getinfo("manifest.json").header_offset + 10
        before = database.read_bytes()
        db.execute("UPDATE bottle SET status='opened', remaining_ml=625, revision=2")
        db.commit()
        committed = wal.read_bytes()
        assert committed and database.read_bytes() == before

        # The kernel stops only this child, without a polling race or a full disk.
        cli("backup", "--output", target, limit=limit, status=-signal.SIGXFSZ)
        assert not os.path.lexists(target)
        for path in interrupted.rglob("*"):
            assert not path.is_symlink() and path.stat().st_mode & 0o077 == 0
        partial, = [path for path in interrupted.iterdir() if path.is_file()]
        assert partial.stat().st_size == limit
        with partial.open("rb") as stream:
            assert stream.read(4) == b"PK\x03\x04"
        assert old.read_bytes() == previous
        assert database.read_bytes() == before and wal.read_bytes() == committed
        check_rows(db, UPDATED)

        rejected = root / "rejected"
        cli("restore", partial, "--to-new", rejected, "--yes", status=2)
        assert not os.path.lexists(rejected)
        assert cli("backup", "--output", retry) == {"created": True}
        assert retry.stat().st_size > limit
        assert database.read_bytes() == before and wal.read_bytes() == committed

    live.rename(root / "source-aside")
    for backup, expected in [(old, ORIGINAL), (retry, UPDATED)]:
        destination = root / backup.stem
        assert cli("restore", backup, "--preview") == {"verified": True}
        assert cli("restore", backup, "--to-new", destination, "--yes") == {"restored": True}
        uri = (destination / DATABASE).as_uri() + "?mode=ro&immutable=1"
        with closing(sqlite3.connect(uri, uri=True)) as copy:
            check_rows(copy, expected)
    assert not live.exists() and old.read_bytes() == previous
    print(f"PASS: SIGXFSZ after {limit} private ZIP bytes; partial rejected; both revisions recovered")


if __name__ == "__main__":
    if sys.platform != "linux" or not __debug__ or len(sys.argv) != 2:
        sys.exit("Use unoptimized Python on Linux: python3 -I -B tests/backup-interruption.py BINARY")
    os.umask(0o077)
    with TemporaryDirectory(prefix="caskhead-interrupt-") as directory:
        drill(Path(directory).resolve(), Path(sys.argv[1]).resolve(strict=True))
