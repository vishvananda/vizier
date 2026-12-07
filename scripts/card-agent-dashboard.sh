#!/usr/bin/env bash
set -euo pipefail
script_dir=$(cd "$(dirname "$0")" && pwd)
exec python3 "$script_dir/card-agent-dashboard.py" \
  --ssh ralph \
  --database "${VIZIER_CARD_QUEUE_DATABASE:-/home/vishvananda/vizier-card-queue-cutover-20260907-SEwksw/coordinator/queue.sqlite}" \
  "$@"
