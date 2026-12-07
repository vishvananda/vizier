#!/usr/bin/env bash
set -euo pipefail

repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

VIZIER_UPDATE_CARD_SCALE_BEHAVIOR=1 cargo test --locked \
  --manifest-path "$repository_root/Cargo.toml" \
  -p vizier-compliance --all-features --lib \
  characterization_tests::specialized_path_baseline_covers_runtime_debt \
  -- --exact

git -C "$repository_root" diff -- policy/card-scale-behavior.json
