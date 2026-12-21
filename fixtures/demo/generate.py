"""Create a synthetic Caskhead Alpha backup with original bottle art."""

import argparse
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import struct
import subprocess
import tempfile
import time
from uuid import UUID


# Source rows are deliberately fictional. Money is in minor units, ABV in
# basis points, ratings in tenths, and volume in whole mL.
RELEASES = (
    ("Starlit Rye", "Foxglint Stillworks", "Rye", 4850, 6),
    ("Signal Fire", "Larkspur Crossing", "Bourbon", 4600, 5),
    ("Lantern Wheat", "Larkspur Crossing", "Wheated Bourbon", 4750, 7),
    ("Orchard Afterglow", "Moonbracken House", "Single Malt", 4600, 12),
    ("Tideglass", "Moonbracken House", "Peated Single Malt", 5050, 10),
    ("Maple Ledger", "Copper Moth Works", "Rye", 4500, 8),
    ("Winter Freight", "Copper Moth Works", "Canadian Blend", 4300, 10),
    ("Paper Crane Reserve", "Snowfinch Atelier", "Single Malt", 4800, 9),
    ("Cloud Fold", "Snowfinch Atelier", "Blended Whisky", 4300, None),
    ("Beacon Mini", "Tallow Reef", "Blended Whisky", 4000, None),
    ("Hearth Current", "Tallow Reef", "Single Malt", 5400, 11),
    ("Dusk Orchard", "Foxglint Stillworks", "Rye", 5100, 4),
    ("Cask No. 27", "Moonbracken House", "Single Malt", 5825, 15),
)

BOTTLES = (
    # Release row, capacity, remaining, cost, currency, location, current tag
    (1, 750, 420, 4850, "USD", "Tasting Shelf", "favorite"),
    (1, 750, 750, 5200, "USD", "Reserve Cabinet", "spare"),
    (2, 750, 515, 3699, "USD", "Tasting Shelf", "weeknight"),
    (3, 1000, 1000, 6495, "USD", "Reserve Cabinet", None),
    (4, 700, 700, 5800, "GBP", "Reserve Cabinet", None),
    (5, 700, 320, 6900, "GBP", "Tasting Shelf", "favorite"),
    (6, 700, 410, 7800, "CAD", "Bar Cart", "weeknight"),
    (7, 750, 750, 9200, "CAD", "Reserve Cabinet", None),
    (8, 500, 260, 6800, "JPY", "Tasting Shelf", None),
    (9, 180, 180, 2400, "JPY", "Sample Drawer", "sample"),
    (10, 50, 50, None, None, "Sample Drawer", "sample"),
    (11, 1000, 600, 0, "USD", "Bar Cart", None),
    (12, 375, 0, 2899, "USD", "Display Shelf", None),
    (13, 200, 200, 2650, "GBP", "Sample Drawer", "sample"),
)

TASTINGS = (
    (1, "2025-03-03", 82, "Orange oil", "Caraway and toast", "Dry oak", "citrus oak spice"),
    (1, "2025-04-18", 86, "Dried cherry", "Rye bread and honey", "Pepper", "fruit spice"),
    (3, "2025-03-10", 78, "Vanilla pod", "Cornbread", "Light caramel", "caramel vanilla"),
    (6, "2025-03-12", 91, "Sea air", "Lemon peel and peat", "Wood smoke", "citrus peat smoke"),
    (7, "2025-03-20", 84, "Maple candy", "Nutmeg", "Toasted oak", "oak spice"),
    (9, "2025-04-03", 88, "Pear skin", "Honey and barley", "Soft floral", "floral fruit"),
    (12, "2025-04-07", None, "Baked apple", "Malt biscuit", "Warm oak", "fruit oak"),
    (13, "2025-04-21", 74, "Stewed plums", "Cocoa and rye", "Dry walnut", "cocoa fruit"),
)

