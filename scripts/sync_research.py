#!/usr/bin/env python3
"""Fetch, summarize, and verify Vizier's external MTG research corpus.

Uses only the Python standard library. Large upstream files live in the ignored
research/snapshots directory; small provenance and coverage outputs are tracked.
"""

from __future__ import annotations

import argparse
import datetime as dt
import gzip
import hashlib
import json
import os
import pathlib
import re
import sys
import tempfile
import urllib.request
from collections import Counter
from typing import Any, BinaryIO, Iterable


ROOT = pathlib.Path(__file__).resolve().parents[1]
RESEARCH = ROOT / "research"
SNAPSHOTS = RESEARCH / "snapshots"
MANIFEST = RESEARCH / "snapshot-manifest.json"
SUMMARY = RESEARCH / "catalog-summary.json"
HARD_CARD_EVIDENCE = RESEARCH / "hard-card-evidence.json"

USER_AGENT = "vizier-research/0.1 (local CCG engine research)"
SCRYFALL_BULK_URL = "https://api.scryfall.com/bulk-data"
HTTP_TIMEOUT_SECONDS = 60

# These exact releases were current when the repository was bootstrapped. The
# source registry in research/sources.md explains how to update them when the
# Wizards landing pages publish a newer release.
STATIC_SOURCES = (
    {
        "key": "comprehensive_rules",
        "filename": "magic-comprehensive-rules-2026-08-07.txt",
        "url": "https://media.wizards.com/2026/downloads/MagicCompRules%2020260819.txt",
        "effective_date": "2026-08-07",
        "publisher": "Wizards of the Coast",
    },
    {
        "key": "tournament_rules",
        "filename": "magic-tournament-rules-2026-02-27.pdf",
        "url": "https://media.wizards.com/ContentResources/WPN/MTG_MTR_2026_Feb27_EN.pdf",
        "effective_date": "2026-02-27",
        "publisher": "Wizards of the Coast",
    },
)

BULK_TYPES = {
    "default_cards": "default-cards.jsonl.gz",
    "oracle_cards": "oracle-cards.jsonl.gz",
    "rulings": "rulings.jsonl.gz",
}
ORACLE_GRAMMAR_INPUTS = ("oracle_grammar_faces", "oracle_grammar_source")
# The cards that the compiler reads; the summary and the evidence describe them.
CATALOG_SOURCE = SNAPSHOTS / "oracle-grammar-source.jsonl.gz"

CURATED_CARD_NAMES = {
    "Abyssal Persecutor",
    "Animate Dead",
    "Blightsteel Colossus",
    "Blood Moon",
    "Chains of Mephistopheles",
    "Clone",
    "Cryptic Command",
    "Dark Depths",
    "Demonic Consultation",
    "Doubling Season",
    "Dress Down",
    "Dryad Arbor",
    "Endurance",
    "Gather Specimens",
    "Helm of Obedience",
    "Humility",
    "Karn Liberated",
    "Knowledge Pool",
    "Leyline of the Void",
    "Living Death",
    "Mindslaver",
    "Nine Lives",
    "Omniscience",
    "Opalescence",
    "Panglacial Wurm",
    "Platinum Angel",
    "Rest in Peace",
    "Selvala, Explorer Returned",
    "Shahrazad",
    "Skullbriar, the Walking Grave",
    "Solemnity",
    "Tarmogoyf",
    "Teferi, Time Raveler",
    "Teferi's Protection",
    "Thassa's Oracle",
    "Time Stop",
    "Trinisphere",
    "Urborg, Tomb of Yawgmoth",
    "Wheel of Sun and Moon",
    "Worldgorger Dragon",
    "Yixlid Jailer",
}


def utc_now() -> str:
    return dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds")


def request(url: str, accept: str) -> urllib.request.Request:
    return urllib.request.Request(
        url,
        headers={"User-Agent": USER_AGENT, "Accept": accept},
    )


def fetch_json(url: str) -> dict[str, Any]:
    with urllib.request.urlopen(
        request(url, "application/json;q=0.9,*/*;q=0.8"),
        timeout=HTTP_TIMEOUT_SECONDS,
    ) as response:
        return json.load(response)


