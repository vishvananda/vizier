#!/usr/bin/env bash
set -euo pipefail

# Builds the supported playtest pack, a release directory: the descriptor, the
# core, 256 shard files, the coverage evidence, the ID ledger and the card
# evidence. The ledger keeps the IDs of published rows, so one new card changes
# few files. `--check` rebuilds it and compares each file.
repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
checked_source="$repository_root/fixtures/cards/supported-playtest.jsonl"
checked_pack="$repository_root/fixtures/cardpacks/supported-playtest"
checked_evidence="$checked_pack/cards.evidence"
ledger="$checked_pack/ledger.txt"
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
evidence="$generated/cards.evidence"

# Ordered single-source compilation is opt-in. Leave both passes serial when
# unset; each pass loads and compiles its own source and evidence independently.
ordered_jobs=()
if [[ ${VIZIER_PLAYTEST_JOBS+x} ]]; then
  if [[ ! $VIZIER_PLAYTEST_JOBS =~ ^[0-9]+$ || $VIZIER_PLAYTEST_JOBS =~ ^0+$ ]]; then
    printf 'VIZIER_PLAYTEST_JOBS must be a positive integer.\n' >&2
    exit 2
  fi
  ordered_jobs=(--jobs "$VIZIER_PLAYTEST_JOBS")
fi

python3 "$repository_root/scripts/supported_cards.py" oracle-sources "$source"
"${cardpack[@]}" evidence --oracle-grammar --published-faces "$faces" "${ordered_jobs[@]}" "$source" "$evidence"

if [[ $mode == check ]]; then
  cmp "$source" "$checked_source"
  cmp "$evidence" "$checked_evidence"
  # Links with the directory's ledger and compares every file of the release.
  "${cardpack[@]}" verify --oracle-grammar --published-faces "$faces" "${ordered_jobs[@]}" "$source" "$evidence" "$checked_pack"
  "${cardpack[@]}" release-check "$checked_pack"
else
  # Only a pack that does not exist yet starts a ledger. A directory that lost
  # its ledger is refused, because new IDs would replace the published ones.
  first_release=
  [[ -d $checked_pack ]] || first_release=--first-release
  # The writer proves that each reassembled row equals the linked row.
  "${cardpack[@]}" release-write --published-faces "$faces" "${ordered_jobs[@]}" ${first_release:+"$first_release"} \
    "$source" "$evidence" "$ledger" "$checked_pack"
  cmp -s "$source" "$checked_source" || cp "$source" "$checked_source"
  cmp -s "$evidence" "$checked_evidence" || cp "$evidence" "$checked_evidence"
  # Reads the directory back as a consumer does.
  "${cardpack[@]}" release-check "$checked_pack"
fi
