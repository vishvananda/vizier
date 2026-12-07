#!/usr/bin/env bash
# The gate chain for a search-work slice, once per slice before its commit:
# formatting, clippy on every workspace target, the card-scale architecture
# check, the structure build, the two library suites, the example tests
# (the learning harness's codec and labelling live there) and the test
# selection. Run it in the gate worktree (scripts/bot-gate-worktree.sh) so
# it never holds the main tree's build lock. Each step reports its time.
#
# Usage: scripts/bot-gates.sh
set -uo pipefail
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
failed=0
step() {
  local started=$SECONDS name=$1
  shift
  echo "=== $name"
  if "$@"; then
    echo "    ok ($((SECONDS - started))s)"
  else
    echo "    FAILED ($((SECONDS - started))s)"
    failed=1
  fi
}
step "fmt" cargo fmt --all -- --check
step "clippy, workspace, all targets" bash -c 'cargo clippy --locked --workspace --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)" -A8 | head -60; test "${PIPESTATUS[0]}" -eq 0'
step "architecture" python3 scripts/check-card-scale-architecture.py check
step "structure" bash -c 'touch crates/vizier-structure/build.rs && cargo build --locked -p vizier-structure 2>&1 | grep -E "error|violat|exceeds|missing|unsupported" | head -20; test "${PIPESTATUS[0]}" -eq 0'
step "tests" bash -c 'cargo test --locked -p vizier-magic -p vizier-magic-wire --lib 2>&1 | grep -E "^test result|FAILED|panicked|^error" | head -12; test "${PIPESTATUS[0]}" -eq 0'
step "example tests" bash -c 'cargo test --locked -p vizier-magic --examples 2>&1 | grep -E "^test result|FAILED|panicked|^error" | head -12; test "${PIPESTATUS[0]}" -eq 0'
step "selection" python3 scripts/accept-rust-test-selection.py
if [ "$failed" -eq 0 ]; then echo "GATES_OK"; else echo "GATES_FAILED"; fi
echo ALL_DONE
exit "$failed"