def sha256_stream(stream: BinaryIO) -> tuple[str, int]:
    digest = hashlib.sha256()
    size = 0
    for block in iter(lambda: stream.read(1024 * 1024), b""):
        digest.update(block)
        size += len(block)
    return digest.hexdigest(), size


def file_fingerprint(path: pathlib.Path) -> tuple[str, int]:
    with path.open("rb") as stream:
        return sha256_stream(stream)


def download(url: str, destination: pathlib.Path, accept: str,
             expected: tuple[str, int] | None = None) -> tuple[str, int]:
    destination.parent.mkdir(parents=True, exist_ok=True)
    fd, temporary_name = tempfile.mkstemp(prefix=destination.name + ".", dir=destination.parent)
    os.close(fd)
    temporary = pathlib.Path(temporary_name)
    try:
        digest = hashlib.sha256()
        size = 0
        with urllib.request.urlopen(
            request(url, accept), timeout=HTTP_TIMEOUT_SECONDS
        ) as response, temporary.open("wb") as output:
            while block := response.read(1024 * 1024):
                output.write(block)
                digest.update(block)
                size += len(block)
        fingerprint = (digest.hexdigest(), size)
        if expected is not None and fingerprint != expected:
            raise ValueError(f"{url} did not match the pinned SHA-256 and size")
        temporary.replace(destination)
        os.chmod(destination, 0o644)
        return fingerprint
    finally:
        temporary.unlink(missing_ok=True)


def iter_jsonl_gzip(path: pathlib.Path) -> Iterable[tuple[int, dict[str, Any]]]:
    with gzip.open(path, "rt", encoding="utf-8") as stream:
        for line_number, line in enumerate(stream, 1):
            if not line.strip():
                continue
            value = json.loads(line)
            if not isinstance(value, dict):
                raise ValueError(f"{path}:{line_number}: expected a JSON object")
            yield line_number, value


def summarize_catalog(cards_path: pathlib.Path, rulings_path: pathlib.Path) -> dict[str, Any]:
    oracle_ids: set[str] = set()
    names: set[str] = set()
    layouts: Counter[str] = Counter()
    games: Counter[str] = Counter()
    faces = 0
    cards_without_oracle_text = 0
    cards_without_oracle_id = 0
    duplicate_oracle_ids: list[str] = []

    for _, card in iter_jsonl_gzip(cards_path):
        oracle_id = card.get("oracle_id")
        if not oracle_id:
            cards_without_oracle_id += 1
        elif oracle_id in oracle_ids:
            duplicate_oracle_ids.append(oracle_id)
        else:
            oracle_ids.add(oracle_id)

        name = card.get("name")
        if isinstance(name, str):
            names.add(name)
        layouts[str(card.get("layout", "<missing>"))] += 1
        for game in card.get("games", []):
            games[str(game)] += 1
        card_faces = card.get("card_faces") or []
        faces += len(card_faces)
        has_text = bool(card.get("oracle_text")) or any(
            bool(face.get("oracle_text")) for face in card_faces if isinstance(face, dict)
        )
        if not has_text:
            cards_without_oracle_text += 1

    if duplicate_oracle_ids:
        sample = ", ".join(duplicate_oracle_ids[:5])
        raise ValueError(f"duplicate oracle_id values found (sample: {sample})")
    if cards_without_oracle_id:
        raise ValueError(f"{cards_without_oracle_id} Oracle-card rows lack oracle_id")

    ruling_sources: Counter[str] = Counter()
    ruling_oracle_ids: set[str] = set()
    orphan_rulings = 0
    ruling_count = 0
    for _, ruling in iter_jsonl_gzip(rulings_path):
        ruling_count += 1
        oracle_id = ruling.get("oracle_id")
        if oracle_id:
            ruling_oracle_ids.add(str(oracle_id))
            if oracle_id not in oracle_ids:
                orphan_rulings += 1
        ruling_sources[str(ruling.get("source", "<missing>"))] += 1

    return {
        "interpretation": (
            "oracle_cards contains one representative object per Oracle ID, not every printing. "
            "cards_without_oracle_text includes objects whose canonical characteristics legitimately "
            "have no rules-text field."
        ),
        "oracle_cards": {
            "rows": len(oracle_ids),
            "unique_oracle_ids": len(oracle_ids),
            "unique_names": len(names),
            "additional_card_faces": faces,
            "without_oracle_text": cards_without_oracle_text,
            "layouts": dict(sorted(layouts.items())),
            "games": dict(sorted(games.items())),
        },
        "rulings": {
            "rows": ruling_count,
            "unique_oracle_ids": len(ruling_oracle_ids),
            "orphan_rows": orphan_rulings,
            "sources": dict(sorted(ruling_sources.items())),
        },
    }


