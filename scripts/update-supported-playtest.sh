#!/usr/bin/env bash
set -euo pipefail

repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
checked_source="$repository_root/fixtures/cards/supported-playtest.jsonl"
checked_evidence="$repository_root/fixtures/cardpacks/supported-playtest.evidence"
checked_artifact="$repository_root/fixtures/cardpacks/supported-playtest.vzc"
faces="${VIZIER_ORACLE_FACES:-$repository_root/research/snapshots/oracle-faces.jsonl.gz}"
mode=publish

if [[ ${1-} == --check ]]; then
  mode=check
  shift
fi
if [[ $# != 0 ]]; then
  echo "usage: scripts/update-supported-playtest.sh [--check]" >&2
  exit 2
fi
if [[ ! -f $faces ]]; then
  printf 'Pinned Oracle Grammar face archive is missing at %s. Run scripts/sync_research.py restore oracle_grammar_faces or set VIZIER_ORACLE_FACES.\n' "$faces" >&2
  exit 2
fi

cardpack=(
  cargo run --locked --manifest-path "$repository_root/Cargo.toml" --quiet
  --package vizier-content-magic-compiler --features oracle-grammar --bin cardpack --
)
generated=$(mktemp -d "${TMPDIR:-/tmp}/vizier-supported.XXXXXX")
trap 'rm -rf "$generated"' EXIT
source="$generated/supported.jsonl"
evidence="$generated/supported.evidence"
artifact="$generated/supported.vzc"

python3 "$repository_root/scripts/supported_cards.py" oracle-sources "$source"
"${cardpack[@]}" build-packs --oracle-grammar --published-faces "$faces" \
  "$source" "$evidence" "$artifact"

if [[ $mode == check ]]; then
  cmp "$source" "$checked_source"
  cmp "$evidence" "$checked_evidence"
  cmp "$artifact" "$checked_artifact"
else
  cmp -s "$source" "$checked_source" || cp "$source" "$checked_source"
  cmp -s "$evidence" "$checked_evidence" || cp "$evidence" "$checked_evidence"
  cmp -s "$artifact" "$checked_artifact" || cp "$artifact" "$checked_artifact"
fi
