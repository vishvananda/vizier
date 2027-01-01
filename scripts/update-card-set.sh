#!/usr/bin/env bash
set -euo pipefail

repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
mode=update

if [[ ${1-} == --check ]]; then
  mode=check
  shift
fi
if [[ $# == 0 ]]; then
  echo "usage: scripts/update-card-set.sh [--check] SET..." >&2
  exit 2
fi
set_codes=()
membership_arguments=()
for requested_set in "$@"; do
  set_code=$(printf '%s' "$requested_set" | tr '[:lower:]' '[:upper:]')
  if [[ ! $set_code =~ ^[A-Z0-9]{3,5}$ ]]; then
    echo "invalid set code: $requested_set" >&2
    exit 2
  fi
  if [[ ${#set_codes[@]} != 0 ]]; then
    for previous in "${set_codes[@]}"; do
      if [[ $previous == "$set_code" ]]; then
        echo "duplicate set code: $set_code" >&2
        exit 2
      fi
    done
  fi
  set_codes+=("$set_code")
done

oracle_snapshot="${VIZIER_ORACLE_GRAMMAR_SOURCE:-$repository_root/research/snapshots/oracle-grammar-source.jsonl.gz}"
oracle_faces="${VIZIER_ORACLE_FACES:-$repository_root/research/snapshots/oracle-faces.jsonl.gz}"
if [[ ! -f $oracle_snapshot || ! -f $oracle_faces ]]; then
  echo "Restore the pinned Oracle Grammar inputs with scripts/sync_research.py restore oracle_grammar_faces oracle_grammar_source" >&2
  exit 1
fi
default_snapshot="${VIZIER_DEFAULT_CARD_SNAPSHOT:-$repository_root/research/snapshots/default-cards.jsonl.gz}"

for set_code in "${set_codes[@]}"; do
  if [[ $set_code != 2ED && -f $default_snapshot ]]; then
    membership_arguments+=(--set-code "$set_code")
  else
    python3 "$repository_root/scripts/card_support.py" --set-code "$set_code" check
  fi
done
if [[ ${#membership_arguments[@]} != 0 ]]; then
  membership_arguments+=(import-membership "$default_snapshot")
  if [[ $mode == check ]]; then
    membership_arguments+=(--check)
  fi
  python3 "$repository_root/scripts/manage-card-set.py" "${membership_arguments[@]}"
fi

# Each multi-set command reads every set's support records once; one process
# per set would re-read the whole corpus for every set.
oracle_arguments=()
refresh_arguments=()
source_inventories=()
for set_code in "${set_codes[@]}"; do
  generated_root="$repository_root/target/card-sets/$set_code"
  source_inventory="$generated_root/source-inventory.json"
  mkdir -p "$generated_root"
  oracle_arguments+=(--set-code "$set_code")
  source_inventories+=("$source_inventory")
  refresh_arguments+=("$source_inventory" "$generated_root/candidates.jsonl" "$generated_root/audit.json")
done
python3 "$repository_root/scripts/manage-card-set.py" \
  "${oracle_arguments[@]}" source-inventory "${source_inventories[@]}"
python3 "$repository_root/scripts/card_set_refresh.py" --root "$repository_root" \
  --published-faces "$oracle_faces" "$oracle_snapshot" "${refresh_arguments[@]}"

# Resolve every set's paths first, so one Python process can check the
# tracked compiler hashes and print every set's report.
checked_candidates=()
checked_audits=()
generated_candidates=()
sync_audits=()
report_arguments=()
for set_code in "${set_codes[@]}"; do
  if [[ $set_code == 2ED ]]; then
    checked_candidate="$repository_root/fixtures/cards/unlimited-candidates.jsonl"
    checked_audit="$repository_root/fixtures/cards/unlimited-audit.json"
  else
    checked_candidate="$repository_root/fixtures/cards/sets/$set_code/candidates.jsonl"
    checked_audit="$repository_root/fixtures/cards/sets/$set_code/audit.json"
  fi
  generated_candidate="$repository_root/target/card-sets/$set_code/candidates.jsonl"
  generated_audit="$repository_root/target/card-sets/$set_code/audit.json"
  checked_candidates+=("$checked_candidate")
  checked_audits+=("$checked_audit")
  generated_candidates+=("$generated_candidate")
  sync_audits+=("$generated_audit")
  report_arguments+=("$set_code" "$generated_audit")
done

python3 - "$mode" "$repository_root/policy/card-scale-architecture.json" \
  "${report_arguments[@]}" <<'PY'
import json
from pathlib import Path
import sys

mode, architecture_path, *pairs = sys.argv[1:]
architecture = json.loads(Path(architecture_path).read_text(encoding="utf-8"))
variant_usage = architecture["middle_tier"]["variant_usage"]
for set_code, audit in zip(pairs[::2], pairs[1::2]):
    report = json.loads(Path(audit).read_text(encoding="utf-8"))
    counts = ", ".join(
        f"{key}={value}" for key, value in sorted(report["status_counts"].items())
    )
    print(f"{set_code} set {mode}: {report['card_count']} cards; {counts}")
    print("Ranked semantic clusters (complete unlocks / touched cards):")
    for gap in report["semantic_clusters"][:5]:
        signature = " + ".join(gap["semantic_fragments"])
        touches = []
        for primitive in gap["likely_primitives"]:
            tier, separator, variant = primitive.partition("::")
            usage = variant_usage.get(tier, {}).get(variant) if separator else None
            if usage is not None:
                touches.append(f"{primitive}={usage['count']} cards")
        existing = f"; existing: {', '.join(touches)}" if touches else ""
        print(
            f"  {gap['rank']}. {signature} "
            f"({gap['complete_unlock_count']} / {gap['blocked_count']}, "
            f"route {gap['provisional_route']}){existing}"
        )
    print("Verified middle-tier census:")
    for tier, variants in variant_usage.items():
        used = sum(value["count"] > 0 for value in variants.values())
        single = sum(value["count"] == 1 for value in variants.values())
        print(f"  {tier}: {used}/{len(variants)} used; {single} single-consumer")
PY

for index in "${!set_codes[@]}"; do
  if [[ $mode == check ]]; then
    cmp "${generated_candidates[$index]}" "${checked_candidates[$index]}"
    cmp "${sync_audits[$index]}" "${checked_audits[$index]}"
  else
    mkdir -p "$(dirname "${checked_candidates[$index]}")"
    # Unchanged bytes keep their mtime: Cargo rebuilds every crate that embeds
    # the candidate catalogs when any of them looks newer.
    cmp -s "${generated_candidates[$index]}" "${checked_candidates[$index]}" ||
      cp "${generated_candidates[$index]}" "${checked_candidates[$index]}"
    cmp -s "${sync_audits[$index]}" "${checked_audits[$index]}" ||
      cp "${sync_audits[$index]}" "${checked_audits[$index]}"
  fi
done
sync_arguments=("${oracle_arguments[@]}" sync-audit "${sync_audits[@]}")
if [[ $mode == check ]]; then
  sync_arguments+=(--check)
fi
python3 "$repository_root/scripts/manage-card-set.py" "${sync_arguments[@]}"
# A support record is verified only once its import status is compiled, and the
# audit sync above is what writes that status, after the membership import
# computed verification. A card newly compiled in one set and verified by a case
# in another stayed pending until the next update: batch 6e3c76b1 (2026-09-28)
# compiled C13's reprint of Grazing Gladehart, verified in ZEN, and the gate's
# check refused C13's record as stale after the batch's own normalization.
# Import the membership again from the synced statuses, so one update settles.
if [[ $mode == update && ${#membership_arguments[@]} != 0 ]]; then
  python3 "$repository_root/scripts/manage-card-set.py" "${membership_arguments[@]}"
fi
