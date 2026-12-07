#!/usr/bin/env bash
set -euo pipefail

repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
mode=update
pending_set_case_arguments=()

check_protocol_transcript() {
  cargo test --locked --manifest-path "$repository_root/Cargo.toml" -q \
    -p vizier-protocol --all-features protocol_transcript
}

card_set_codes() {
  for collection in "$repository_root"/fixtures/card-support/*/collection.json; do
    basename "$(dirname "$collection")"
  done
}

check_card_sets() {
  local command=("$repository_root/scripts/check-card-sets.sh")
  if [[ ${#pending_set_case_arguments[@]} != 0 ]]; then
    command+=("${pending_set_case_arguments[@]}")
  fi
  "${command[@]}"
}

update_card_sets() {
  local set_codes=()
  for set_code in $(card_set_codes); do
    if [[ $set_code == 2ED ]]; then
      continue
    fi
    set_codes+=("$set_code")
  done
  if [[ ${#set_codes[@]} != 0 ]]; then
    "$repository_root/scripts/update-card-set.sh" "${set_codes[@]}"
  fi
  local index_command=(
    python3 "$repository_root/scripts/prepare-compliance-corpus.py"
  )
  if [[ ${#pending_set_case_arguments[@]} != 0 ]]; then
    index_command+=("${pending_set_case_arguments[@]}")
  fi
  "${index_command[@]}"
  # Publish the verified membership before rebuilding the set packs that select from it.
  "$repository_root/scripts/update-supported-playtest.sh"
  if [[ ${#set_codes[@]} != 0 ]]; then
    "$repository_root/scripts/update-card-set-playtest.sh" "${set_codes[@]}"
  fi
}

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
      echo "usage: scripts/update-publication-artifacts.sh [--check] [--pending-set-case CASE_ID]..." >&2
      exit 2
      ;;
  esac
done

if [[ $mode == check ]]; then
  "$repository_root/scripts/update-vertical-slice.sh" --check
  unlimited_command=("$repository_root/scripts/update-unlimited-increment.sh" --check)
  if [[ ${#pending_set_case_arguments[@]} != 0 ]]; then
    unlimited_command+=("${pending_set_case_arguments[@]}")
  fi
  "${unlimited_command[@]}"
  check_card_sets
  python3 "$repository_root/scripts/sync-protocol-transcript.py" --check
  check_protocol_transcript
  "$repository_root/scripts/check-client-transcript.sh"
  exit 0
fi

"$repository_root/scripts/update-vertical-slice.sh"
unlimited_command=("$repository_root/scripts/update-unlimited-increment.sh")
if [[ ${#pending_set_case_arguments[@]} != 0 ]]; then
  unlimited_command+=("${pending_set_case_arguments[@]}")
fi
"${unlimited_command[@]}"
update_card_sets
python3 "$repository_root/scripts/check-card-scale-architecture.py" refresh-census
python3 "$repository_root/scripts/sync-protocol-transcript.py"
check_protocol_transcript
cargo run --locked --manifest-path "$repository_root/Cargo.toml" -q \
  -p vizier-client-core --all-features --example generate_client_transcript -- \
  "$repository_root/fixtures/client-kernel/transcript-v1.json"
git -C "$repository_root" status --short
