#!/usr/bin/env bash
set -euo pipefail

repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
source_file="$repository_root/fixtures/cards/vertical-slice.jsonl"
evidence="$repository_root/fixtures/cardpacks/vertical-slice.evidence"
artifact="$repository_root/fixtures/cardpacks/vertical-slice.vzc"
operation=build

if [[ ${1-} == "--check" ]]; then
  operation=verify
  shift
fi
if [[ $# != 0 ]]; then
  echo "usage: scripts/update-vertical-slice.sh [--check]" >&2
  exit 2
fi

if [[ $operation == build ]]; then
  cargo run --locked --manifest-path "$repository_root/Cargo.toml" -q \
    -p vizier-content-magic-compiler --features oracle-grammar --bin cardpack -- \
    evidence --oracle-grammar "$source_file" "$evidence"
fi
cargo run --locked --manifest-path "$repository_root/Cargo.toml" -q \
  -p vizier-content-magic-compiler --features oracle-grammar --bin cardpack -- \
  "$operation" --oracle-grammar "$source_file" "$evidence" "$artifact"

# The analysis fixtures use the same versioned codec as the vertical slice.
cargo run --locked --manifest-path "$repository_root/Cargo.toml" -q \
  -p vizier-content-magic-compiler --features oracle-grammar \
  --example refresh_analysis_cardpacks -- "$operation"
