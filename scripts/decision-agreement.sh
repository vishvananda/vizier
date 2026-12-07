#!/usr/bin/env bash
# Replays a list of positions -- index lines a batch run with
# VIZIER_HARD_POSITIONS writes -- and records each search's decision, depth
# and time. With REFERENCE, a file this script wrote earlier (usually with a
# much larger budget), it reports how often the decisions agree with it: a
# minutes-long measure of whether a search change chooses better, where an
# arena takes hours. Every environment variable is passed through.
#
# Usage: scripts/decision-agreement.sh LIST BINARY OUT [REFERENCE]
# Environment: JOBS (default 16), NODES and DEPTH (override each line's
# budget and the depth cap). Each line carries the small budget its batch
# recorded, so compare runs at one explicit NODES and DEPTH: references at
# NODES=60000 DEPTH=8, candidates at NODES=6000 DEPTH=6.
set -euo pipefail
list=$1 binary=$2 out=$3 reference=${4:-}
jobs=${JOBS:-16}
replay() {
  local line=$1 binary=$2 name command result
  name=${line%% *}
  command=${line#*| }
  command=${command//bot_learn/$binary}
  if [ -n "${NODES:-}" ]; then
    command=$(echo "$command" | sed -E "s/(profile-position [^ ]+) [0-9]+/\\1 $NODES/")
  fi
  if [ -n "${DEPTH:-}" ]; then
    command="VIZIER_POSITION_DEPTH=$DEPTH $command"
  fi
  result=$(eval "$command" 2>/dev/null || true)
  local stats decision
  stats=$(echo "$result" | grep -E ' nodes, depth ' | head -1)
  decision=$(echo "$result" | grep -E '^decision ' | head -1 | sed 's/^decision //')
  local depth ms
  depth=$(echo "$stats" | grep -oE 'depth [0-9]+' | grep -oE '[0-9]+')
  ms=$(echo "$stats" | grep -oE 'best of [0-9]+ [0-9.]+ ms' | grep -oE '[0-9.]+ ms' | grep -oE '[0-9.]+')
  printf '%s\t%s\t%s\t%s\n' "$name" "${depth:-?}" "${ms:-?}" "${decision:-?}"
}
export -f replay
grep -v '^\s*$' "$list" | tr '\n' '\0' | xargs -0 -P "$jobs" -I{} bash -c 'replay "$1" "$2"' _ {} "$binary" | sort > "$out"
python3 - "$out" "$reference" <<'PY'
import statistics, sys
rows = [line.rstrip('\n').split('\t') for line in open(sys.argv[1]) if line.strip()]
done = [r for r in rows if r[3] != '?']
depths = [int(r[1]) for r in done if r[1] != '?']
times = [float(r[2]) for r in done if r[2] != '?']
print(f"{len(done)} of {len(rows)} positions decided; depth mean {statistics.mean(depths):.2f}; "
      f"time median {statistics.median(times):.0f} ms, total {sum(times)/1000:.0f} s")
if len(sys.argv) > 2 and sys.argv[2]:
    ref = {r[0]: r[3] for r in (l.rstrip('\n').split('\t') for l in open(sys.argv[2]) if l.strip())}
    both = [r for r in done if ref.get(r[0], '?') != '?']
    agree = sum(1 for r in both if ref[r[0]] == r[3])
    print(f"agreement with reference: {agree} of {len(both)} ({100*agree/max(1,len(both)):.1f}%)")
PY
