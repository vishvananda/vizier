#!/usr/bin/env bash
set -euo pipefail

repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
if [[ $# != 0 && ( $# != 1 || $1 != "--check" ) ]]; then
  echo "usage: scripts/update-unlimited-candidates.sh [--check]" >&2
  exit 2
fi

"$repository_root/scripts/update-card-set.sh" "$@" 2ED
"$repository_root/scripts/update-unlimited-playtest.sh" "$@"
