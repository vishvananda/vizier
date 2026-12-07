#!/usr/bin/env bash
set -euo pipefail

repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
oracle_snapshot="${VIZIER_ORACLE_GRAMMAR_SOURCE:-$repository_root/research/snapshots/oracle-grammar-source.jsonl.gz}"
oracle_faces="${VIZIER_ORACLE_FACES:-$repository_root/research/snapshots/oracle-faces.jsonl.gz}"

if [[ $# -lt 2 ]]; then
  echo "usage: scripts/check-card-agent-cardpack.sh SET ORACLE_ID..." >&2
  exit 2
fi
set_code=$(printf '%s' "$1" | tr '[:lower:]' '[:upper:]')
shift
if [[ ! $set_code =~ ^[A-Z0-9]{3}$ ]]; then
  echo "a valid set code is required" >&2
  exit 2
fi
if [[ ! -f $oracle_snapshot || ! -f $oracle_faces ]]; then
  echo "Restore the pinned Oracle Grammar inputs with scripts/sync_research.py restore oracle_grammar_faces oracle_grammar_source" >&2
  exit 2
fi
oracle_ids=("$@")

generated=$(mktemp -d "${TMPDIR:-/tmp}/vizier-card-agent-pack.XXXXXX")
trap 'rm -rf "$generated"' EXIT

python3 "$repository_root/scripts/manage-card-set.py" \
  --set-code "$set_code" source-inventory "$generated/source-inventory.json"
python3 "$repository_root/scripts/card_set_refresh.py" --root "$repository_root" \
  --published-faces "$oracle_faces" "$oracle_snapshot" "$generated/source-inventory.json" \
  "$generated/candidates.jsonl" "$generated/audit.json"

python3 - "$repository_root" "$set_code" "$oracle_snapshot" "$generated/candidates.jsonl" \
  "$generated/playtest.jsonl" "${oracle_ids[@]}" <<'PY'
import json
import gzip
from pathlib import Path
import sys

root = Path(sys.argv[1])
set_code = sys.argv[2]
snapshot = Path(sys.argv[3])
candidates_path = Path(sys.argv[4])
output = Path(sys.argv[5])
assigned = set(sys.argv[6:])
candidates = {
    row["oracle_id"]: row
    for line in candidates_path.read_text(encoding="utf-8").splitlines()
    if line.strip()
    for row in [json.loads(line)]
}
missing = sorted(assigned - set(candidates))
if missing:
    raise ValueError(f"assigned Oracle identity still does not compile: {missing[0]}")
verified = set()
for path in (root / "fixtures" / "card-support" / set_code / "cards").glob("*/*.json"):
    row = json.loads(path.read_text(encoding="utf-8"))
    if row["verification_status"] == "verified":
        verified.add(row["oracle_id"])
missing = sorted(verified - set(candidates))
if missing:
    raise ValueError(f"verified Oracle identity has no compiled candidate: {missing[0]}")
output.write_text(
    "".join(
        json.dumps(candidates[oracle_id], ensure_ascii=False, separators=(",", ":")) + "\n"
        for oracle_id in sorted(verified)
    ),
    encoding="utf-8",
)
sources = {}
with gzip.open(snapshot, "rt", encoding="utf-8") as stream:
    for line in stream:
        if not line.strip():
            continue
        row = json.loads(line)
        if row.get("oracle_id") in assigned:
            if row["oracle_id"] in sources:
                raise ValueError(f"duplicate assigned source: {row['oracle_id']}")
            sources[row["oracle_id"]] = row
missing = sorted(assigned - set(sources))
if missing:
    raise ValueError(f"assigned identity is absent from pinned Oracle source: {missing[0]}")
output.with_name("assigned-oracle.jsonl").write_text(
    "".join(json.dumps(sources[oracle_id], ensure_ascii=False) + "\n" for oracle_id in sorted(assigned)),
    encoding="utf-8",
)
PY

cargo run --locked --manifest-path "$repository_root/Cargo.toml" --quiet \
  --package vizier-content-magic-compiler --features oracle-grammar --bin cardpack -- \
  build-packs --oracle-grammar --published-faces "$oracle_faces" \
  "$generated/playtest.jsonl" "$generated/fresh.evidence" "$generated/playtest.vzc"
# Refresh only assigned records in the aggregate. Changes to any unassigned
# card still fail the aggregate comparison.
python3 "$repository_root/scripts/card_evidence.py" --set-code "$set_code" \
  update-selected "$generated/fresh.evidence" "${oracle_ids[@]}"
python3 "$repository_root/scripts/card_evidence.py" --set-code "$set_code" \
  check "$generated/fresh.evidence"
cargo run --locked --manifest-path "$repository_root/Cargo.toml" --quiet \
  --package vizier-content-magic-compiler --features oracle-grammar --bin rules-text-report -- \
  --require-complete "$generated/playtest.vzc" "$generated/playtest.jsonl" >/dev/null
cargo run --locked --manifest-path "$repository_root/Cargo.toml" --quiet \
  --package vizier-content-magic-compiler --features oracle-grammar --bin rules-text-report -- \
  --require-oracle "$generated/playtest.vzc" "$generated/assigned-oracle.jsonl" \
  "${oracle_ids[@]}"

echo "$set_code assigned-card cardpack passed for ${#oracle_ids[@]} cards"
