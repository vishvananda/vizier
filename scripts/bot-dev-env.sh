#!/usr/bin/env bash
# Source this for the local search-work loop: incremental compilation, so a
# one-file edit rebuilds vizier-magic in seconds, and a build parallelism that
# leaves cores for a bench or a sweep. CI keeps the profiles' own settings.
#
#   source scripts/bot-dev-env.sh
export CARGO_INCREMENTAL=1
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
echo "bot dev env: CARGO_INCREMENTAL=1 CARGO_BUILD_JOBS=$CARGO_BUILD_JOBS"
