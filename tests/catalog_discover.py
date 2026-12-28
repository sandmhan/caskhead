"""Synthetic CLI tests for the optional offline catalog discovery utility."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
TOOL = ROOT / "tools/catalog_discover.py"
TABLES = """barcode bottle bottle_field bottle_history bottle_metadata bottle_tag
collectible_set distillery flight flight_item infinity infinity_entry release slot
 tasting tasting_tag wishlist wishlist_conversion wishlist_link""".split()


def uid(n):
    return f"00000000-0000-4000-8000-{n:012d}"


def gtin(n):
    stem = f"{n:013d}"
    check = -sum(int(c) * (3 if i % 2 == 0 else 1) for i, c in enumerate(stem[::-1])) % 10
    return stem + str(check)


def entry(key, name, **fields):
    return dict(id=f"example:{key}", source="example", family="example:amber",
                name=name, brand="Example", kind="Bourbon", **fields)


def fixture():
    catalog = json.loads((ROOT / "tests/owner/synthetic-catalog.json").read_text(encoding="utf-8"))
    catalog["entries"] += [
        entry("amber-8", "Example Amber Batch 8", batch="8", year=2025),
        entry("amber-9", "Example Amber Batch 9", batch="9", year=2026),
        entry("amber-10", "Example Amber Batch 10", batch="10"),
        entry("amber-template", "Example Amber", template=True),
        dict(entry("other", "Other Bourbon"), family="example:other", brand="Other"),
    ]
    entities = {name: [] for name in TABLES}
    stamp = dict(created_at="2026-01-01 12:00:00", updated_at="2026-01-01 12:00:00", revision="1")
    entities["distillery"] = [dict(id=uid(1), name="Sample House", country=None, region=None, **stamp)]
    entities["release"] = [dict(id=uid(2), distillery_id=uid(1), name="Example Amber Batch 7",
                                brand="Example", type="Bourbon", age_years=8, abv_bp=4500,
                                batch="7", release_year=2024, mash_bill=None, cask=None,
                                notes="PRIVATE_RELEASE_NOTE", archive_at=None, **stamp),
                           dict(id=uid(6), distillery_id=None, name="Example Amber Batch 10",
                                brand="Example", type="Bourbon", age_years=None, abv_bp=None,
                                batch="10", release_year=None, mash_bill=None, cask=None,
                                notes=None, archive_at=None, **stamp)]
    entities["bottle"] = [dict(id=uid(3), release_id=uid(2), status="finished", capacity_ml=750,
                               remaining_ml=0, archive_at="2026-02-01 12:00:00", purchase_date=None,
                               cost_minor="12345", currency="USD", location="PRIVATE_LOCATION", **stamp)]
    entities["barcode"] = [dict(gtin14=gtin(11), package_ml=750, release_id=uid(2))]
    entities["tasting"] = [dict(id=uid(4), bottle_id=uid(3), date="2026-01-01", rating=95,
                                notes="PRIVATE_TASTING_NOTE", nose=None, palate=None, finish=None, **stamp)]
    entities["wishlist"] = [dict(id=uid(5), release_id=None, draft_name=" Example  AMBER batch 9 ",
                                 priority="high", target_minor="9999", currency="USD", rarity=None,
                                 date=None, notes="PRIVATE_WISH_NOTE", **stamp),
                            dict(id=uid(7), release_id=uid(6), draft_name=None,
                                 priority="normal", target_minor=None, currency=None, rarity=None,
                                 date=None, notes=None, **stamp)]
    return catalog, dict(schema_version=1, exported_at="2026-02-01T12:00:00Z", entities=entities)


class Discovery(unittest.TestCase):
    def setUp(self):
        self.catalog, self.collection = fixture()
        self.entities = self.collection["entities"]
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        self.catalog_path, self.collection_path = root / "catalog.json", root / "collection.json"

    def invoke(self, *args):
        command = [sys.executable, str(TOOL), "--catalog", str(self.catalog_path),
                   "--collection", str(self.collection_path), *args]
        return subprocess.run(command, capture_output=True, text=True, check=False, timeout=10)

    def run_tool(self, *args, invalid=False):
        inputs = [json.dumps(obj).encode() for obj in (self.catalog, self.collection)]
        paths = (self.catalog_path, self.collection_path)
        for path, data in zip(paths, inputs):
            path.write_bytes(data)
        result = self.invoke(*args)
        self.assertEqual([path.read_bytes() for path in paths], inputs)
        return self.check_result(result, invalid)

    def check_result(self, result, invalid=False):
        self.assertNotIn("PRIVATE_", result.stdout + result.stderr)
        self.assertNotIn(str(self.collection_path), result.stderr)
        self.assertNotIn("Traceback", result.stderr)
        if invalid:
            self.assertEqual(result.returncode, 2, result.stderr)
            self.assertFalse(result.stdout)
            self.assertTrue(result.stderr)
            return result.stderr
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(result.stderr)
        return json.loads(result.stdout)

    def test_rejects_unsafe_source_authorities_without_output(self):
        for host in ('user@example.org', 'example.org:', 'éxample.org', 'example.org:99999'):
            with self.subTest(host=host):
                self.catalog['sources'][0]['url'] = f'https://{host}/catalog'
                self.run_tool(invalid=True)

    def test_gaps_recommendations_and_filters_use_real_export_fields(self):
        report = self.run_tool()
        self.assertEqual(report["catalog_version"], self.catalog["version"])
        family, = report["families"]
        self.assertEqual(family["id"], "example:amber")
        self.assertEqual(family["anchor"], "barcode_backed")
        rows = {row["id"]: row for row in family["entries"]}
        self.assertEqual(rows["example:amber-7"]["ownership"], "barcode_backed")
        self.assertEqual(rows["example:amber-8"]["ownership"], "not_matched")
        self.assertEqual(rows["example:amber-9"]["wish"], "possible")
        self.assertEqual(rows["example:amber-10"]["wish"], "possible")
        self.assertNotIn("example:amber-template", rows)
        top, other = report["recommendations"]
        self.assertEqual([top["id"], other["id"]], ["example:amber-8", "example:other"])
        self.assertEqual(top["reasons"]["family"], "high_rated")
        self.assertGreater(top["score"], other["score"])
        self.assertNotIn(uid(2), json.dumps(report))
        filtered = self.run_tool("--family", "example:amber", "--kind", "bourbon", "--query", "amber",
                                 "--sort", "year", "--min-rating", "9.6")
        self.assertEqual([row["id"] for row in filtered["families"][0]["entries"]],
                         ["example:amber-9", "example:amber-8", "example:amber-7", "example:amber-10"])
        self.assertEqual(filtered["recommendations"][0]["reasons"]["family"], "owned")

    def test_name_and_batch_only_can_anchor_family_but_not_coverage(self):
        self.entities["barcode"] = []
        self.catalog["entries"].append(entry("another-batch", "Example Amber Batch 7", batch="17"))
        report = self.run_tool()
        family, = report["families"]
        self.assertEqual(family["anchor"], "possible")
        rows = {row["id"]: row for row in family["entries"]}
        self.assertEqual(rows["example:amber-7"]["ownership"], "possible")
        self.assertIn("name/batch", rows["example:amber-7"]["ownership_evidence"])
        self.assertEqual(rows["example:another-batch"]["ownership"], "not_matched")
        self.assertNotIn("family", report["recommendations"][0]["reasons"])

    def test_owner_prefill_names_match_purchase_linked_wish_and_draft(self):
        # The owner UI copies the qualified name for both purposes but not the batch
        # or year into the release. Use both forms of the UI's batch suffix here.
        self.catalog["entries"] += [
            entry("prefill-owned", "Sample Amber", batch="007", year=2024),
            entry("prefill-linked", "Sample Amber", batch="Batch 008"),
            entry("prefill-draft", "Sample Amber", batch="009"),
        ]
        owned, linked = self.entities["release"]
        owned.update(name="Sample Amber · Batch 007", batch=None, release_year=None)
        linked.update(name="sample amber  ·  batch 008", batch=None)
        self.entities["wishlist"][0]["draft_name"] = " Sample Amber · Batch 009 "
        report = self.run_tool()
        rows = {row["id"]: row for row in report["families"][0]["entries"]}
        purchase = rows["example:prefill-owned"]
        self.assertEqual(purchase["ownership"], "possible")
        self.assertEqual(purchase["ownership_evidence"], ["prefill name"])
        for key, evidence in (("prefill-linked", "prefill name"), ("prefill-draft", "prefill draft name")):
            self.assertEqual(rows[f"example:{key}"]["wish"], "possible")
            self.assertEqual(rows[f"example:{key}"]["wish_evidence"], [evidence])
        for key in ("prefill-owned", "prefill-linked", "prefill-draft"):
            with self.subTest(key=key):
                self.assertNotIn(f"example:{key}", {row["id"] for row in report["recommendations"]})
                self.run_tool("--wish", f"example:{key}", invalid=True)

    def test_punctuated_batch_prefill_excludes_owned_and_wished_but_keeps_leading_zeros(self):
        self.catalog["entries"] += [
            entry("punct-owned", "Sample Amber", batch="Batch-7"),
            entry("punct-wished", "Sample Amber", batch="Batch#008"),
            entry("punct-other", "Sample Amber", batch="Batch-007"),
        ]
        self.entities["release"][0].update(name="Sample Amber · Batch-7", batch=None)
        self.entities["wishlist"][0]["draft_name"] = "Sample Amber · Batch#008"
        report = self.run_tool("--query", "punct")
        rows = {row["id"]: row for row in report["families"][0]["entries"]}
        self.assertEqual(rows["example:punct-owned"]["ownership"], "possible")
        self.assertEqual(rows["example:punct-wished"]["wish"], "possible")
        self.assertEqual([row["id"] for row in report["recommendations"]], ["example:punct-other"])

    def test_qualified_match_requires_the_ui_label_and_no_known_edition_conflict(self):
        self.catalog["entries"].append(entry("candidate", "Sample Amber", batch="007", year=2024))
        owned = self.entities["release"][0]
        for name, batch, year in [
            ("Sample Amber · Batch 007", "7", 2024),
            ("Sample Amber · Batch 007", "007", 2025),
            ("Sample Amber - Batch 007", None, None),
            ("Sample Amber · Batch 7", None, None),
        ]:
            with self.subTest(name=name, batch=batch, year=year):
                owned.update(name=name, batch=batch, release_year=year)
                candidate, = self.run_tool("--query", "candidate")["recommendations"]
                self.assertEqual(candidate["ownership"], "not_matched")
        candidate = self.catalog["entries"][-1]
        candidate.update(name="Sample Amber Batch 007")
        owned.update(name="Sample Amber Batch 007 · Batch 007", batch=None, release_year=None)
        self.assertTrue(self.run_tool("--query", "candidate")["recommendations"])

        candidate.update(name="Sample Amber", gtin14=gtin(12))
        self.entities["barcode"][0]["gtin14"] = gtin(12)
        owned.update(name="Sample Amber · Batch 007", batch="007", release_year=2024)
        family, = self.run_tool("--query", "candidate")["families"]
        row, = family["entries"]
        self.assertEqual(row["ownership"], "possible")
        self.assertIn("prefill name", row["ownership_evidence"])

    def test_family_anchors_grouping_and_scores_do_not_cross_source_boundaries(self):
        family_id = "example:two:amber"
        self.catalog["entries"][0]["family"] = family_id
        self.catalog["sources"].append(dict(self.catalog["sources"][0], id="example:two"))
        self.catalog["entries"].append(dict(id="example:two:unrelated", source="example:two",
                                            family=family_id, name="Unrelated"))
        report = self.run_tool("--family", family_id)
        family, = report["families"]
        self.assertEqual(family["id"], family_id)
        self.assertEqual([row["id"] for row in family["entries"]], ["example:amber-7"])
        self.assertEqual(report["recommendations"], [])
        self.run_tool("--wish", "example:two:unrelated", invalid=True)

        # A separate possible anchor may expose that source's gap, but must not
        # inherit the first source's stronger anchor or recommendation points.
        self.catalog["entries"].append(dict(id="example:two:possible", source="example:two",
                                            family=family_id, name="Example Amber Batch 7", batch="7"))
        report = self.run_tool("--family", family_id)
        self.assertEqual([(f["source"], f["id"], f["anchor"]) for f in report["families"]],
                         [("example", family_id, "barcode_backed"), ("example:two", family_id, "possible")])
        self.assertEqual(report["recommendations"], [])
        self.run_tool("--wish", "example:two:unrelated")

        for group in report["families"]:
            selected = self.run_tool("--source", group["source"], "--family", family_id)
            self.assertEqual(selected["families"], [group])
        self.assertEqual(self.run_tool("--source", "EXAMPLE")["families"], [])
        self.run_tool("--source", "example", "--wish", "example:two:unrelated", invalid=True)

    def test_edition_filters_keep_global_evidence_and_exclude_only_requested_unknowns(self):
        self.catalog["entries"] += [
            entry("target", "Amber Special", year=2025, package_ml=375),
            entry("small", "Amber Small", year=None, package_ml=375),
            entry("large", "Amber Large", year=2025, package_ml=750),
        ]
        all_rows = self.run_tool()["recommendations"]
        for args, keys in [(("--year", "2025"), {"target", "large", "amber-8"}),
                           (("--package-ml", "375"), {"target", "small"})]:
            rows = self.run_tool(*args)["recommendations"]
            self.assertEqual({r["id"] for r in rows}, {f"example:{key}" for key in keys})
        args = ("--source", "example", "--family", "example:amber", "--year", "2025",
                "--package-ml", "375", "--kind", "bourbon", "--query", "amber")
        report = self.run_tool(*args)
        target = next(row for row in all_rows if row["id"] == "example:target")
        self.assertEqual(report["recommendations"], [target])
        family, = report["families"]
        self.assertEqual(family["entries"], [target])
        self.assertEqual(family["anchor"], "barcode_backed")
        self.assertEqual(target["reasons"]["family"], "high_rated")
        self.run_tool(*args, "--wish", "example:target")
        for hidden in ("example:small", "example:large"):
            self.run_tool(*args, "--wish", "example:target", "--wish", hidden, invalid=True)
        self.catalog["entries"].append(entry("hidden", "Amber Special", year=2024, package_ml=750))
        self.run_tool(*args, "--wish", "example:target", invalid=True)

    def test_exact_filter_bounds_and_malformed_values(self):
        for year, package in [(1000, 1), (9999, 100000)]:
            self.catalog["entries"][1].update(year=year, package_ml=package)
            row, = self.run_tool("--year", str(year), "--package-ml", str(package))["recommendations"]
            self.assertEqual(row["id"], "example:amber-8")
        for flag, values in [("--source", ["", "a/b", "a" * 129]),
                             ("--year", ["999", "10000", "02024", "2024.0", "2_024"]),
                             ("--package-ml", ["0", "-1", "0750", "100001", "750ml", "1e3"])]:
            for value in values:
                with self.subTest(flag=flag, value=value):
                    self.run_tool(flag, value, invalid=True)

    def test_barcode_collision_missing_batch_or_different_package_is_uncertain(self):
        for case in ("cross-source collision", "local collision", "missing batch", "package mismatch"):
            with self.subTest(case=case):
                self.catalog, self.collection = fixture()
                entities = self.collection["entities"]
                if case == "cross-source collision":
                    self.catalog["sources"].append(dict(self.catalog["sources"][0], id="alternate"))
                    self.catalog["entries"].append(dict(self.catalog["entries"][0], source="alternate",
                                                        id="alternate:amber-7", family="alternate:amber"))
                if case == "local collision":
                    entities["barcode"].append(dict(entities["barcode"][0], release_id=uid(6)))
                if case == "missing batch":
                    entities["release"][0]["batch"] = None
                if case == "package mismatch":
                    entities["bottle"][0]["capacity_ml"] = 375
                report = self.run_tool()
                if case == "cross-source collision":
                    self.assertEqual(self.run_tool("--source", "example")["families"],
                                     [f for f in report["families"] if f["source"] == "example"])
                self.assertTrue(all(family["anchor"] == "possible" for family in report["families"]))
                self.assertNotIn("example:amber-7", {r["id"] for r in report["recommendations"]})

    def test_empty_and_unrelated_collections_do_not_imply_coverage_or_preference(self):
        self.collection["entities"] = {name: [] for name in TABLES}
        report = self.run_tool()
        self.assertEqual(report["families"], [])
        self.assertEqual(report["recommendations"], [])
        self.collection["entities"]["release"] = fixture()[1]["entities"]["release"][1:]
        report = self.run_tool()
        self.assertEqual(report["families"], [])
        self.assertEqual(report["recommendations"], [])

    def test_explicit_wishes_only_in_native_logical_v1_envelope(self):
        document = self.run_tool("--wish", "example:amber-8", "--wish", "example:other")
        self.assertEqual(set(document), {"schema_version", "exported_at", "entities"})
        self.assertEqual(document["schema_version"], 1)
        self.assertRegex(document["exported_at"], r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$")
        tables = document["entities"]
        self.assertEqual(set(tables), set(TABLES))
        self.assertTrue(all(not tables[key] for key in tables if key != "wishlist"))
        wishes = tables["wishlist"]
        self.assertEqual({row["draft_name"] for row in wishes}, {"Example Amber Batch 8", "Other Bourbon"})
        self.assertEqual([row["id"] for row in wishes], sorted({row["id"] for row in wishes}))
        for row in wishes:
            self.assertNotIn(row["id"], json.dumps(self.collection))
            self.assertEqual(set(row), set(self.entities["wishlist"][0]))
            self.assertEqual(row["priority"], "normal")
            self.assertEqual(row["revision"], "1")
            self.assertEqual(row["created_at"], document["exported_at"][:-1].replace("T", " "))
            self.assertEqual(row["created_at"], row["updated_at"])
            self.assertTrue(all(row[key] is None for key in
                                ("release_id", "target_minor", "currency", "rarity", "date", "notes")))

    def test_refuses_oversize_files_and_final_symlinks(self):
        self.run_tool()
        with self.catalog_path.open("wb") as stream:
            stream.truncate(32 * 1024 * 1024 + 1)
        self.check_result(self.invoke(), invalid=True)
        self.run_tool()
        with self.collection_path.open("wb") as stream:
            stream.truncate(64 * 1024 * 1024 + 1)
        self.check_result(self.invoke(), invalid=True)
        self.run_tool()
        target = self.collection_path.with_name("owner.json")
        self.collection_path.rename(target)
        try:
            self.collection_path.symlink_to(target)
        except (OSError, NotImplementedError):
            return  # Some Windows installations do not permit creating symlinks.
        self.check_result(self.invoke(), invalid=True)

    def test_invalid_wish_selection_is_all_or_nothing(self):
        for key in ("unknown", "amber-7", "amber-9", "amber-10", "amber-template", "amber-8"):
            with self.subTest(key=key):
                self.run_tool("--wish", "example:amber-8", "--wish", f"example:{key}", invalid=True)
        self.run_tool("--family", "example:other", "--wish", "example:amber-8", invalid=True)
        self.catalog["entries"].append(entry("duplicate-label", "example amber batch 8"))
        self.run_tool("--wish", "example:amber-8", invalid=True)

    def test_wish_rejects_ambiguous_raw_and_prefill_labels_even_outside_filters(self):
        candidate = entry("candidate", "Sample Amber", batch="007")
        self.catalog["entries"].append(candidate)
        selected = ("--query", "candidate", "--wish", "example:candidate")
        wish, = self.run_tool(*selected)["entities"]["wishlist"]
        self.assertEqual(wish["draft_name"], "Sample Amber")
        for batch, other in [
            ("007", entry("other-raw", " sample amber ·  batch 007 ")),
            ("007 · Batch 008", entry("other-prefill", "Sample Amber · Batch 007", batch="008")),
        ]:
            with self.subTest(entry=other["id"]):
                candidate["batch"] = batch
                self.catalog["entries"].append(other)
                self.run_tool(*selected, invalid=True)
                self.catalog["entries"].pop()
        self.run_tool("--wish", "example:candidate", "--wish", "example:candidate", invalid=True)

    def test_rejects_malformed_files_and_bad_relationships_without_echoing_values(self):
        for obj, key, value in [
            (self.catalog, "format", "other"), (self.collection, "schema_version", True),
            (self.catalog["entries"][0], "gtin14", "00000000000117"),
            (self.catalog["entries"][0], "family", "other:amber"),
            (self.catalog["entries"][0], "extra", "PRIVATE_BAD_FIELD"),
            (self.entities, "barcode", None), (self.entities["tasting"][0], "rating", True),
            (self.entities["bottle"][0], "release_id", uid(99)),
            (self.entities["wishlist"][0], "release_id", uid(2)),
        ]:
            with self.subTest(key=key):
                previous = obj.copy()
                try:
                    obj[key] = value
                    self.run_tool(invalid=True)
                finally:
                    obj.clear()
                    obj.update(previous)
        for raw in (b"{", b'\xff', b'{"version":1,"version":2}', b'{"rating":NaN}'):
            with self.subTest(raw=raw):
                self.collection_path.write_bytes(raw)
                self.check_result(self.invoke(), invalid=True)
        self.catalog_path.unlink()
        self.check_result(self.invoke(), invalid=True)


if __name__ == "__main__":
    unittest.main()
