#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
scope="${1:-all}"

require_exact() {
  local label="$1"
  local expected="$2"
  local actual="$3"
  if [[ "$actual" != "$expected" ]]; then
    printf '%s version mismatch: expected %s, found %s\n' \
      "$label" "$expected" "$actual" >&2
    return 1
  fi
}

require_prefix() {
  local label="$1"
  local expected="$2"
  local actual="$3"
  if [[ "$actual" != "$expected"* ]]; then
    printf '%s version mismatch: expected %s, found %s\n' \
      "$label" "$expected" "$actual" >&2
    return 1
  fi
}

check_rust() {
  require_prefix "rustc" "rustc 1.98.0 " "$(rustc --version)"
  require_prefix "rustfmt" "rustfmt 1.9.0-stable " "$(rustfmt --version)"
  require_prefix "Clippy" "clippy 0.1.98 " "$(cargo clippy --version)"
}

check_wasm_target() {
  if ! rustup target list --installed | grep -Fxq wasm32-unknown-unknown; then
    printf 'missing Rust target: wasm32-unknown-unknown\n' >&2
    return 1
  fi
}

check_node() {
  require_exact "Node" "v26.0.0" "$(node --version)"
}

check_workers() {
  check_node
  require_exact "Wrangler" "4.143.0" "$(wrangler --version)"
}

check_wasm() {
  check_rust
  check_wasm_target
  require_exact "wasm-bindgen" \
    "wasm-bindgen 0.2.127" "$(wasm-bindgen --version)"
}

check_python() {
  python3 -c 'import sys; raise SystemExit(sys.version_info < (3, 11))' || {
    printf 'Python 3.11 or newer is required\n' >&2
    return 1
  }
}

case "$scope" in
  rust)
    check_rust
    ;;
  wasm)
    check_wasm
    ;;
  node)
    check_node
    ;;
  workers)
    check_workers
    ;;
  verify-native)
    check_rust
    check_python
    check_node
    ;;
  verify)
    check_rust
    check_python
    check_node
    ;;
  all)
    check_wasm
    check_python
    check_node
    ;;
  *)
    printf 'usage: %s [rust|wasm|node|workers|verify-native|verify|all]\n' \
      "$repo_root/scripts/check-tools.sh" >&2
    exit 2
    ;;
esac