WISHES = (
    (None, "Juniper Clock 14", "high", 11200, "USD", "Small annual batch", "Look for a sample first."),
    (4, None, "normal", 5500, "GBP", None, "Wait for a second bottle at the target price."),
    (None, "Frost Ledger Cask Strength", "low", 11500, "CAD", "Seasonal", "Compare with Winter Freight."),
    (None, "Quiet Meteor 18", "high", None, None, "Limited run", "Save for a winter tasting."),
)


def uid(number):
    return str(UUID(int=number))


def stamp(date):
    return f"{date} 18:00:00"


def first_version(date):
    return dict(created_at=stamp(date), updated_at=stamp(date), revision="1")


def snapshot():
    # Logical JSON v1 (see docs/architecture/DATA_PORTABILITY.md). Keep rows
    # in primary-key order, with stable IDs and no reads from any collection.
    tables = {name: [] for name in (
        "barcode", "bottle", "bottle_field", "bottle_history", "bottle_metadata",
        "bottle_tag", "collectible_set", "distillery", "flight", "flight_item",
        "infinity", "infinity_entry", "release", "slot", "tasting", "tasting_tag",
        "wishlist", "wishlist_conversion", "wishlist_link",
    )}

    for row, (name, brand, kind, abv, age) in enumerate(RELEASES, 1):
        tables["release"].append(dict(
            id=uid(100 + row), name=name, brand=brand, type=kind, abv_bp=abv,
            age_years=age, release_year=2024, distillery_id=None, batch=None,
            mash_bill=None, cask=None, notes=None, archive_at=None, **first_version("2025-01-01"),
        ))

    for row, (release, capacity, remaining, cost, currency, location, tag) in enumerate(BOTTLES, 1):
        date = f"2025-02-{row:02d}"
        bottle = dict(
            id=uid(200 + row), release_id=uid(100 + release), purchase_date=date,
            cost_minor=None if cost is None else str(cost), currency=currency,
            capacity_ml=capacity, remaining_ml=capacity, status="sealed", location=location,
            archive_at=None, **first_version(date),
        )
        if remaining != capacity:
            history = {k: v for k, v in bottle.items() if k not in ("id", "created_at")}
            tables["bottle_history"].append(dict(bottle_id=bottle["id"], **history))
            bottle.update(
                remaining_ml=remaining, status="opened" if remaining else "finished",
                revision="2", updated_at=stamp("2025-03-01"),
            )
        tables["bottle"].append(bottle)
        if tag:
            marker = dict(bottle_id=bottle["id"], revision=bottle["revision"])
            tables["bottle_metadata"].append(marker)
            tables["bottle_tag"].append(dict(tag=tag, **marker))

    for row, (bottle, date, rating, nose, palate, finish, tags) in enumerate(TASTINGS, 1):
        tasting_id = uid(300 + row)
        tables["tasting"].append(dict(
            id=tasting_id, bottle_id=uid(200 + bottle), date=date, rating=rating,
            nose=nose, palate=palate, finish=finish, notes=None, **first_version(date),
        ))
        tables["tasting_tag"].extend(
            dict(tasting_id=tasting_id, tag=tag) for tag in sorted(tags.split())
        )

    for row, (release, name, priority, cost, currency, rarity, notes) in enumerate(WISHES, 1):
        date = f"2025-05-{row:02d}"
        tables["wishlist"].append(dict(
            id=uid(400 + row), release_id=uid(100 + release) if release else None,
            draft_name=name, priority=priority, target_minor=None if cost is None else str(cost),
            currency=currency, rarity=rarity, date=date, notes=notes, **first_version(date),
        ))

    return dict(schema_version=1, exported_at="2025-05-10T18:00:00Z", entities=tables)


def initialize(cli, data, log):
    # Serve is the supported initializer. No owner access or LAN listener.
    with log.open("wb") as stderr, subprocess.Popen(
        [cli, "serve", "--data-dir", data, "--port", "0"],
        stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=stderr,
    ) as server:
        try:
            deadline = time.monotonic() + 10
            while server.poll() is None and time.monotonic() < deadline:
                if "Listening on http://127.0.0.1:" in log.read_text(encoding="utf-8"):
                    break
                time.sleep(0.05)
            else:
                raise RuntimeError("could not initialize scratch collection: " + log.read_text())
        finally:
            if server.poll() is None:
                server.terminate()
                try:
                    server.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    server.kill()
                    server.wait()
        if server.returncode != 0:
            raise RuntimeError("scratch server did not exit cleanly: " + log.read_text())


