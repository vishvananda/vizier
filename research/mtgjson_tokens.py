#!/usr/bin/env python3
"""Offline token-link audit of the pinned MTGJSON set samples, not an art selector."""

import argparse
from collections import Counter
import gzip
import json
from pathlib import Path
import uuid

from mtgjson_probe import ROOT, digest, load_pin


def audit_set(data, tokens, printings):
    counts = Counter()
    examples = []
    for card in data["cards"]:
        links = (card.get("relatedCards") or {}).get("tokens", [])
        if links:
            counts["maker_face_rows_with_links"] += 1
        maker_id = card.get("identifiers", {}).get("scryfallId")
        maker = printings.get(maker_id)
        scryfall_links = {part["id"] for part in (maker or {}).get("all_parts", [])
                         if part.get("component") == "token"}
        for link in links:
            counts["links"] += 1
            try:
                uuid.UUID(link)
                counts["uuid_shaped_links"] += 1
            except ValueError:
                counts["non_uuid_links"] += 1
            token = tokens.get(link)
            if token is None:
                counts["outside_captured_token_index"] += 1
                continue
            counts["resolved_links"] += 1
            token_id = token.get("identifiers", {}).get("scryfallId")
            token_printing = printings.get(token_id)
            if not token_id:
                counts["missing_token_printing_id"] += 1
            elif token_printing is None:
                counts["token_printing_absent_from_pinned_scryfall"] += 1
            else:
                counts["token_printing_joined"] += 1
            if maker is None:
                counts["maker_printing_absent_from_pinned_scryfall"] += 1
            elif token_id in scryfall_links:
                counts["same_printing_in_scryfall_all_parts"] += 1
            else:
                counts["not_in_scryfall_all_parts"] += 1
            if len(examples) < 3:
                examples.append({
                    "maker": card["name"], "maker_printing_id": maker_id,
                    "mtgjson_token_uuid": link, "token": token["name"],
                    "token_printing_id": token_id,
                    "same_printing_in_scryfall_all_parts": token_id in scryfall_links,
                    "token_layout": token.get("layout"),
                })
    return {"counts": dict(sorted(counts.items())), "examples": examples}


def build_report(manifest_path, printing_path):
    manifest_bytes = manifest_path.read_bytes()
    manifest = json.loads(manifest_bytes)
    samples = {pin["name"]: load_pin(pin) for pin in manifest["snapshots"]
               if pin["name"] != "AtomicCards"}
    tokens = {}
    wanted = set()
    for data in samples.values():
        for token in data.get("tokens", []):
            key = token["uuid"]
            if key in tokens and tokens[key] != token:
                raise ValueError(f"conflicting token UUID: {key}")
            tokens[key] = token
        for row in data["cards"] + data.get("tokens", []):
            wanted.add(row.get("identifiers", {}).get("scryfallId"))
    printings = {}
    with gzip.open(printing_path, "rt") as stream:
        for line in stream:
            row = json.loads(line)
            if row["id"] in wanted:
                if row["id"] in printings:
                    raise ValueError("duplicate printing ID")
                printings[row["id"]] = row
    return {
        "schema_version": 1,
        "mtgjson_assessment_sha256": digest(manifest_bytes),
        "scryfall_default_cards_sha256": digest(printing_path.read_bytes()),
        "captured_token_records": len(tokens),
        "scope": "Set card rows only; unresolved links may reference uncaptured sets",
        "sets": {code: audit_set(data, tokens, printings)
                 for code, data in sorted(samples.items())},
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("report", "verify"))
    parser.add_argument("--printings", type=Path, required=True)
    parser.add_argument("--manifest", type=Path, default=ROOT / "research/mtgjson-assessment.json")
    parser.add_argument("--report", type=Path, default=ROOT / "research/mtgjson-token-assessment.json")
    args = parser.parse_args()
    report = build_report(args.manifest, args.printings)
    if args.mode == "report":
        if args.report.exists():
            parser.error("report already exists; use an unused path for a new assessment")
        args.report.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")
    elif report != json.loads(args.report.read_text()):
        raise ValueError("token-link assessment changed")
    else:
        print("Pinned token-link comparison verified offline")


if __name__ == "__main__":
    main()
