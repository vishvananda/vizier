#!/usr/bin/env bash
# Runs the gate chain on the Ralph host against a snapshot of this working
# tree, so the chain never uses this laptop's cores or its build lock. The
# snapshot is a commit of the working tree (tracked changes and untracked
# files, ignored files left out) pushed over ssh to refs/gates/<name> in a
# dedicated checkout on the host; the host checks it out, runs
# scripts/bot-gates.sh with output streamed back here, and the policy file
# the selection step rewrites comes back when it changed.
#
# Usage: scripts/bot-remote-gates.sh
# Environment: BOT_GATE_HOST (ssh host, default ralph), BOT_GATE_DIR (the
# checkout on the host, default vizier-bot-gates, cloned from origin on first
# use), BOT_GATE_JOBS (CARGO_BUILD_JOBS on the host, default 16). The local
# log is target/bot-remote-gates.log, printed as the last line. Run it in the
# background and read the log; ALL_DONE is its last word either way.
set -euo pipefail
host=${BOT_GATE_HOST:-ralph}
remote=${BOT_GATE_DIR:-vizier-bot-gates}
jobs=${BOT_GATE_JOBS:-16}
main=$(cd "$(dirname "$0")/.." && pwd)
cd "$main"
mkdir -p target
log="$main/target/bot-remote-gates.log"
: > "$log"
say() { echo "$*" | tee -a "$log"; }

# A commit of the working tree through a temporary index, so the real index
# and HEAD stay as they are.
index=$(mktemp)
trap 'rm -f "$index"' EXIT
export GIT_INDEX_FILE=$index
git read-tree HEAD
git add -A
tree=$(git write-tree)
unset GIT_INDEX_FILE
head=$(git rev-parse HEAD)
if [ "$tree" = "$(git rev-parse "$head^{tree}")" ]; then
  snapshot=$head
else
  snapshot=$(git commit-tree "$tree" -p "$head" -m "Gate snapshot of $(git rev-parse --short "$head")")
fi
name=$(date +%Y%m%d-%H%M%S)-$(git rev-parse --short "$snapshot")
say "snapshot $snapshot (HEAD $(git rev-parse --short "$head")) as refs/gates/$name on $host:$remote"

ssh -o BatchMode=yes "$host" "test -d '$remote/.git' || git clone --quiet git@github.com:vishvananda/vizier.git '$remote'"
git push --quiet "$host:$remote" "$snapshot:refs/gates/$name"

# The chain itself. The host's checkout takes the snapshot, keeps its target
# directory, and builds incrementally: lint results do not depend on it and
# the second run of a slice is then mostly the tests.
set +e
ssh -o BatchMode=yes "$host" "cd '$remote' \
  && git reset --hard --quiet \
  && git checkout --detach --quiet 'refs/gates/$name' \
  && git clean -fdq \
  && CARGO_BUILD_JOBS=$jobs CARGO_INCREMENTAL=1 JOBS=8 bash scripts/bot-gates.sh 2>&1 | tee gates.log; \
  test \"\${PIPESTATUS[0]}\" -eq 0" 2>&1 | tee -a "$log"
code=${PIPESTATUS[0]}
set -e

# The selection step rewrites policy/required-tests.json; bring it back when
# the host's copy differs from the snapshot's.
if ssh -o BatchMode=yes "$host" "cd '$remote' && ! git diff --quiet -- policy/required-tests.json"; then
  rsync -q "$host:$remote/policy/required-tests.json" policy/required-tests.json
  say "policy/required-tests.json updated from $host"
fi
ssh -o BatchMode=yes "$host" "cd '$remote' && git update-ref -d 'refs/gates/$name'" || true
say "remote gates: exit $code"
echo "$log"
exit "$code"