def attach_demo_art(data):
    # Logical JSON v1 has no photo rows and Alpha has no CLI photo writer.
    # Seed only the generator's stopped, freshly imported scratch collection.
    # Keep schema constraints and the bottle history trigger in effect.
    art = Path(__file__).resolve().with_name("artwork")
    db = (data / "caskhead.sqlite3").as_uri() + "?mode=rw"
    stamp_at = stamp("2025-05-10")
    with closing(sqlite3.connect(db, uri=True)) as conn, conn:
        conn.execute("PRAGMA foreign_keys = ON")
        conn.execute("BEGIN IMMEDIATE")
        actual = {row[0] for row in conn.execute("SELECT id FROM bottle")}
        expected = {UUID(int=200 + row).bytes for row in range(1, len(BOTTLES) + 1)}
        if actual != expected or conn.execute("SELECT 1 FROM photo LIMIT 1").fetchone():
            raise RuntimeError("refusing to seed artwork outside the fresh demo import")
        photos = data / "photos"
        photos.mkdir(mode=0o700, exist_ok=True)
        for row in range(1, len(BOTTLES) + 1):
            bottle = UUID(int=200 + row).bytes
            photo = UUID(int=500 + row)
            image = (art / f"{row:02d}.png").read_bytes()
            if image[:16] != b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR":
                raise RuntimeError(f"invalid demo PNG: {row:02d}")
            width, height = struct.unpack_from(">II", image, 16)
            with (photos / f"{photo.hex}.png").open("xb") as out:
                out.write(image)
            # Photo attachments advance the physical bottle, not the release.
            # The current tag set carries forward without copying its history.
            conn.execute(
                "UPDATE bottle SET revision=revision+1, updated_at=? WHERE id=?",
                (stamp_at, bottle),
            )
            conn.execute("""
                INSERT INTO photo (id, bottle_id, revision, sha256, width, height, created_at)
                SELECT ?, id, revision, ?, ?, ?, ? FROM bottle WHERE id=?
            """, (photo.bytes, hashlib.sha256(image).digest(), width, height, stamp_at, bottle))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path, help="path to the packaged Alpha caskhead executable")
    parser.add_argument("output", type=Path, help="new ZIP filename in a private directory outside the checkout")
    args = parser.parse_args()
    cli = args.cli.resolve(strict=True)
    parent = args.output.parent.resolve(strict=True)
    output = parent / args.output.name
    if Path(__file__).resolve().parents[2] in output.parents:
        parser.error("choose an output outside the checkout")
    if os.path.lexists(output):
        parser.error("output already exists; choose a new filename")

    os.umask(0o077)
    with tempfile.TemporaryDirectory(prefix=".caskhead-demo-", dir=parent) as tmp:
        work = Path(tmp)
        data = work / "collection"
        seed = work / "synthetic.json"
        staged = work / "demo.zip"
        seed.write_text(json.dumps(snapshot()), encoding="utf-8")
        initialize(cli, data, work / "serve.log")
        subprocess.run(
            [cli, "import", seed, "--data-dir", data, "--format", "json", "--yes"],
            check=True, timeout=15,
        )
        attach_demo_art(data)
        scratch_env = dict(os.environ, TMPDIR=str(work))
        subprocess.run(
            [cli, "backup", "--data-dir", data, "--output", staged],
            check=True, timeout=30, env=scratch_env,
        )
        # Restore preview re-decodes every PNG and checks its canonical encoding.
        # Publish only a verified archive, and never replace a racing destination.
        subprocess.run(
            [cli, "restore", staged, "--preview"], check=True, timeout=30, env=scratch_env,
        )
        os.link(staged, output)
    print(f"Synthetic Alpha backup: {output}")


if __name__ == "__main__":
    main()
