#!/usr/bin/env bash
set -euo pipefail

repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
mode=publish

case ${1-} in
  --check|--sync-cards)
    mode=${1#--}
    shift
    ;;
esac
if [[ $mode == sync-cards && $# -lt 2 ]] || [[ $mode != sync-cards && $# == 0 ]]; then
  echo "usage: scripts/update-card-set-playtest.sh [--check] SET..." >&2
  echo "       scripts/update-card-set-playtest.sh --sync-cards SET ORACLE_ID..." >&2
  exit 2
fi

# Checking or publishing many sets shares one read of the corpus's support
# records and one Cargo build, and runs each set's pack steps in a pool of
# VIZIER_PLAYTEST_JOBS jobs.
if [[ $mode != sync-cards ]]; then
  batch_command=(python3 "$repository_root/scripts/card_set_playtest.py")
  if [[ $mode == check ]]; then
    batch_command+=(--check)
  fi
  exec "${batch_command[@]}" "$@"
fi

set_code=$(printf '%s' "$1" | tr '[:lower:]' '[:upper:]')
shift
if [[ ! $set_code =~ ^[A-Z0-9]{3,5}$ ]]; then
  echo "invalid set code: $set_code" >&2
  exit 2
fi

faces="${VIZIER_ORACLE_FACES:-$repository_root/research/snapshots/oracle-faces.jsonl.gz}"
if [[ ! -f $faces ]]; then
  printf 'Pinned Oracle Grammar face archive is missing at %s. Run scripts/sync_research.py restore oracle_grammar_faces or set VIZIER_ORACLE_FACES.\n' "$faces" >&2
  exit 2
fi

generated=$(mktemp -d "${TMPDIR:-/tmp}/vizier-set-playtest.XXXXXX")
trap 'rm -rf "$generated"' EXIT
python3 "$repository_root/scripts/manage-card-set.py" \
  --set-code "$set_code" playtest "$generated/playtest.jsonl"
python3 "$repository_root/scripts/supported_cards.py" refresh-printings "$generated/playtest.jsonl"
cargo run --locked --manifest-path "$repository_root/Cargo.toml" --quiet \
  --package vizier-content-magic-compiler --features oracle-grammar --bin cardpack -- \
  evidence --oracle-grammar --published-faces "$faces" "$generated/playtest.jsonl" "$generated/fresh.evidence"
python3 "$repository_root/scripts/card_evidence.py" --set-code "$set_code" \
  update-selected "$generated/fresh.evidence" "$@"
