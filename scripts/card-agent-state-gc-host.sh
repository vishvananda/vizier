#!/bin/bash
# Hourly state collection for the card pipeline's staging host (vizier-state-gc.timer runs ~/.vizier/state-gc.sh,
# which runs this from the driver's runtime checkout).
#
# Two passes, each with its own report at <state>/gc/last-report.json:
# 1. the staging state directory, the /mnt/vizier worktree volume, /tmp and the TMPDIR roots the pipeline's
#    units set, and the runtime checkouts (in HOME and /mnt/vizier/runtimes) no unit, configuration or process
#    pins;
# 2. the worker state root on the volume (alpha's own editor and reviewer attempts and its integrator worker's
#    batches), which no pass collected after the 2026-10-05 migration made alpha the staging host.
# STATE_GC_DRY_RUN=1 plans both passes without removing anything.
set -u

STATE=${STATE_GC_STATE:-/home/vishvananda/vizier-optimistic-state-20260911-CvOziJ}
WORKER_STATE=${STATE_GC_WORKER_STATE:-/mnt/vizier/state}
DATABASE="$STATE/staging.sqlite"
HOME_DIR=${STATE_GC_HOME:-/home/vishvananda}
RUNTIME_REPO=${STATE_GC_RUNTIME_REPO:-$HOME_DIR/vizier-luna-card-workers}
SCRIPT=scripts/card-agent-state-gc.py
# Names that must survive every run: live or unpushed operator worktrees on the volume, and runtime checkouts
# pinned only on the Mac (its unloaded staging-integrator-astra and staging-reviewer plists name ead64e6a9), which
# no unit or configuration here names. STATE_GC_KEEP replaces the whole list.
KEEP=(${STATE_GC_KEEP:-landing-20260926b unpayable-costs-20260925 vizier-card-pipeline-runtime-ead64e6a9})

cd "$(dirname "$0")/.." || exit 2
keep_args=()
for name in "${KEEP[@]}"; do keep_args+=(--keep "$name"); done
apply=(--apply)
suffix=""
if [ "${STATE_GC_DRY_RUN:-0}" = 1 ]; then apply=(); suffix=.dry; fi

status=0
mkdir -p "$STATE/gc"
nice -n 15 /usr/bin/python3 "$SCRIPT" "$STATE" \
  --database "$DATABASE" \
  --volume-worktrees /mnt/vizier \
  --tmp /tmp \
  --tmp-from-units "$HOME_DIR/.config/systemd/user" \
  --runtimes "$HOME_DIR" --runtime-root /mnt/vizier/runtimes --runtime-repo "$RUNTIME_REPO" \
  "${keep_args[@]}" "${apply[@]}" > "$STATE/gc/last-run$suffix.json" || status=$?
echo "state-gc: staging state exit $status"

if [ -d "$WORKER_STATE/integrator" ]; then
  mkdir -p "$WORKER_STATE/gc"
  worker_status=0
  nice -n 15 /usr/bin/python3 "$SCRIPT" "$WORKER_STATE" \
    --database "$DATABASE" \
    "${keep_args[@]}" "${apply[@]}" > "$WORKER_STATE/gc/last-run$suffix.json" || worker_status=$?
  echo "state-gc: worker state exit $worker_status"
  [ "$worker_status" -gt "$status" ] && status=$worker_status
fi
exit $status
