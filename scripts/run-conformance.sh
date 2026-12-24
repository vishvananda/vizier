#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
manifest="$repo_root/Cargo.toml"
lane="${1:-fast}"
if [[ $# != 0 ]]; then
  shift
fi
pending_set_case_arguments=()
oracle_identity_arguments=()
job_arguments=()
player_view=false
oracle_pack=
usage() {
  printf 'usage: %s [fast|fast-prebuilt|fast-optimized-prebuilt|framework|scheduled] [--player-view] [--oracle-ids] [--jobs N] [--oracle-pack PACK] [--pending-set-case CASE_ID]...\n' "$0" >&2
}
while [[ $# != 0 ]]; do
  case $1 in
    --player-view)
      player_view=true
      shift
      ;;
    --oracle-ids)
      oracle_identity_arguments=(--oracle-ids)
      shift
      ;;
    --jobs)
      if [[ $# -lt 2 || ! ${2:-} =~ ^[1-9][0-9]*$ || -n ${job_arguments[0]:-} ]]; then
        echo '--jobs requires one positive worker count' >&2
        exit 2
      fi
      job_arguments=(--jobs "$2")
      shift 2
      ;;
    --oracle-pack)
      if [[ $# -lt 2 || -z ${2:-} || $2 == --* || -n "$oracle_pack" ]]; then
        echo '--oracle-pack requires one published cardpack path' >&2
        exit 2
      fi
      oracle_pack=$2
      shift 2
      ;;
    --pending-set-case)
      if [[ $# -lt 2 ]]; then
        echo "--pending-set-case requires an exact set.SET.case_id" >&2
        exit 2
      fi
      pending_set_case_arguments+=(--pending-set-case "$2")
      shift 2
      ;;
    *)
      usage
      exit 2
      ;;
  esac
done
if [[ "$lane" == framework ]]; then
  if [[ "$player_view" == true ]]; then
    echo '--player-view requires the native production adapter, not the example framework adapter' >&2
    exit 2
  fi
  if [[ -n "$oracle_pack" ]]; then
    echo '--oracle-pack requires the native production adapter' >&2
    exit 2
  fi
else
  # The pack is a release directory; a checkout from before the switch has one artifact.
  published_pack="$repo_root/fixtures/cardpacks/supported-playtest"
  [[ -d $published_pack ]] || published_pack="$published_pack.vzc"
  oracle_pack=${oracle_pack:-"$published_pack"}
  if [[ ! -f $oracle_pack && ! -d $oracle_pack ]]; then
    printf 'Published Oracle pack is neither a file nor a directory: %s\n' "$oracle_pack" >&2
    exit 2
  fi
fi
# Keep this corpus alive and private until its last consumer exits. A shared
# worktree path can be removed by another preparation while tests still read it.
corpus_parent="$repo_root/target/conformance-corpus"
mkdir -p "$corpus_parent"
derived_root=$(mktemp -d "$corpus_parent/run.XXXXXXXX")
cleanup_corpus() {
  rm -rf -- "$derived_root"
}
trap cleanup_corpus EXIT
prepare_command=(python3 "$repo_root/scripts/prepare-compliance-corpus.py" --output-root "$derived_root")
if [[ ${#pending_set_case_arguments[@]} != 0 ]]; then
  prepare_command+=("${pending_set_case_arguments[@]}")
fi
adapter="$repo_root/target/release/vizier-compliance-adapter"
fast_adapter="$repo_root/target/fast/vizier-compliance-adapter"
adapter_arguments=()

run_compliance() {
  local command=(python3 "$repo_root/compliance/run.py" --root "$derived_root/compliance")
  if [[ ${#pending_set_case_arguments[@]} != 0 ]]; then
    command+=("${pending_set_case_arguments[@]}")
  fi
  command+=("$@")
  "${command[@]}"
}

ensure_adapter() {
  cargo build --locked --release --manifest-path "$manifest" \
    -p vizier-compliance --features oracle-grammar --bin vizier-compliance-adapter
}

# A loaded host inflates every case's process CPU (2026-10-18: about threefold
# at load 85 on alpha's 88 cores), so the cases this run measured over their
# budget run again through the same command, corpus and prepared base at one
# job, and each keeps its lowest measurement; the gate refuses a case only when
# every measurement is over (scripts/compliance_budget_remeasure.py).
remeasure_over_budget() {
  local selected_adapter=$1 measured_from=$2
  local command=(python3 "$repo_root/compliance/run.py" --root "$derived_root/compliance")
  if [[ ${#pending_set_case_arguments[@]} != 0 ]]; then
    command+=("${pending_set_case_arguments[@]}")
  fi
  command+=(test all --adapter "$selected_adapter" "${adapter_arguments[@]}" --transport batch)
  if [[ -n ${oracle_identity_arguments[0]:-} ]]; then
    command+=("${oracle_identity_arguments[@]}")
  fi
  if [[ "$player_view" == true ]]; then
    command+=(--also-player-view-report "$derived_root/remeasure-player-view.json")
  fi
  python3 "$repo_root/scripts/compliance_budget_remeasure.py" \
    --measurements "$VIZIER_TIMING_FILE" --from-line "$measured_from" -- "${command[@]}"
}

run_prebuilt() {
  local selected_adapter=$1
  local preparation=("${prepare_command[@]}")
  # Initialize a newly linked adapter once before starting the worker pool.
  # This also verifies that the production binary exposes its capabilities.
  "$selected_adapter" capabilities >/dev/null
  # Pin the exact bytes for every worker and re-measurement in this run.
  local published_base="$derived_root/oracle-base.vzc"
  if [[ -d $oracle_pack ]]; then published_base="$derived_root/oracle-base"; fi
  cp -R -- "$oracle_pack" "$published_base"
  "$selected_adapter" --oracle-pack "$published_base" check-published-pack
  adapter_arguments=(--adapter-arg=--oracle-pack --adapter-arg="$published_base")
  mkdir -p "$repo_root/target/verify"
  local recipient_arguments=()
  if [[ "$player_view" == true ]]; then
    # Validate and parse the corpus once. Both independent boundaries retain
    # every selected case, including recipient-rejected illegal actions.
    recipient_arguments=(--also-player-view-report "$repo_root/target/verify/conformance-player-view.json")
  fi
  # The measurements earlier stages left; the re-measure reads only this run's.
  local measured_from=0
  if [[ -n ${VIZIER_TIMING_FILE:-} && -f $VIZIER_TIMING_FILE ]]; then
    measured_from=$(( $(wc -l < "$VIZIER_TIMING_FILE") ))
  fi
  local status=0
  "${preparation[@]}" --run test all \
    --adapter "$selected_adapter" "${adapter_arguments[@]}" \
    --transport batch ${job_arguments[@]+"${job_arguments[@]}"} --json-report "$repo_root/target/verify/conformance-native.json" \
    ${recipient_arguments[@]+"${recipient_arguments[@]}"} \
    ${oracle_identity_arguments[@]+"${oracle_identity_arguments[@]}"} || status=$?
  # Exit 1 is a failing case; any other failure measured nothing worth repeating.
  if [[ -n ${VIZIER_TIMING_FILE:-} && ( $status == 0 || $status == 1 ) ]]; then
    local remeasured=0
    remeasure_over_budget "$selected_adapter" "$measured_from" || remeasured=$?
    if [[ $status == 0 ]]; then
      status=$remeasured
    fi
  fi
  return "$status"
}

run_fast() {
  ensure_adapter
  run_prebuilt "$adapter"
}

run_framework() {
  "${prepare_command[@]}"
  if [[ ${#oracle_identity_arguments[@]} != 0 ]]; then
    run_compliance check "${oracle_identity_arguments[@]}"
  else
    run_compliance check --oracle-baseline "$repo_root/compliance/catalog/oracle-legacy.json"
  fi
  PYTHONWARNINGS=error::ResourceWarning \
    run_compliance self-test
  run_compliance test portability \
    --adapter python3 --adapter-arg "$repo_root/compliance/example_adapter.py" \
    --transport single ${job_arguments[@]+"${job_arguments[@]}"} ${oracle_identity_arguments[@]+"${oracle_identity_arguments[@]}"}
  run_compliance test portability \
    --adapter python3 --adapter-arg "$repo_root/compliance/example_adapter.py" \
    --transport batch ${job_arguments[@]+"${job_arguments[@]}"} ${oracle_identity_arguments[@]+"${oracle_identity_arguments[@]}"}
}

case "$lane" in
  fast)
    run_fast
    ;;
  fast-prebuilt)
    run_prebuilt "$adapter"
    ;;
  fast-optimized-prebuilt)
    run_prebuilt "$fast_adapter"
    ;;
  framework)
    run_framework
    ;;
  scheduled)
    run_fast
    run_compliance test all \
      --adapter "$adapter" "${adapter_arguments[@]}" \
      --transport single ${job_arguments[@]+"${job_arguments[@]}"} ${oracle_identity_arguments[@]+"${oracle_identity_arguments[@]}"}
    time cargo test --locked --manifest-path "$manifest" --release \
      -p vizier-core --test deterministic_properties -- --nocapture
    cargo build --locked --manifest-path "$manifest" --release \
      -p vizier-magic --features performance-harness --bin runtime_perf
    python3 "$repo_root/scripts/runtime_performance.py" \
      --binary "$repo_root/target/release/runtime_perf" \
      --output "$repo_root/target/verify/reference-performance.json" \
      --quick \
      --enforce-budgets \
      --workload o2
    "$repo_root/scripts/check-client-transcript.sh"
    "$repo_root/scripts/build-client-wasm.sh"
    node "$repo_root/scripts/test-client-wasm.mjs"
    ;;
  *)
    usage
    exit 2
    ;;
esac
