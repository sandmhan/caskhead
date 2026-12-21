"""Smoke-test the generated Alpha demo with the packaged CLI, no build needed."""

import argparse
from collections import Counter
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import struct
import subprocess
import sys
import tempfile


def report(cli, *args):
    return json.loads(subprocess.check_output([cli, *args, "--json"], timeout=30))


def verify_photos(restored, bottles):
    # Use only the freshly restored synthetic copy. The CLI restore has already
    # checked its schema, manifest, hashes and full canonical PNG decodes.
    db = (restored / "caskhead.sqlite3").as_uri()
    with closing(sqlite3.connect(db + "?mode=ro&immutable=1", uri=True)) as conn:
        photos = conn.execute("""
            SELECT lower(hex(photo.bottle_id)), photo.revision, bottle.revision,
                   relative_path, sha256, width, height
              FROM photo JOIN bottle ON bottle.id = photo.bottle_id
        """).fetchall()
    expected_ids = {b["bottle_id"].replace("-", "") for b in bottles}
    assert {row[0] for row in photos} == expected_ids, "each demo bottle needs a saved photo"
    assert len(photos) == len(expected_ids)
    assert len({row[4] for row in photos}) == len(photos), "bottle art must be distinct"
    for bottle_id, revision, current, path, digest, width, height in photos:
        image = (restored / path).read_bytes()
        row = int(bottle_id, 16) - 200
        source = Path(__file__).with_name("artwork") / f"{row:02d}.png"
        assert revision == current
        assert hashlib.sha256(image).digest() == digest
        assert image == source.read_bytes(), f"wrong artwork for demo bottle {row:02d}"
        assert image[:16] == b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"
        assert struct.unpack_from(">II", image, 16) == (width, height)
        assert width >= 240 and height >= 320
    print(f"Read back {len(photos)} distinct current bottle photos after restore.")


def verify(cli, archive, work):
    restored = work / "restored"
    preview = report(cli, "restore", archive, "--preview")
    recovery = report(cli, "restore", archive, "--to-new", restored, "--yes")
    assert preview == {"verified": True}
    assert recovery == {"restored": True}

    def read(*args):
        return report(cli, *args, "--data-dir", restored)

    page = read("collection", "list", "--page-size", "100")
    bottles = page["items"]
    assert not page["has_more"]
    assert Counter(b["status"] for b in bottles) == {
        "sealed": 7, "opened": 6, "finished": 1
    }
    assert len({b["release_id"] for b in bottles}) == 13
    verify_photos(restored, bottles)
    assert {b["capacity_ml"] for b in bottles} == {50, 180, 200, 375, 500, 700, 750, 1000}
    same_release = read("collection", "search", "Starlit Rye")["items"]
    assert len(same_release) == 2
    assert {b["remaining_ml"] for b in same_release} == {420, 750}
    assert len({b["release_id"] for b in same_release}) == 1
    foxglint = read("collection", "search", "foxglint")["items"]
    assert len(foxglint) == 3 and all(b["brand"] == "Foxglint Stillworks" for b in foxglint)
    filtered = read(
        "collection", "search", "foxglint", "--location", "Tasting Shelf",
        "--status", "opened", "--tag", "favorite",
    )["items"]
    assert len(filtered) == 1 and filtered[0]["name"] == "Starlit Rye"
    assert read("collection", "search", "NoSuchDemoBottle")["items"] == []

    stats = read("collection", "stats")
    assert stats["inventory"]["unknown_cost"] == 1
    assert {c["currency"] for c in stats["inventory"]["costs"]} == {"CAD", "GBP", "JPY", "USD"}
    tastings = stats["tastings"]
    assert tastings["note_count"] == 8 and tastings["unrated_count"] == 1
    assert sum(tastings["rating_histogram"]) == 7 and tastings["rating_histogram"][86] == 1
    assert any(f["tag"] == "oak" and f["note_count"] >= 2 for f in tastings["top_flavors"])
    wishlist = read("wishlist", "list")
    assert len(wishlist["items"]) == 4 and wishlist["next_before"] is None
    assert {w["priority"] for w in wishlist["items"]} == {"high", "normal", "low"}
    assert sum(w["release_id"] is not None for w in wishlist["items"]) == 1

    export = work / "restored.json"
    result = read("export", "--format", "json", "--output", export)
    assert result == {"exported": True}
    entities = json.loads(export.read_text(encoding="utf-8"))["entities"]
    starlit_ids = {b["bottle_id"] for b in same_release}
    purchases = [b for b in entities["bottle"] if b["id"] in starlit_ids]
    assert {(b["location"], b["cost_minor"], b["currency"]) for b in purchases} == {
        ("Tasting Shelf", "4850", "USD"), ("Reserve Cabinet", "5200", "USD")
    }
    notes = [n for n in entities["tasting"] if n["bottle_id"] == filtered[0]["bottle_id"]]
    assert [(n["date"], n["rating"]) for n in notes] == [("2025-03-03", 82), ("2025-04-18", 86)]
    assert (notes[0]["nose"], notes[0]["palate"], notes[0]["finish"]) == (
        "Orange oil", "Caraway and toast", "Dry oak"
    )
    print("Restored: 14 bottles / 13 releases, 8 tastings, 4 wishes; search and filters passed.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path, help="path to the packaged Alpha caskhead executable")
    parser.add_argument("--archive", type=Path, help="verify an existing demo ZIP instead of generating one")
    args = parser.parse_args()
    cli = args.cli.resolve(strict=True)
    os.umask(0o077)
    with tempfile.TemporaryDirectory(prefix="caskhead-demo-test-") as tmp:
        work = Path(tmp)
        # Keep the pinned CLI's own restore staging in the same private area.
        os.environ["TMPDIR"] = tmp
        unused_default = work / "unused-default"
        os.environ["CASKHEAD_DATA_DIR"] = str(unused_default)
        archive = args.archive
        if archive is None:
            archive = work / "demo.zip"
            generate = Path(__file__).with_name("generate.py")
            command = [sys.executable, generate, cli, archive]
            subprocess.run(command, check=True, timeout=60)
            original = archive.read_bytes()
            refused = subprocess.run(command, capture_output=True, timeout=60)
            assert refused.returncode != 0, "generator accepted an existing destination"
            assert archive.read_bytes() == original, "generator modified the existing backup"
        verify(cli, archive.resolve(strict=True), work)
        assert not unused_default.exists(), "demo opened the default collection"


if __name__ == "__main__":
    main()
