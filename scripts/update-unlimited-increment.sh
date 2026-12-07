#!/usr/bin/env bash
set -euo pipefail

repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
source_inventory="$repository_root/target/unlimited/source-inventory.json"
generated_candidates="$repository_root/target/unlimited/candidates.jsonl"
generated_audit="$repository_root/target/unlimited/audit.json"
checked_candidates="$repository_root/fixtures/cards/unlimited-candidates.jsonl"
checked_audit="$repository_root/fixtures/cards/unlimited-audit.json"
mode=update
pending_set_case_arguments=()

while [[ $# != 0 ]]; do
  case $1 in
    --check)
      mode=check
      shift
      ;;
    --pending-set-case)
      if [[ $# -lt 2 ]]; then
        echo "--pending-set-case requires a value" >&2
        exit 2
      fi
      pending_set_case_arguments+=(--pending-set-case "$2")
      shift 2
      ;;
    *)
      echo "usage: scripts/update-unlimited-increment.sh [--check] [--pending-set-case CASE_ID]..." >&2
      exit 2
      ;;
  esac
done

oracle_snapshot="${VIZIER_ORACLE_GRAMMAR_SOURCE:-$repository_root/research/snapshots/oracle-grammar-source.jsonl.gz}"
oracle_faces="${VIZIER_ORACLE_FACES:-$repository_root/research/snapshots/oracle-faces.jsonl.gz}"
if [[ ! -f $oracle_snapshot || ! -f $oracle_faces ]]; then
  echo "Restore the pinned Oracle Grammar inputs with scripts/sync_research.py restore oracle_grammar_faces oracle_grammar_source" >&2
  exit 1
fi

mkdir -p "$repository_root/target/unlimited"
derived_root=$(python3 "$repository_root/scripts/prepare-compliance-corpus.py" --print-output-root)
index_command=(python3 "$repository_root/scripts/prepare-compliance-corpus.py")
if [[ ${#pending_set_case_arguments[@]} != 0 ]]; then
  index_command+=("${pending_set_case_arguments[@]}")
fi
"${index_command[@]}"
compliance_command=(
  python3 "$repository_root/compliance/run.py"
  --root "$derived_root/compliance"
)
if [[ ${#pending_set_case_arguments[@]} != 0 ]]; then
  compliance_command+=("${pending_set_case_arguments[@]}")
fi
"${compliance_command[@]}" check
python3 "$repository_root/scripts/manage-unlimited-tracker.py" \
  source-inventory "$source_inventory"

python3 "$repository_root/scripts/card_set_refresh.py" --root "$repository_root" \
  --published-faces "$oracle_faces" "$oracle_snapshot" \
  "$source_inventory" "$generated_candidates" "$generated_audit"

python3 - "$generated_audit" "$checked_audit" "$mode" <<'PY'
import json
from pathlib import Path
import sys

generated_path = Path(sys.argv[1])
checked_path = Path(sys.argv[2])
mode = sys.argv[3]
report = json.loads(generated_path.read_text(encoding="utf-8"))
previous = (
    json.loads(checked_path.read_text(encoding="utf-8"))
    if checked_path.is_file()
    else {}
)

counts = ", ".join(f"{key}={value}" for key, value in sorted(report["status_counts"].items()))
print(f"Unlimited increment {mode}: {report['card_count']} cards; {counts}")

old_cards = {card["oracle_id"]: card for card in previous.get("cards", [])}
new_cards = {card["oracle_id"]: card for card in report["cards"]}
print("Typed status changes:")
if previous and "cards" not in previous:
    print("  unavailable: the previous audit predates per-card status records")
else:
    changes = []
    for oracle_id in sorted(old_cards.keys() | new_cards.keys()):
        old = old_cards.get(oracle_id)
        new = new_cards.get(oracle_id)
        old_status = old["status"] if old else "absent"
        new_status = new["status"] if new else "absent"
        if old_status != new_status:
            name = (new or old)["name"]
            changes.append((name, oracle_id, old_status, new_status))
    if changes:
        for name, oracle_id, old_status, new_status in changes:
            print(f"  {name} ({oracle_id}): {old_status} -> {new_status}")
    else:
        print("  none")

old_versions = previous.get("format_versions", {})
new_versions = report["format_versions"]
version_changes = [
    (key, old_versions.get(key, "unknown"), value)
    for key, value in sorted(new_versions.items())
    if old_versions.get(key) != value
]
print("Required format-version changes:")
if version_changes:
    for key, old, new in version_changes:
        print(f"  {key}: {old} -> {new}")
else:
    print("  none")
old_compiler = previous.get("compiler_hash")
if old_compiler and old_compiler != report["compiler_hash"]:
    print(f"Artifact refresh required: compiler hash {old_compiler} -> {report['compiler_hash']}")
else:
    print("Artifact refresh required: no")

print("Ranked semantic clusters (complete unlocks / touched cards):")
for gap in report["semantic_clusters"][:5]:
    signature = " + ".join(gap["semantic_fragments"])
    print(
        f"  {gap['rank']}. {signature} "
        f"({gap['complete_unlock_count']} / {gap['blocked_count']}, route {gap['provisional_route']})"
    )
PY

if [[ $mode == check ]]; then
  cmp "$generated_audit" "$checked_audit"
  cmp "$generated_candidates" "$checked_candidates"
  "$repository_root/scripts/update-unlimited-playtest.sh" --check
else
  # Unchanged bytes keep their mtime, so crates embedding them stay fresh.
  refresh_indexes=false
  if ! cmp -s "$generated_audit" "$checked_audit"; then
    cp "$generated_audit" "$checked_audit"
    refresh_indexes=true
  fi
  if ! cmp -s "$generated_candidates" "$checked_candidates"; then
    cp "$generated_candidates" "$checked_candidates"
    refresh_indexes=true
  fi
  if [[ $refresh_indexes == true ]]; then
    "${index_command[@]}"
  fi
  "$repository_root/scripts/update-unlimited-playtest.sh"
fi

if [[ $mode == update ]]; then
  git -C "$repository_root" status --short
fi
