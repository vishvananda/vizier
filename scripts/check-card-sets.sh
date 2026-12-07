#!/usr/bin/env bash
set -euo pipefail

repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
pending_set_case_arguments=()

while [[ $# != 0 ]]; do
  case $1 in
    --pending-set-case)
      if [[ $# -lt 2 ]]; then
        echo "--pending-set-case requires a value" >&2
        exit 2
      fi
      pending_set_case_arguments+=(--pending-set-case "$2")
      shift 2
      ;;
    *)
      echo "usage: scripts/check-card-sets.sh [--pending-set-case CASE_ID]..." >&2
      exit 2
      ;;
  esac
done

set_codes=()
for collection in "$repository_root"/fixtures/card-support/*/collection.json; do
  set_code=$(basename "$(dirname "$collection")")
  if [[ $set_code == 2ED ]]; then
    continue
  fi
  set_codes+=("$set_code")
done
if [[ ${#set_codes[@]} != 0 ]]; then
  "$repository_root/scripts/update-card-set.sh" --check "${set_codes[@]}"
  "$repository_root/scripts/update-card-set-playtest.sh" --check "${set_codes[@]}"
fi
index_command=(
  python3 "$repository_root/scripts/prepare-compliance-corpus.py"
)
if [[ ${#pending_set_case_arguments[@]} != 0 ]]; then
  index_command+=("${pending_set_case_arguments[@]}")
fi
"${index_command[@]}"
"$repository_root/scripts/update-supported-playtest.sh" --check
