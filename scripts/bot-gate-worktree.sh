#!/usr/bin/env bash
# Runs the gate chain on a snapshot of this working tree in a sibling
# worktree with its own target directory, so the chain never holds this
# tree's build lock and a mid-chain edit cannot change what it tests.
#
# Usage: scripts/bot-gate-worktree.sh [gate arguments...]
# The worktree is ../<this directory>-gates, created on first use; its log is
# printed as the last line. Run it in the background and read the log.
set -euo pipefail
main=$(cd "$(dirname "$0")/.." && pwd)
gates="${main}-gates"
if [ ! -d "$gates" ]; then
  git -C "$main" worktree add --detach "$gates" HEAD
fi
head=$(git -C "$main" rev-parse HEAD)
git -C "$gates" checkout --detach --quiet "$head"
git -C "$gates" reset --hard --quiet "$head"
git -C "$gates" clean -fdq
if ! git -C "$main" diff --quiet HEAD; then
  git -C "$main" diff --binary HEAD | git -C "$gates" apply
fi
git -C "$main" ls-files --others --exclude-standard -z | while IFS= read -r -d '' path; do
  mkdir -p "$gates/$(dirname "$path")"
  cp "$main/$path" "$gates/$path"
done
log="$gates/gates.log"
(cd "$gates" && bash scripts/bot-gates.sh "$@" > "$log" 2>&1)
tail -3 "$log"
echo "$log"
