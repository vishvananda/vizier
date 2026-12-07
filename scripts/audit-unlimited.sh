#!/usr/bin/env bash
set -euo pipefail

repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
exec "$repository_root/scripts/update-card-set.sh" --check 2ED
