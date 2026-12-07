#!/usr/bin/env bash
# Build the client-core WASM package: the release module and its web bindings.
# Consumers that publish it pass their own output directory; the default is
# the package the ABI test reads.
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
output_dir="${1:-$repo_root/target/client-wasm}"
target_dir="${CARGO_TARGET_DIR:-$repo_root/target}"
if [[ "$target_dir" != /* ]]; then
  target_dir="$PWD/$target_dir"
fi

"$repo_root/scripts/check-tools.sh" wasm

# Rust records the absolute path of every source file it compiles. Remap this
# checkout and the Cargo registry so paths do not vary between builds. Rust may
# still arrange linked code differently across host platforms, so consumers
# compare provenance and generated bindings and exercise the rebuilt WASM ABI.
registry_root="${CARGO_HOME:-$HOME/.cargo}"
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$repo_root=/vizier"
RUSTFLAGS="$RUSTFLAGS --remap-path-prefix=$registry_root=/cargo"

cargo build --locked --manifest-path "$repo_root/Cargo.toml" -p vizier-client-core \
  --release --target wasm32-unknown-unknown --features wasm
wasm-bindgen \
  --target web \
  --out-dir "$output_dir" \
  --out-name vizier_client_core \
  "$target_dir/wasm32-unknown-unknown/release/vizier_client_core.wasm"
