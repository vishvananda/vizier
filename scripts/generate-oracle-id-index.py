#!/usr/bin/env python3
"""Generate or verify the portable card-identity indexes from pinned snapshots."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
import re
import tomllib

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "compliance/catalog/oracle-ids.txt"
NAMES = ROOT / "compliance/catalog/oracle-names.tsv"
SUPPLEMENT = ROOT / "compliance/catalog/oracle-ids-supplement.txt"
EXCLUDED_LAYOUTS = {"art_series", "token", "double_faced_token", "emblem", "front_card"}
UUID = re.compile(r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\Z")


def snapshot_entries(
    parser: argparse.ArgumentParser, snapshot: Path, expected_digest: str,
) -> tuple[set[str], set[tuple[str, str]]]:
    if hashlib.sha256(snapshot.read_bytes()).hexdigest() != expected_digest:
        parser.error(f"{snapshot}: snapshot SHA-256 does not match compliance/corpus.conf")
    identities = set()
    names = set()
    with gzip.open(snapshot, "rt", encoding="utf-8") as source:
        for line in source:
            card = json.loads(line)
            if card.get("layout") in EXCLUDED_LAYOUTS:
                continue
            identity = card.get("oracle_id")
            if not isinstance(identity, str) or UUID.fullmatch(identity) is None:
                parser.error(f"{snapshot}: snapshot contains a card with an invalid Oracle UUID")
            name = card.get("name")
            if not isinstance(name, str) or not name.strip() or any(c in name for c in "\t\r\n"):
                parser.error(f"{snapshot}: snapshot contains an invalid card name for {identity}")
            identities.add(identity)
            names.add((name, identity))
    return identities, names


def index_header(release: str, source_digest: str) -> str:
    return f"# oracle_release = {release}\n# oracle_sha256 = {source_digest}\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("snapshot", type=Path, help="checksum-pinned oracle-cards.jsonl.gz")
    parser.add_argument(
        "--supplemental-snapshot", type=Path,
        help="generate or verify the explicit-ID supplement from its pinned Oracle snapshot",
    )
    parser.add_argument("--check", action="store_true", help="verify checked-in indexes")
    args = parser.parse_args()
    manifest = tomllib.loads((ROOT / "compliance/corpus.conf").read_text())
    digest = manifest["oracle_sha256"]
    identities, names = snapshot_entries(parser, args.snapshot, digest)
    header = index_header(manifest["oracle_release"], digest)
    outputs = {
        OUTPUT: header + "".join(f"{identity}\n" for identity in sorted(identities)),
        NAMES: header + "".join(f"{name}\t{identity}\n" for name, identity in sorted(names)),
    }
    supplement = manifest.get("oracle_identity_supplement")
    if args.supplemental_snapshot:
        if supplement is None:
            parser.error("missing supplemental Oracle identity pin in compliance/corpus.conf")
        snapshot_ids, _ = snapshot_entries(parser, args.supplemental_snapshot, supplement["sha256"])
        added = snapshot_ids - identities
        content = index_header(supplement["release"], supplement["sha256"]) + "".join(
            f"{identity}\n" for identity in sorted(added)
        )
        index_digest = hashlib.sha256(content.encode("utf-8")).hexdigest()
        if index_digest != supplement["index_sha256"]:
            parser.error(f"generated supplemental Oracle index SHA-256 is {index_digest}; "
                         "it does not match compliance/corpus.conf")
        outputs[SUPPLEMENT] = content
    elif args.check and supplement is not None:
        bundled = SUPPLEMENT.read_bytes() if SUPPLEMENT.is_file() else b""
        header = index_header(supplement["release"], supplement["sha256"]).encode("utf-8")
        if (not bundled.startswith(header)
                or hashlib.sha256(bundled).hexdigest() != supplement["index_sha256"]):
            parser.error("supplemental Oracle index does not match the pins in compliance/corpus.conf")
    for path, content in outputs.items():
        if args.check:
            if not path.is_file() or path.read_text(encoding="utf-8") != content:
                parser.error(f"Oracle identity index is stale: {path.name}")
        else:
            path.write_text(content, encoding="utf-8")
    print(f"{len(identities)} Oracle card IDs and {len(names)} name-to-ID entries")
    if args.supplemental_snapshot:
        print(f"{len(added)} supplemental explicit Oracle IDs")


if __name__ == "__main__":
    main()
