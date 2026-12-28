#!/usr/bin/env python3
"""Compare an offline registry with a private Caskhead logical JSON export."""

import argparse
from collections import Counter, defaultdict
from datetime import datetime, timezone
import json
import os
import re
import stat
import sys
import unicodedata
from urllib.parse import urlsplit
from uuid import uuid4

TABLES = """barcode bottle bottle_field bottle_history bottle_metadata bottle_tag
collectible_set distillery flight flight_item infinity infinity_entry release slot
 tasting tasting_tag wishlist wishlist_conversion wishlist_link""".split()
REGISTRY_TEXT = "brand kind distillery batch mash_bill cask".split()
REGISTRY_NUMBERS = {"age_years": (0, 255), "abv_bp": (0, 10000),
                    "year": (1000, 9999), "package_ml": (1, 100000)}
WEIGHTS = {"family": 5, "distillery": 4, "brand": 3, "kind": 2, "cask": 2, "mash_bill": 1}
IDENTIFIER = re.compile(r"[A-Za-z0-9._:-]{1,128}")
GTIN = re.compile(r"[0-9]{14}")
UUID = re.compile(r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}")
UTC = re.compile(r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z")


class Invalid(ValueError):
    pass


def require(condition):
    if not condition:
        raise Invalid()


def unique_keys(pairs):
    result = dict(pairs)
    require(len(result) == len(pairs))
    return result


def read_json(path, mib):
    limit = mib * 1024 * 1024
    require(stat.S_ISREG(os.lstat(path).st_mode))
    flags = os.O_RDONLY
    for flag in ("O_NONBLOCK", "O_NOFOLLOW", "O_NOCTTY", "O_BINARY"):
        flags |= getattr(os, flag, 0)
    with os.fdopen(os.open(path, flags), "rb") as stream:
        info = os.fstat(stream.fileno())
        require(stat.S_ISREG(info.st_mode) and info.st_size <= limit)
        data = stream.read(limit + 1)
    require(len(data) <= limit)

    def integer(value):
        require(len(value) <= 20)  # All wire integers fit signed 64-bit storage.
        return int(value)

    return json.loads(data.decode("utf-8"), object_pairs_hook=unique_keys,
                      parse_int=integer, parse_constant=lambda _: require(False))


def member(value, pattern):
    return isinstance(value, str) and pattern.fullmatch(value) is not None


def number(value, low, high):
    return type(value) is int and low <= value <= high


def text(value, limit=512, public=False):
    return (isinstance(value, str) and bool(value.strip()) and "\0" not in value
            and len(value.encode("utf-8")) <= limit
            and (not public or not any(unicodedata.category(c) == "Cc" for c in value)))


def gtin(value):
    return member(value, GTIN) and sum(
        int(digit) * (3 if i % 2 else 1) for i, digit in enumerate(reversed(value))
    ) % 10 == 0


def norm(value):
    return " ".join(unicodedata.normalize("NFC", value or "").casefold().split())


def prefill_name(entry):
    """Mirror the edition label in frontend/owner/catalog.ts (catalogEdition)."""
    name, batch = entry["name"], entry.get("batch")
    if not batch:
        return name
    prefix = "" if re.match(r"^batch\b", batch, re.IGNORECASE | re.ASCII) else "Batch "
    qualified = f"{name} · {prefix}{batch}"
    if len(qualified.encode("utf-8")) > 512:
        return name

    def tokens(value):
        return " ".join("".join(c if unicodedata.category(c)[0] in "LN" else " "
                                for c in value.lower()).split())

    batch_token = tokens(batch).removeprefix("batch ")
    name_tokens = f" {tokens(name)} "
    if ((batch_token and f" batch {batch_token} " in name_tokens)
            or (re.search(r"[0-9]", batch_token) and re.search(r"[^0-9]", batch_token)
                and f" {batch_token} " in name_tokens)):
        return name
    return qualified


def load_catalog(path):
    doc = read_json(path, 32)
    require(isinstance(doc, dict) and doc.keys() == {"format", "version", "sources", "entries"})
    require(doc["format"] == "spirits-registry/v1" and member(doc["version"], IDENTIFIER))
    sources, entries = doc["sources"], doc["entries"]
    require(isinstance(sources, list) and 1 <= len(sources) <= 16)
    require(isinstance(entries, list) and 1 <= len(entries) <= 40000)
    source_ids = set()
    for source in sources:
        require(isinstance(source, dict) and source.keys() == {"id", "title", "url", "license", "changes"})
        key = source["id"]
        require(member(key, IDENTIFIER) and key not in source_ids)
        for field in ("title", "license", "changes", "url"):
            require(text(source[field], 2048 if field in {"changes", "url"} else 512, public=True))
        url = source["url"]
        require("\\" not in url and not any(c.isspace() for c in url))
        parsed = urlsplit(url)
        require(parsed.scheme == "https" and parsed.hostname and parsed.netloc.isascii()
                and "@" not in parsed.netloc and not parsed.netloc.endswith(":")
                and (parsed.port is None or parsed.port >= 0))
        source_ids.add(key)
    ids = set()
    required = {"id", "source", "family", "name"}
    allowed = required | set(REGISTRY_TEXT) | REGISTRY_NUMBERS.keys() | {"gtin14", "template"}
    for entry in entries:
        require(isinstance(entry, dict) and required <= entry.keys() <= allowed)
        source = entry["source"]
        require(member(source, IDENTIFIER) and source in source_ids)
        for key in (entry["id"], entry["family"]):
            require(member(key, IDENTIFIER) and key.startswith(source + ":") and len(key) > len(source) + 1)
        require(entry["id"] not in ids and text(entry["name"], public=True))
        require(type(entry.get("template", False)) is bool)
        require(entry.get("gtin14") is None or gtin(entry["gtin14"]))
        for field in REGISTRY_TEXT:
            require(entry.get(field) is None or text(entry[field], public=True))
        for field, limits in REGISTRY_NUMBERS.items():
            require(entry.get(field) is None or number(entry[field], *limits))
        ids.add(entry["id"])
    return doc


def identity_rows(rows):
    index = {}
    for row in rows:
        key = row["id"]
        require(member(key, UUID) and key not in index)
        index[key] = row
    return index


def load_collection(path):
    doc = read_json(path, 64)
    require(isinstance(doc, dict) and doc.keys() == {"schema_version", "exported_at", "entities"})
    require(number(doc["schema_version"], 1, 1) and member(doc["exported_at"], UTC))
    datetime.strptime(doc["exported_at"], "%Y-%m-%dT%H:%M:%SZ")
    tables = doc["entities"]
    require(isinstance(tables, dict) and tables.keys() == set(TABLES))
    require(all(isinstance(rows, list) for rows in tables.values()))

    for table in ("distillery", "release", "bottle", "barcode", "tasting", "wishlist"):
        require(all(isinstance(row, dict) for row in tables[table]))
    origins = identity_rows(tables["distillery"])
    for row in origins.values():
        require(text(row["name"], 16384))
    releases = identity_rows(tables["release"])
    for row in releases.values():
        origin = row["distillery_id"]
        require(origin is None or (member(origin, UUID) and origin in origins))
        require(text(row["name"], 16384))
        for field in ("brand", "type", "batch", "mash_bill", "cask"):
            require(row[field] is None or text(row[field], 16384))
        for field, low, high in (("release_year", 1, 9999), ("age_years", 0, 65535), ("abv_bp", 0, 10000)):
            require(row[field] is None or number(row[field], low, high))
        row["distillery"] = origins[origin]["name"] if origin is not None else None
        row["kind"] = row["type"]
        row["year"] = row["release_year"]

    bottles = identity_rows(tables["bottle"])
    owned = defaultdict(set)
    for row in bottles.values():
        key, capacity = row["release_id"], row["capacity_ml"]
        require(member(key, UUID) and key in releases and number(capacity, 1, 4294967295))
        owned[key].add(capacity)
    barcodes = defaultdict(set)
    for row in tables["barcode"]:
        key, code, package = row["release_id"], row["gtin14"], row["package_ml"]
        require(member(key, UUID) and key in releases and gtin(code) and code.startswith("0"))
        require(number(package, 1, 4294967295) and (key, package) not in barcodes[code])
        barcodes[code].add((key, package))
    scores = {}
    for row in identity_rows(tables["tasting"]).values():
        key, rating = row["bottle_id"], row["rating"]
        require(member(key, UUID) and key in bottles and (rating is None or number(rating, 0, 100)))
        if rating is not None:
            release = bottles[key]["release_id"]
            scores[release] = max(rating, scores.get(release, 0))
    wished, drafts = set(), set()
    for row in identity_rows(tables["wishlist"]).values():
        key, name = row["release_id"], row["draft_name"]
        if key is None:
            require(text(name, 512))
            drafts.add(norm(name))
        else:
            require(member(key, UUID) and key in releases and name is None)
            wished.add(key)
    return releases, owned, barcodes, scores, wished, drafts


def edition(row):
    return norm(row.get("batch")), row.get("year")


def conflicts(left, right):
    return any(a not in ("", None) and b not in ("", None) and a != b for a, b in zip(left, right))


def backings(entry, labels, releases, names, barcode_links, hits, owned, wished, drafts):
    """Return ownership and wish evidence; never promote name/batch alone."""
    name, prefill = labels
    code = entry.get("gtin14")
    owner, wish = set(), set()
    backed = None
    edition_key = edition(entry)
    for label in {name, prefill}:
        for key in names.get(label, ()):
            local_edition = edition(releases[key])
            if conflicts(edition_key, local_edition):
                continue
            reason = "prefill name" if label != name else (
                "name/batch" if edition_key[0] and edition_key[0] == local_edition[0] else "name")
            if key in owned:
                owner.add(reason)
            if key in wished:
                wish.add(reason)
        if label in drafts:
            wish.add("draft name" if label == name else "prefill draft name")
    links = barcode_links.get(code, ())
    for key, package in links:
        row = releases[key]
        if hits[code] != 1 or len(links) != 1:
            reason = "barcode collision"
        elif (name != norm(row["name"]) or edition_key != edition(row)
              or conflicts((entry.get("age_years"), entry.get("abv_bp"), norm(entry.get("cask"))),
                           (row["age_years"], row["abv_bp"], norm(row["cask"])))):
            reason = "barcode with differing or incomplete edition details"
        elif entry.get("package_ml") not in (None, package):
            reason = "barcode with differing package"
        else:
            reason = "barcode"
        if key in owned:
            if reason == "barcode" and package in owned[key]:
                backed = key
            else:
                owner.add(reason if reason != "barcode" else "barcode package not recorded on a bottle")
        if key in wished:
            wish.add(reason)
    ownership = "barcode_backed" if backed else "possible" if owner else "not_matched"
    wish_state = "barcode_backed" if "barcode" in wish else "possible" if wish else "not_matched"
    return ownership, ["barcode"] if backed else sorted(owner), wish_state, sorted(wish), backed


def discover(catalog, collection, args):
    releases, owned, barcodes, scores, wished, drafts = collection
    names = defaultdict(list)
    seeds = defaultdict(int)
    strengths = {key: 2 if scores.get(key, -1) >= args.min_rating else 1 for key in owned}
    for key in owned.keys() | wished:
        names[norm(releases[key]["name"])].append(key)
    for key, strength in strengths.items():
        for field in WEIGHTS.keys() - {"family"}:
            value = norm(releases[key][field])
            if value:
                seeds[field, value] = max(strength, seeds[field, value])

    hits = Counter(e["gtin14"] for e in catalog["entries"] if e.get("gtin14"))
    anchors = defaultdict(int)
    rows, labels = [], {}
    for entry in catalog["entries"]:
        if entry.get("template"):
            continue
        entry_labels = labels[entry["id"]] = (norm(entry["name"]), norm(prefill_name(entry)))
        ownership, evidence, wish, wish_evidence, backed = backings(
            entry, entry_labels, releases, names, barcodes, hits, owned, wished, drafts
        )
        family = entry["source"], entry["family"]
        if backed:
            anchors[family] = 2
            seeds["family", family] = max(strengths[backed], seeds["family", family])
        elif ownership == "possible":
            anchors[family] = max(1, anchors[family])
        rows.append(dict(entry, ownership=ownership, ownership_evidence=evidence,
                         wish=wish, wish_evidence=wish_evidence))

    visible = [row for row in rows if matches_filters(row, args)]
    families, recommendations, eligible = defaultdict(list), [], {}
    for row in visible:
        family = row["source"], row["family"]
        row["score"], row["reasons"] = 0, {}
        if row["ownership"] == row["wish"] == "not_matched":
            for field, weight in WEIGHTS.items():
                value = family if field == "family" else norm(row.get(field))
                strength = seeds[field, value]
                if strength:
                    row["score"] += weight * strength
                    row["reasons"][field] = "high_rated" if strength == 2 else "owned"
            if row["score"]:
                recommendations.append(row)
            if row["score"] or anchors[family]:
                eligible[row["id"]] = row
        if anchors[family]:
            families[family].append(row)

    if args.wish:
        label_counts = Counter(label for variants in labels.values() for label in set(variants))
        if (len(set(args.wish)) != len(args.wish) or any(key not in eligible for key in args.wish)
                or any(label_counts[label] != 1 or label in names or label in drafts
                       for key in args.wish for label in labels[key])):
            raise Invalid("wish selections must be distinct visible suggestions with unambiguous draft names")
        return wish_document(eligible[key]["name"] for key in args.wish)

    def sort_key(row):
        lead = {"score": (-row["score"],), "year": (-(row.get("year") or 0),), "name": ()}
        return lead[args.sort] + (norm(row["name"]), row["id"])

    return {"catalog_version": catalog["version"], "sources": catalog["sources"],
            "families": [{"source": key[0], "id": key[1],
                          "anchor": "barcode_backed" if anchors[key] == 2 else "possible",
                          "entries": sorted(families[key], key=sort_key)} for key in sorted(families)],
            "recommendations": sorted(recommendations, key=sort_key)}


def matches_filters(row, args):
    for field in ("source", "family", "year", "package_ml"):
        expected = getattr(args, field)
        if expected is not None and row.get(field) != expected:
            return False
    if args.kind is not None and norm(row.get("kind")) != norm(args.kind):
        return False
    searchable = " ".join(norm(row.get(key)) for key in ("name", "brand", "batch", "distillery", "id"))
    return all(word in searchable for word in norm(args.query).split())


def wish_document(names):
    now = datetime.now(timezone.utc).replace(microsecond=0)
    timestamp = now.strftime("%Y-%m-%d %H:%M:%S")
    rows = [dict(id=str(uuid4()), release_id=None, draft_name=name, priority="normal", target_minor=None,
                 currency=None, rarity=None, date=None, notes=None, created_at=timestamp,
                 updated_at=timestamp, revision="1") for name in names]
    entities = {table: [] for table in TABLES}
    entities["wishlist"] = sorted(rows, key=lambda row: row["id"])
    return {"schema_version": 1, "exported_at": now.strftime("%Y-%m-%dT%H:%M:%SZ"), "entities": entities}


def source_id(value):
    if not member(value, IDENTIFIER):
        raise argparse.ArgumentTypeError("expected a registry source ID")
    return value


def numeric_filter(field):
    low, high = REGISTRY_NUMBERS[field]

    def parse(value):
        if not re.fullmatch(r"[1-9][0-9]{0,5}", value) or not low <= int(value) <= high:
            raise argparse.ArgumentTypeError(f"expected a decimal integer from {low} to {high}")
        return int(value)

    return parse


def rating_threshold(value):
    if not re.fullmatch(r"(?:[0-9](?:\.[0-9])?|10(?:\.0)?)", value):
        raise argparse.ArgumentTypeError("expected 0 to 10 with at most one decimal place")
    whole, _, fraction = value.partition(".")
    return int(whole) * 10 + int(fraction or "0")


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--catalog", required=True, metavar="FILE", help="local spirits-registry/v1 snapshot")
    parser.add_argument("--collection", required=True, metavar="FILE", help="private Caskhead JSON v1 export")
    parser.add_argument("--source", type=source_id, metavar="ID", help="exact source ID (case-sensitive)")
    parser.add_argument("--family", help="exact, source-qualified family ID")
    parser.add_argument("--year", type=numeric_filter("year"), help="exact release year (1000–9999)")
    parser.add_argument("--package-ml", type=numeric_filter("package_ml"), metavar="ML",
                        help="exact package volume in mL (1–100000)")
    parser.add_argument("--kind", help="exact spirit type (case-insensitive)")
    parser.add_argument("--query", help="search words in public names, brands, batches, distilleries or IDs")
    parser.add_argument("--sort", choices=("score", "name", "year"), default="score")
    parser.add_argument("--min-rating", type=rating_threshold, default=80, metavar="0–10",
                        help="rating threshold for the recommendation boost (default: 8.0)")
    parser.add_argument("--wish", action="append", metavar="ENTRY_ID",
                        help="emit only these eligible draft wishes in Caskhead JSON v1 (repeatable)")
    args = parser.parse_args()
    label = "catalog"
    try:
        catalog = load_catalog(args.catalog)
        label = "collection"
        collection = load_collection(args.collection)
    except (OSError, ValueError, TypeError, KeyError, RecursionError):
        print(f"catalog_discover: invalid or unreadable {label} JSON", file=sys.stderr)
        return 2
    try:
        report = discover(catalog, collection, args)
    except Invalid as error:
        print(f"catalog_discover: {error}", file=sys.stderr)
        return 2
    try:
        print(json.dumps(report, indent=2), flush=True)
    except OSError:
        print("catalog_discover: could not write complete JSON; discard output", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
