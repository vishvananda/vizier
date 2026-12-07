#!/usr/bin/env python3
"""Capture or replay a supplemental MTGJSON comparison, never compiler input.

Capture checks upstream checksums and writes an assessment. Verify uses only
local, pinned files and requires the same assessment. Neither updates Scryfall.
"""

import argparse
from collections import Counter
from datetime import datetime, timezone
import gzip
import hashlib
import json
from pathlib import Path
import urllib.request


ROOT = Path(__file__).resolve().parents[1]
BASE = "https://mtgjson.com/api/v5/"
NAMES = ("AtomicCards", "ARN", "ATQ", "LEG", "DRK", "FEM", "ICE", "EMN", "ELD", "ZNR")
FIELDS = {
    "text": "oracle_text", "manaCost": "mana_cost", "type": "type_line",
    "power": "power", "toughness": "toughness", "loyalty": "loyalty",
    "defense": "defense", "colors": "colors", "colorIndicator": "color_indicator",
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def fetch(url):
    request = urllib.request.Request(url, headers={
        "User-Agent": "Vizier-MTGJSON-research/1.0", "Accept": "*/*",
    })
    with urllib.request.urlopen(request, timeout=120) as response:
        return response.read()


def capture(name, directory):
    filename = name + ".json.gz"
    url = BASE + filename
    expected = fetch(url + ".sha256").decode().strip()
    raw = fetch(url)
    if digest(raw) != expected:
        raise ValueError(f"upstream checksum mismatch: {name}; retry the capture")
    document = json.loads(gzip.decompress(raw))
    destination = directory / filename
    if destination.exists() and destination.read_bytes() != raw:
        raise ValueError(f"refusing to overwrite different snapshot: {destination}")
    destination.write_bytes(raw)
    return {
        "name": name, "path": str(destination.relative_to(ROOT)),
        "url": url, "checksum_url": url + ".sha256", "sha256": expected,
        "size_bytes": len(raw), "meta": document["meta"],
    }


def load_pin(pin):
    raw = (ROOT / pin["path"]).read_bytes()
    if len(raw) != pin["size_bytes"] or digest(raw) != pin["sha256"]:
        raise ValueError(f"local snapshot mismatch: {pin['path']}")
    document = json.loads(gzip.decompress(raw))
    if document["meta"] != pin["meta"]:
        raise ValueError("metadata mismatch")
    return document["data"]


def source_face(card, row):
    faces = card.get("card_faces")
    if not faces:
        return card
    # Names only select a face after the stable Oracle-ID join succeeded.
    face_name = row.get("faceName", row["name"])
    matches = [face for face in faces if face["name"] == face_name]
    return matches[0] if len(matches) == 1 else None


def compare(rows, oracle):
    counts = Counter()
    fields = Counter()
    layouts = Counter()
    examples = []
    identities = set()
    printing_ids = Counter()
    for row in rows:
        counts["rows"] += 1
        layouts[row["layout"]] += 1
        ids = row.get("identifiers", {})
        oid = ids.get("scryfallOracleId")
        if ids.get("scryfallId"):
            printing_ids[ids["scryfallId"]] += 1
        if not oid:
            counts["missing_oracle_id"] += 1
            continue
        identities.add(oid)
        if oid not in oracle:
            counts["oracle_id_not_in_pinned_scryfall"] += 1
            continue
        counts["joined_rows"] += 1
        face = source_face(oracle[oid], row)
        if face is None:
            counts["unmatched_face"] += 1
            continue
        changed = []
        for mtg_field, scry_field in FIELDS.items():
            left, right = row.get(mtg_field), face.get(scry_field)
            if isinstance(left, list) and isinstance(right, list):
                left, right = sorted(left), sorted(right)
            if left != right:
                fields[mtg_field] += 1
                changed.append(mtg_field)
        if changed:
            counts["rows_with_field_differences"] += 1
            if len(examples) < 12:
                examples.append({"oracle_id": oid, "name": row["name"],
                                 "side": row.get("side"), "fields": changed})
        else:
            counts["field_identical_rows"] += 1
    return {
        "counts": dict(sorted(counts.items())), "unique_oracle_ids": len(identities),
        "unique_scryfall_printing_ids": len(printing_ids),
        "repeated_scryfall_printing_ids": sum(n > 1 for n in printing_ids.values()),
        "layouts": dict(sorted(layouts.items())),
        "different_fields": dict(sorted(fields.items())), "difference_examples": examples,
    }


def assess(pins, oracle_path):
    with gzip.open(oracle_path, "rt") as stream:
        oracle_rows = [json.loads(line) for line in stream]
    oracle = {row["oracle_id"]: row for row in oracle_rows}
    if len(oracle) != len(oracle_rows):
        raise ValueError("duplicate Scryfall Oracle IDs")
    result = {}
    for pin in pins:
        data = load_pin(pin)
        if pin["name"] == "AtomicCards":
            rows = [row for group in data.values() for row in group]
        else:
            rows = data["cards"]
        entry = compare(rows, oracle)
        if pin["name"] == "AtomicCards":
            ids = {row.get("identifiers", {}).get("scryfallOracleId") for row in rows}
            entry["name_groups"] = len(data)
            entry["pinned_scryfall_ids_absent_from_atomic"] = len(oracle.keys() - ids)
        else:
            entry["booster_configurations"] = sorted(data.get("booster", {}))
            entry["sealed_products"] = len(data.get("sealedProduct", []))
            entry["token_rows"] = len(data.get("tokens", []))
            entry["rows_with_other_face_ids"] = sum(bool(r.get("otherFaceIds")) for r in rows)
        result[pin["name"]] = entry
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("capture", "verify"))
    parser.add_argument("--oracle", type=Path, required=True)
    parser.add_argument("--report", type=Path, default=ROOT / "research/mtgjson-assessment.json")
    args = parser.parse_args()
    raw_hash = digest(args.oracle.read_bytes())
    if args.mode == "capture":
        if args.report.exists():
            parser.error("report already exists; choose a new report for a new capture")
        timestamp = datetime.now(timezone.utc).isoformat()
        directory = ROOT / "research/snapshots" / ("mtgjson-" + timestamp[:10])
        directory.mkdir(parents=True, exist_ok=True)
        pins = []
        for name in NAMES:
            print(f"capturing {name}", flush=True)
            pins.append(capture(name, directory))
        if len({json.dumps(pin["meta"], sort_keys=True) for pin in pins}) != 1:
            raise ValueError("mixed MTGJSON builds; retain the files but do not publish a report")
        report = {
            "schema_version": 1, "retrieved_at": timestamp,
            "purpose": "Supplemental research only; not a source migration or admission proof",
            "oracle_sha256": raw_hash, "compared_fields": FIELDS,
            "snapshots": pins, "assessment": assess(pins, args.oracle),
        }
        args.report.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")
    else:
        report = json.loads(args.report.read_text())
        if report["schema_version"] != 1:
            raise ValueError("unsupported report version")
        if report["oracle_sha256"] != raw_hash or report["compared_fields"] != FIELDS:
            raise ValueError("comparison input changed")
        if assess(report["snapshots"], args.oracle) != report["assessment"]:
            raise ValueError("assessment changed")
        print("Pinned MTGJSON comparison verified offline")


if __name__ == "__main__":
    main()
