#!/usr/bin/env bash
set -euo pipefail

repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
if [[ $# -gt 1 ]] || [[ $# == 1 && $1 != --check ]]; then
  echo "usage: scripts/update-unlimited-playtest.sh [--check]" >&2
  exit 2
fi
exec "$repository_root/scripts/update-card-set-playtest.sh" "$@" 2ED