def build_hard_card_evidence(cards_path: pathlib.Path, rulings_path: pathlib.Path) -> dict[str, Any]:
    selected: dict[str, dict[str, Any]] = {}
    wanted_fields = (
        "oracle_id",
        "name",
        "layout",
        "mana_cost",
        "type_line",
        "oracle_text",
        "power",
        "toughness",
        "loyalty",
    )
    wanted_face_fields = (
        "oracle_id",
        "name",
        "mana_cost",
        "type_line",
        "oracle_text",
        "colors",
        "color_indicator",
        "power",
        "toughness",
        "loyalty",
        "defense",
    )
    for _, card in iter_jsonl_gzip(cards_path):
        if card.get("name") in CURATED_CARD_NAMES:
            selected[card["name"]] = {
                key: card[key] for key in wanted_fields if key in card
            }
            if card.get("card_faces"):
                selected[card["name"]]["card_faces"] = [
                    {
                        key: face[key]
                        for key in wanted_face_fields
                        if key in face
                    }
                    for face in card["card_faces"]
                ]

    missing = sorted(CURATED_CARD_NAMES - selected.keys())
    if missing:
        raise ValueError("curated cards absent from Oracle snapshot: " + ", ".join(missing))

    by_oracle_id = {card["oracle_id"]: card for card in selected.values()}
    for card in selected.values():
        card["rulings"] = []
    for _, ruling in iter_jsonl_gzip(rulings_path):
        card = by_oracle_id.get(ruling.get("oracle_id"))
        if card is not None:
            card["rulings"].append(
                {
                    key: ruling[key]
                    for key in ("source", "published_at", "comment")
                    if key in ruling
                }
            )

    return {
        "source_manifest": "snapshot-manifest.json",
        "purpose": "Pinned card facts and source rulings for research/hard-rulings.md",
        "cards": [selected[name] for name in sorted(selected)],
    }


