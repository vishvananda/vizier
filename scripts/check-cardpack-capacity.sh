#!/usr/bin/env bash
set -euo pipefail

repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

cargo test --locked --release \
  --manifest-path "$repository_root/Cargo.toml" \
  -p vizier-content-magic-compiler --all-features --lib \
  capacity_tests::ten_thousand_definition_cardpack_stays_within_budget \
  -- --exact --ignored --nocapture
