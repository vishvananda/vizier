#!/usr/bin/env bash
# The kernel development loop.
#
# Rung 1 proves a kernel change against the kernel's own tests and the
# contract kit in seconds, with no game module built. Rung 2 type-checks each
# game module against the kernel. Game suites and the repository gate are
# landing steps and are not run here.
#
#   scripts/check-kernel.sh          rungs 1 and 2
#   scripts/check-kernel.sh --fast   rung 1 only
set -euo pipefail
cd "$(dirname "$0")/.."
KERNEL=(-p vizier-core -p vizier-engine -p vizier-engine-testkit -p vizier-compliance-core -p vizier-search)
GAMES=(-p vizier-magic)

stage() {
  local label=$1; shift
  local start=$SECONDS
  "$@"
  printf '%-32s %4ss\n' "$label" "$((SECONDS - start))"
}

stage "rung 1: format" cargo fmt "${KERNEL[@]}" -- --check
stage "rung 1: clippy" cargo clippy "${KERNEL[@]}" --all-targets --quiet -- -D warnings
stage "rung 1: kernel tests" cargo test "${KERNEL[@]}" --quiet
if [[ "${1:-}" == "--fast" ]]; then exit 0; fi
stage "rung 2: game type-check" cargo check "${GAMES[@]}" --all-targets --quiet
