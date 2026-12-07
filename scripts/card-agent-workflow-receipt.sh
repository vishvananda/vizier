#!/bin/sh
# Produce the workflow test receipt for one commit on the staging host and copy it here.
#
#   card-agent-workflow-receipt.sh COMMIT [SSH_HOST]
#
# The lane is bound by process creation, so it takes about two minutes on the
# 32-core staging host and twenty on a loaded laptop. The commit travels over
# SSH straight into the host's repository; nothing is pushed to origin. The
# pinned checkout it leaves behind is the one a deployment of COMMIT uses.
#
# The lane runs detached on the host and this side polls for its exit file, so a
# dropped SSH connection costs one poll, not the receipt (2026-10-25: a reset
# connection left the old foreground session waiting 50 minutes on a lane that
# had passed in six, inside a landing pause).
set -eu
[ $# -ge 1 ] || { echo "usage: $0 COMMIT [SSH_HOST]" >&2; exit 2; }
commit=$(git rev-parse --verify "$1^{commit}")
host=${2:-ralph}
short=$(printf %.9s "$commit")
day=$(date -u +%Y%m%d)
repo=${VIZIER_RECEIPT_REPO:-vizier-luna-card-workers}
jobs=${VIZIER_RECEIPT_JOBS:-12}
[ -z "$(git status --porcelain --untracked-files=no)" ] || echo "note: the receipt covers $short, not uncommitted changes" >&2

git push --quiet "ssh://$host/~/$repo" "$commit:refs/receipts/$short"
remote=vizier-tmp/workflow-receipt-$short
ssh -o BatchMode=yes "$host" "mkdir -p vizier-tmp && cat > $remote.sh" <<'REMOTE'
set -eu
commit=$1 short=$2 day=$3 repo=$4 jobs=$5
evidence=$HOME/vizier-card-pipeline-workflow-evidence-$day/$short
# Runtime checkouts go on the host's btrfs volume when it has a runtimes directory (2026-10-26: 68 checkouts in
# HOME held 63 GB). The cow-worktree shim snapshots the newest runtime there and resets it to the commit, so a new
# checkout costs only the files the commits changed; without the volume or the shim it is a plain worktree.
volume=/mnt/vizier/runtimes
tree=$HOME/vizier-card-pipeline-runtime-$short
if [ ! -d "$tree" ] && [ -d "$volume" ]; then
    tree=$volume/vizier-card-pipeline-runtime-$short
    if [ ! -d "$tree" ] && [ -x "$HOME/.cow/tool/bin/git" ] && [ -f /mnt/vizier/cow-runtime.conf ]; then
        source=$(ls -dt "$volume"/vizier-card-pipeline-runtime-* 2>/dev/null | head -1)
        COW_WORKTREE_CONFIG=/mnt/vizier/cow-runtime.conf COW_RUNTIME_SOURCE=$source \
            "$HOME/.cow/tool/bin/git" -C "$HOME/$repo" worktree add --quiet --detach "$tree" "$commit"
    fi
fi
[ -d "$tree" ] || git -C "$HOME/$repo" worktree add --quiet --detach "$tree" "$commit"
[ "$(git -C "$tree" rev-parse HEAD)" = "$commit" ] || { echo "$tree is not at $commit" >&2; exit 1; }
# Runners read the pinned card snapshots, which are ignored files: take them
# from the newest pinned checkout that has them.
for name in default-cards.jsonl.gz oracle-cards.jsonl.gz rulings.jsonl.gz \
        magic-comprehensive-rules-2026-08-07.txt magic-tournament-rules-2026-02-27.pdf; do
    [ -e "$tree/research/snapshots/$name" ] && continue
    source=$(ls -t "$HOME"/vizier-card-pipeline-runtime-*/research/snapshots/"$name" \
        "$volume"/vizier-card-pipeline-runtime-*/research/snapshots/"$name" 2>/dev/null | head -1)
    [ -n "$source" ] || { echo "no pinned checkout has $name" >&2; exit 1; }
    cp -p --reflink=auto "$source" "$tree/research/snapshots/$name"
done
mkdir -p "$evidence"
# The lane's scratch files go beside the checkouts, not on the host's tmpfs, whose inode budget other work on the
# host can exhaust (2026-10-04: a receipt died with ENOSPC on a 92%-full /tmp).
export TMPDIR="$HOME/vizier-tmp"
mkdir -p "$TMPDIR"
cd "$tree"
python3 scripts/run-python-tests.py --lane workflow --jobs "$jobs" --report "$evidence/workflow.json" \
    > "$evidence/run.log" 2>&1 || { tail -5 "$evidence/run.log" >&2; grep -B2 -A25 '^FAIL\|^ERROR' "$evidence/run.log" | head -80 >&2; exit 1; }
tail -1 "$evidence/run.log"
python3 scripts/workflow_test_lane.py require "$evidence/workflow.json" > /dev/null
[ -z "$(git status --porcelain)" ] || { echo "the lane changed tracked files in $tree" >&2; exit 1; }
REMOTE
ssh -o BatchMode=yes "$host" ": > $remote.exit; setsid sh -c 'sh $remote.sh $commit $short $day $repo $jobs > $remote.out 2>&1; echo \$? > $remote.exit' < /dev/null > /dev/null 2>&1 &"
status=
while [ -z "$status" ]; do
    sleep 15
    status=$(ssh -o BatchMode=yes -o ConnectTimeout=20 -o ServerAliveInterval=10 -o ServerAliveCountMax=3 "$host" "cat $remote.exit 2>/dev/null" || true)
done
ssh -o BatchMode=yes "$host" "cat $remote.out" || echo "note: could not read $host:$remote.out" >&2
[ "$status" = 0 ] || exit 1

local_dir=$HOME/.vizier/card-pipeline-workflow-evidence-$day/$short
mkdir -p "$local_dir"
scp -q "$host:vizier-card-pipeline-workflow-evidence-$day/$short/workflow.json" "$local_dir/workflow.json"
echo "$commit"
echo "$local_dir/workflow.json $(shasum -a 256 "$local_dir/workflow.json" | cut -c1-64)"
