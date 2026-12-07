#!/usr/bin/env bash
# Replays a set of hard positions -- lines of the index a batch run with
# VIZIER_HARD_POSITIONS writes -- with the command each line records, and
# summarizes the depth each search completed and the time it took. Every
# environment variable is passed through, so a search setting can be
# compared by running the same list twice.
#
# Usage: scripts/bench-hard-positions.sh LIST [BINARY]
#   LIST    index lines ("NAME ... | COMMAND"), one per position
#   BINARY  the bot_learn to replay with (default target/release/examples/bot_learn)
# Environment: JOBS (positions at a time, default 8), NODES (overrides each
# line's node budget).
set -euo pipefail
list=$1
binary=${2:-$(cd "$(dirname "$0")/.." && pwd)/target/release/examples/bot_learn}
jobs=${JOBS:-8}
out=$(mktemp)
trap 'rm -f "$out"' EXIT
replay() {
  local line=$1 binary=$2 name command result
  name=${line%% *}
  command=${line#*| }
  command=${command//bot_learn/$binary}
  if [ -n "${NODES:-}" ]; then
    command=$(echo "$command" | sed -E "s/(profile-position [^ ]+) [0-9]+/\\1 $NODES/")
  fi
  result=$(eval "$command" 2>/dev/null | grep -E ' nodes, depth ' | head -1)
  local nodes depth ms
  nodes=$(echo "$result" | grep -oE '[0-9]+ nodes' | grep -oE '[0-9]+')
  depth=$(echo "$result" | grep -oE 'depth [0-9]+' | grep -oE '[0-9]+')
  ms=$(echo "$result" | grep -oE 'best of [0-9]+ [0-9.]+ ms' | grep -oE '[0-9.]+ ms' | grep -oE '[0-9.]+')
  echo "$name ${nodes:-?} ${depth:-?} ${ms:-?}"
}
export -f replay
grep -v '^\s*$' "$list" | tr '\n' '\0' | xargs -0 -P "$jobs" -I{} bash -c 'replay "$1" "$2"' _ {} "$binary" > "$out"
sort "$out" | column -t
python3 - "$out" <<'EOF'
import statistics, sys
rows = [line.split() for line in open(sys.argv[1]) if line.strip()]
replayed = [(int(n), int(d), float(t)) for _, n, d, t in rows if '?' not in (n, d, t)]
# A position whose search made no node had one move and was not searched.
done = [row for row in replayed if row[0] > 0]
if not done:
    print("no position searched")
    sys.exit(1)
depths = [d for _, d, _ in done]
times = [t for _, _, t in done]
print(f"\n{len(replayed)} of {len(rows)} positions replayed, "
      f"{len(replayed) - len(done)} with one move")
print(f"depth: mean {statistics.mean(depths):.2f}, median {statistics.median(depths)}, "
      + ", ".join(f"{sum(1 for d in depths if d >= k)} at {k}+" for k in (1, 2, 3, 4)))
print(f"time: median {statistics.median(times):.0f} ms, total {sum(times)/1000:.1f} s")
EOF
