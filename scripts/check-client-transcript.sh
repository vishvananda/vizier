#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
temporary="$(mktemp -d "${TMPDIR:-/tmp}/vizier-client-transcript.XXXXXX")"
trap 'rm -rf "$temporary"' EXIT

if [[ "${1:-}" != "--skip-build" ]]; then
  cargo build --locked --manifest-path "$repo_root/Cargo.toml" -q \
    --profile test --workspace --all-features --example generate_client_transcript
fi
"$repo_root/target/debug/examples/generate_client_transcript" \
  "$temporary/transcript-v1.json"
diff "$repo_root/fixtures/client-kernel/transcript-v1.json" \
  "$temporary/transcript-v1.json"
