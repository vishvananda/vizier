#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
"$repo_root/scripts/check-tools.sh" workers
"$repo_root/scripts/check-card-coordinator-worker.sh"
exec wrangler deploy --config "$repo_root/workers/card-coordinator/wrangler.jsonc"
