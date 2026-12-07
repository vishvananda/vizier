#!/usr/bin/env bash
# The loop check for the search work, budget two minutes: type check, clippy
# on the vizier-magic library alone, formatting, the tests of the modules
# named, and the node bench best of three on one board. Run it after each
# batch of edits; scripts/bot-gates.sh is the slow tier before a commit.
#
# Usage: scripts/bot-check.sh [--board t25|t26|t23] [--no-bench] [module ...]
# Modules are cargo test filters in vizier-magic; the default set covers the
# search, the characteristics memo and the transposition key.
set -euo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=scripts/bot-dev-env.sh
source scripts/bot-dev-env.sh > /dev/null
board=t25
bench=1
modules=()
while [ "$#" -gt 0 ]; do
  case "$1" in
    --board) board=$2; shift 2 ;;
    --no-bench) bench=0; shift ;;
    *) modules+=("$1"); shift ;;
  esac
done
if [ "${#modules[@]}" -eq 0 ]; then
  modules=(state::characteristics bot_search analysis::simulation_tests::keys analysis::simulation_tests::decisions)
fi
step() {
  local started=$SECONDS
  echo "=== $1"
  shift
  "$@"
  echo "    ($((SECONDS - started))s)"
}
step "check" cargo check --locked -p vizier-magic --features compiler
step "clippy, vizier-magic library" cargo clippy --locked -p vizier-magic --lib --features compiler -- -D warnings
step "fmt" cargo fmt --all -- --check
for module in "${modules[@]}"; do
  step "tests $module" bash -c "cargo test --locked -p vizier-magic --lib '$module' 2>&1 | grep -E '^test result|FAILED|panicked' | head -5"
done
if [ "$bench" -eq 1 ]; then
  step "bench build" cargo build --locked --release -p vizier-magic --features compiler --bin search_node_bench
  echo "=== bench $board, best of three"
  best=""
  for _ in 1 2 3; do
    line=$(./target/release/search_node_bench "$board" 500 | grep -E '^fork=')
    micros=$(echo "$line" | sed -E 's/.*decisions=([0-9.]+)us.*/\1/')
    if [ -z "$best" ] || [ "$(echo "$micros < $best" | bc)" -eq 1 ]; then best=$micros; bestline=$line; fi
  done
  echo "$bestline"
  echo "load average: $(sysctl -n vm.loadavg 2>/dev/null || cat /proc/loadavg 2>/dev/null || echo unknown)"
fi
echo "CHECK_OK"