def write_json_atomic(path: pathlib.Path, value: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, temporary_name = tempfile.mkstemp(prefix=path.name + ".", dir=path.parent)
    os.close(fd)
    temporary = pathlib.Path(temporary_name)
    try:
        with temporary.open("w", encoding="utf-8") as output:
            json.dump(value, output, indent=2, sort_keys=True)
            output.write("\n")
        temporary.replace(path)
        os.chmod(path, 0o644)
    finally:
        temporary.unlink(missing_ok=True)


def checked_snapshot_path(entry: dict[str, Any]) -> pathlib.Path:
    relative = pathlib.Path(entry["path"])
    path = (ROOT / relative).resolve()
    if not path.is_relative_to(SNAPSHOTS.resolve()):
        raise ValueError(f"snapshot path escapes research/snapshots: {relative}")
    return path


def load_manifest() -> dict[str, Any]:
    if not MANIFEST.exists():
        raise RuntimeError("snapshot manifest is absent")
    manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
    if manifest.get("schema_version") != 2:
        raise ValueError("unsupported snapshot manifest schema")
    entries = manifest.get("entries")
    if not isinstance(entries, dict) or not entries:
        raise ValueError("snapshot manifest entries must be a nonempty object")
    for key, entry in entries.items():
        if not isinstance(entry, dict):
            raise ValueError(f"snapshot entry {key!r} must be an object")
        checked_snapshot_path(entry)
        if not str(entry.get("url", "")).startswith("https://"):
            raise ValueError(f"snapshot entry {key!r} must use HTTPS")
        digest = entry.get("sha256")
        if not isinstance(digest, str) or not re.fullmatch(r"[0-9a-f]{64}", digest):
            raise ValueError(f"snapshot entry {key!r} has an invalid SHA-256")
        if not isinstance(entry.get("bytes"), int) or entry["bytes"] <= 0:
            raise ValueError(f"snapshot entry {key!r} has an invalid byte size")
    return manifest


def verify_fingerprint(
    label: str,
    path: pathlib.Path,
    expected_digest: str,
    expected_size: int,
) -> list[str]:
    if not path.exists():
        return [f"{label}: missing {path}"]
    digest, size = file_fingerprint(path)
    failures = []
    if digest != expected_digest:
        failures.append(f"{label}: SHA-256 mismatch")
    if size != expected_size:
        failures.append(f"{label}: byte-size mismatch")
    return failures


def verify_tracked() -> dict[str, Any]:
    manifest = load_manifest()
    derived = manifest.get("derived", {}).get("catalog_summary")
    if not isinstance(derived, dict):
        raise ValueError("snapshot manifest lacks catalog_summary provenance")
    path = (ROOT / derived["path"]).resolve()
    if path != SUMMARY.resolve():
        raise ValueError("catalog summary path is not research/catalog-summary.json")
    failures = verify_fingerprint(
        "catalog_summary",
        path,
        derived["sha256"],
        derived["bytes"],
    )
    if failures:
        raise RuntimeError("tracked research verification failed:\n- " + "\n- ".join(failures))
    return manifest


def refresh(keys: Iterable[str] = ()) -> None:
    """Pin the current upstream release of every source, or only of the bulk files in `keys`.

    A partial refresh keeps every other pin. `oracle_cards` names the release
    that each compliance case states, so new printings alone do not move it.
    """
    selected = set(keys)
    if unknown := sorted(selected - BULK_TYPES.keys()):
        raise ValueError(f"not a refreshable bulk file: {', '.join(unknown)}")
    SNAPSHOTS.mkdir(parents=True, exist_ok=True)
    fetched_at = utc_now()
    entries: dict[str, Any] = {}
    if MANIFEST.is_file():
        pinned = load_manifest()["entries"]
        kept = pinned if selected else ORACLE_GRAMMAR_INPUTS
        entries.update((key, pinned[key]) for key in kept if key in pinned)

    for source in () if selected else STATIC_SOURCES:
        destination = SNAPSHOTS / source["filename"]
        digest, size = download(source["url"], destination, "text/plain,application/pdf;q=0.9,*/*;q=0.8")
        entries[source["key"]] = {
            **source,
            "path": str(destination.relative_to(ROOT)),
            "sha256": digest,
            "bytes": size,
        }

    bulk_manifest = fetch_json(SCRYFALL_BULK_URL)
    definitions = {item["type"]: item for item in bulk_manifest.get("data", [])}
    for bulk_type, filename in BULK_TYPES.items():
        if selected and bulk_type not in selected:
            continue
        definition = definitions.get(bulk_type)
        if definition is None:
            raise RuntimeError(f"Scryfall bulk manifest does not contain {bulk_type!r}")
        url = definition.get("jsonl_download_uri")
        if not url:
            raise RuntimeError(f"{bulk_type!r} does not expose jsonl_download_uri")
        destination = SNAPSHOTS / filename
        digest, size = download(url, destination, "application/json,application/gzip;q=0.9,*/*;q=0.8")
        entries[bulk_type] = {
            "publisher": "Scryfall",
            "type": bulk_type,
            "description": definition.get("description"),
            "updated_at": definition.get("updated_at"),
            "url": url,
            "discovery_url": SCRYFALL_BULK_URL,
            "path": str(destination.relative_to(ROOT)),
            "sha256": digest,
            "bytes": size,
        }

    summary = summarize_catalog(
        CATALOG_SOURCE,
        SNAPSHOTS / BULK_TYPES["rulings"],
    )
    evidence = build_hard_card_evidence(
        CATALOG_SOURCE,
        SNAPSHOTS / BULK_TYPES["rulings"],
    )
    write_json_atomic(SUMMARY, summary)
    write_json_atomic(HARD_CARD_EVIDENCE, evidence)
    summary_digest, summary_size = file_fingerprint(SUMMARY)
    write_json_atomic(
        MANIFEST,
        {
            "schema_version": 2,
            "fetched_at": fetched_at,
            "user_agent": USER_AGENT,
            "entries": entries,
            "derived": {
                "catalog_summary": {
                    "path": str(SUMMARY.relative_to(ROOT)),
                    "sha256": summary_digest,
                    "bytes": summary_size,
                }
            },
        },
    )
    print(f"synced {len(entries)} sources; {summary['oracle_cards']['rows']} Oracle cards")


def restore(keys: list[str]) -> None:
    manifest = load_manifest()
    entries = manifest["entries"]
    keys = keys or list(entries)
    unknown = sorted(set(keys) - entries.keys())
    if unknown:
        raise ValueError(f"unknown research snapshot entries: {', '.join(unknown)}")
    SNAPSHOTS.mkdir(parents=True, exist_ok=True)
    for key in dict.fromkeys(keys):
        entry = entries[key]
        path = checked_snapshot_path(entry)
        failures = verify_fingerprint(
            key,
            path,
            entry["sha256"],
            entry["bytes"],
        )
        if not failures:
            continue
        download(entry["url"], path, "*/*", (entry["sha256"], entry["bytes"]))
    print(f"restored {len(set(keys))} pinned research snapshots")


def verify() -> None:
    manifest = verify_tracked()
    failures: list[str] = []
    for key, entry in manifest["entries"].items():
        failures.extend(
            verify_fingerprint(
                key,
                checked_snapshot_path(entry),
                entry["sha256"],
                entry["bytes"],
            )
        )
    if failures:
        raise RuntimeError("snapshot verification failed:\n- " + "\n- ".join(failures))

    summary = summarize_catalog(
        CATALOG_SOURCE,
        SNAPSHOTS / BULK_TYPES["rulings"],
    )
    evidence = build_hard_card_evidence(
        CATALOG_SOURCE,
        SNAPSHOTS / BULK_TYPES["rulings"],
    )
    expected_summary = json.loads(SUMMARY.read_text(encoding="utf-8"))
    if summary != expected_summary:
        raise RuntimeError("catalog summary differs from the pinned snapshots")
    if HARD_CARD_EVIDENCE.exists():
        expected_evidence = json.loads(HARD_CARD_EVIDENCE.read_text(encoding="utf-8"))
        if evidence != expected_evidence:
            raise RuntimeError("hard-card evidence differs from the pinned snapshots")
    print(
        "verified snapshots: "
        f"{summary['oracle_cards']['rows']} Oracle cards, "
        f"{summary['rulings']['rows']} rulings"
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="operation", required=True)
    refresh_parser = subparsers.add_parser("refresh", help="discover and pin current upstream releases")
    refresh_parser.add_argument(
        "entries", nargs="*", help="bulk files to refresh, such as default_cards; every source when omitted"
    )
    restore_parser = subparsers.add_parser("restore", help="download the exact releases in the manifest")
    restore_parser.add_argument("entries", nargs="*", help="snapshot entries to restore, or all when omitted")
    subparsers.add_parser("verify", help="verify snapshots and derived data without writing")
    subparsers.add_parser(
        "verify-tracked",
        help="verify tracked provenance without requiring ignored snapshots",
    )
    args = parser.parse_args()
    try:
        operations = {
            "refresh": lambda: refresh(args.entries),
            "restore": lambda: restore(args.entries),
            "verify": verify,
            "verify-tracked": verify_tracked,
        }
        operations[args.operation]()
    except (OSError, ValueError, RuntimeError, json.JSONDecodeError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
