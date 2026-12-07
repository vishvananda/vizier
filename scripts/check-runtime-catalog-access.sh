#!/usr/bin/env bash
set -euo pipefail

repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

python3 "$repository_root/scripts/check-runtime-catalog-scans.py"
cargo test --locked --manifest-path "$repository_root/Cargo.toml" \
  -p vizier-magic --all-features --lib \
  game::full_game_tests::complete_game_combines_combat_and_spell_damage \
  -- --exact
cargo test --locked --manifest-path "$repository_root/Cargo.toml" \
  -p vizier-magic --all-features --lib \
  game::evaluator::tests::schedule_actions_preserve_linked_ability_boundary_and_capture \
  -- --exact
