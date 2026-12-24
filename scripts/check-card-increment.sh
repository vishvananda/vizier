#!/usr/bin/env bash
set -euo pipefail

repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
framework=false
systemic=false
candidate_only=false
set_code=
promotion_specs=()
required_case_ids=()
additional_pending_set_cases=()
shared_derived_root=
source_checks_passed=
print_pending=false
gate_started_epoch=$(date +%s)

while [[ $# != 0 ]]; do
  case $1 in
    --repository-root)
      if [[ $# -lt 2 || ! -d $2 ]]; then
        echo "--repository-root requires an existing candidate directory" >&2
        exit 2
      fi
      repository_root=$(cd "$2" && pwd)
      shift 2
      ;;
    --framework)
      framework=true
      shift
      ;;
    --systemic)
      systemic=true
      shift
      ;;
    --candidate-only)
      candidate_only=true
      shift
      ;;
    --set-code)
      if [[ $# -lt 2 ]]; then
        echo "--set-code requires a value" >&2
        exit 2
      fi
      set_code=$(printf '%s' "$2" | tr '[:lower:]' '[:upper:]')
      shift 2
      ;;
    --promote)
      if [[ $# -lt 2 || $2 != *=* ]]; then
        echo "--promote requires ORACLE_ID=CASE_ID[,CASE_ID...]" >&2
        exit 2
      fi
      promotion_specs+=("$2")
      shift 2
      ;;
    --case)
      if [[ $# -lt 2 || -z $2 || $2 == -* ]]; then
        echo "--case requires an exact CASE_ID" >&2
        exit 2
      fi
      required_case_ids+=("$2")
      shift 2
      ;;
    --pending-set-case)
      if [[ $# -lt 2 || $2 != set.[A-Z0-9][A-Z0-9][A-Z0-9].* ]]; then
        echo "--pending-set-case requires an exact set.SET.case_id" >&2
        exit 2
      fi
      additional_pending_set_cases+=("$2")
      shift 2
      ;;
    --derived-root)
      if [[ $# -lt 2 || ! -d $2 ]]; then
        echo "--derived-root requires an existing prepared corpus directory" >&2
        exit 2
      fi
      shared_derived_root=$(cd "$2" && pwd)
      shift 2
      ;;
    --source-checks-passed)
      if [[ $# -lt 2 || ! $2 =~ ^[0-9a-f]{64}$ ]]; then
        echo "--source-checks-passed requires the SHA-256 of the checked pending set cases" >&2
        exit 2
      fi
      source_checks_passed=$2
      shift 2
      ;;
    --print-pending)
      print_pending=true
      shift
      ;;
    --)
      shift
      break
      ;;
    -*)
      echo "usage: scripts/check-card-increment.sh --set-code SET [--repository-root DIR] [--framework] [--systemic] [--candidate-only] [--promote ORACLE_ID=CASE_ID[,CASE_ID...]] [--case CASE_ID] [--pending-set-case CASE_ID] [--derived-root DIR [--source-checks-passed SHA256]] [--print-pending] [CASE_FILTER...]" >&2
      exit 2
      ;;
    *)
      break
      ;;
  esac
done
if [[ ! $set_code =~ ^[A-Z0-9]{3}$ || ( $# == 0 && ${#promotion_specs[@]} == 0 && ${#required_case_ids[@]} == 0 ) ]]; then
  echo "usage: scripts/check-card-increment.sh --set-code SET [--repository-root DIR] [--framework] [--systemic] [--candidate-only] [--promote ORACLE_ID=CASE_ID[,CASE_ID...]] [--case CASE_ID] [--pending-set-case CASE_ID] [--derived-root DIR [--source-checks-passed SHA256]] [--print-pending] [CASE_FILTER...]" >&2
  exit 2
fi
# The runner's per-case timeout is a liveness guard, not a performance budget
# (the CPU budget is the runner's own). Its 30 s default parked conversion
# packets at load 90 to 120 on alpha on 2026-10-17, so the editor's increment
# path runs each case with VIZIER_CARD_CASE_TIMEOUT_SECONDS, 180 by default;
# card-agent-tools.py check and case-run read the same variable and default.
case_timeout_seconds=${VIZIER_CARD_CASE_TIMEOUT_SECONDS:-180}
if [[ ! $case_timeout_seconds =~ ^[1-9][0-9]*$ || $case_timeout_seconds -gt 7200 ]]; then
  echo "VIZIER_CARD_CASE_TIMEOUT_SECONDS must be from 1 through 7200" >&2
  exit 2
fi

cd "$repository_root"
cargo_target_dir=${CARGO_TARGET_DIR:-$repository_root/target}
adapter="$cargo_target_dir/debug/vizier-compliance-adapter"
case_filters=("$@")
promotion_case_ids=()
pending_set_cases=()
if [[ ${#additional_pending_set_cases[@]} != 0 ]]; then
  pending_set_cases=("${additional_pending_set_cases[@]}")
fi
promoted_set_cases=()
if [[ ${#promotion_specs[@]} != 0 ]]; then
  for promotion_spec in "${promotion_specs[@]}"; do
    encoded_cases=${promotion_spec#*=}
    IFS=, read -r -a promotion_cases <<<"$encoded_cases"
    promotion_case_ids+=("${promotion_cases[@]}")
    for promotion_case in "${promotion_cases[@]}"; do
      if [[ $promotion_case == "set.$set_code."* ]]; then
        promoted_set_cases+=("$promotion_case")
      fi
    done
  done
fi
# A promoted case is pending only until a support record cites it. A packet
# union replays promotion on a merged tree whose records already cite it, and
# the index generator refuses a cited case it was told to leave out.
if [[ ${#promoted_set_cases[@]} != 0 ]]; then
  uncited=$(python3 - "$repository_root" "$set_code" "${promoted_set_cases[@]}" <<'PY'
import sys
from pathlib import Path

root, set_code, cases = Path(sys.argv[1]), sys.argv[2], sys.argv[3:]
sys.path.insert(0, str(root / "scripts"))
import card_support

cited = {case for record in card_support.load_records(root=root / "fixtures/card-support" / set_code / "cards")
         for case in record["set_cases"]}
for case in dict.fromkeys(cases):
    if case not in cited:
        print(case)
PY
  )
  while IFS= read -r promoted_case; do
    if [[ -n $promoted_case ]]; then
      pending_set_cases+=("$promoted_case")
    fi
  done <<<"$uncited"
fi

derived_root=$(python3 "$repository_root/scripts/prepare-compliance-corpus.py" --print-output-root)
if [[ $print_pending == true ]]; then
  # A packet union asks each run for the pending cases it will declare, so it
  # can prepare and check one corpus view per distinct list before its runs.
  if [[ ${#pending_set_cases[@]} != 0 ]]; then
    printf '%s\n' "${pending_set_cases[@]}"
  fi
  exit 0
fi
# A packet union runs formatting, the scope classification, the corpus
# preparation and check and the architecture check once for the clean source
# and each distinct pending list, then runs its groups concurrently against
# that prepared, read-only corpus view. A run whose own pending cases hash to
# anything else refuses instead of trusting a check made for another list.
if [[ -n $source_checks_passed ]]; then
  if [[ -z $shared_derived_root || $candidate_only != true || $systemic == true || $framework == true ]]; then
    echo "--source-checks-passed requires --derived-root and --candidate-only, without --systemic or --framework" >&2
    exit 2
  fi
  pending_digest=$(python3 -c '
import hashlib, sys
print(hashlib.sha256("".join(case + "\n" for case in sorted(set(sys.argv[1:]))).encode()).hexdigest())
' ${pending_set_cases[@]+"${pending_set_cases[@]}"})
  if [[ $pending_digest != "$source_checks_passed" ]]; then
    echo "the source checks passed for other pending set cases than this run declares" >&2
    exit 2
  fi
  derived_root=$shared_derived_root
elif [[ -n $shared_derived_root ]]; then
  derived_root=$shared_derived_root
fi
compliance_command=(python3 "$repository_root/compliance/run.py" --root "$derived_root/compliance")
if [[ ${#pending_set_cases[@]} != 0 ]]; then
  for pending_set_case in "${pending_set_cases[@]}"; do
    compliance_command+=(--pending-set-case "$pending_set_case")
  done
fi

if [[ $systemic == true ]]; then
  echo "Systemic increment requested by --systemic"
elif [[ -n $source_checks_passed ]]; then
  echo "Card-local increment: the packet union classified this clean source"
elif scope=$(python3 "$repository_root/scripts/classify-unlimited-increment.py"); then
  systemic=true
  echo "$scope"
else
  scope_status=$?
  if [[ $scope_status != 1 ]]; then
    exit "$scope_status"
  fi
fi
if [[ $systemic == true && ${#promotion_specs[@]} != 0 ]]; then
  echo "Systemic promotion needs a coordinated publication boundary; no shards were changed." >&2
  echo "First validate the foundation with --pending-set-case and no --promote." >&2
  echo "For an incompatible IR boundary, use the candidate architecture gate and passed-report promotion." >&2
  echo "Then refresh publication and run the systemic/full gates without --promote." >&2
  echo "See design/rules-development-process.md, section 6." >&2
  exit 2
fi
if [[ -z $source_checks_passed ]]; then
  python3 "$repository_root/scripts/check-build-cache.py"
fi
if [[ $systemic == false && -z $source_checks_passed ]]; then
  python3 "$repository_root/scripts/classify-unlimited-increment.py" \
    --check-worker-output
fi
if [[ $candidate_only == true && $systemic == true ]]; then
  echo "--candidate-only accepts card-local increments only" >&2
  exit 2
fi

prepare_command=(python3 "$repository_root/scripts/prepare-compliance-corpus.py" --output-root "$derived_root")
if [[ ${#pending_set_cases[@]} != 0 ]]; then
  for pending_set_case in "${pending_set_cases[@]}"; do
    prepare_command+=(--pending-set-case "$pending_set_case")
  done
fi
if [[ -z $source_checks_passed ]]; then
  "${prepare_command[@]}" >/dev/null
  cargo fmt --manifest-path "$repository_root/Cargo.toml" --all -- --check
  "${compliance_command[@]}" check
  architecture_command=(python3 "$repository_root/scripts/check-card-scale-architecture.py" check)
  if [[ $candidate_only == true ]]; then
    # The integration writer refreshes the generated census at publication.
    # All architecture growth and malformed-census failures remain strict.
    architecture_command+=(--defer-middle-tier-refresh)
  fi
  "${architecture_command[@]}"
fi
if [[ $candidate_only == false ]]; then
  cargo check --locked --manifest-path "$repository_root/Cargo.toml" \
    -p vizier-structure
fi

packages=(
  -p vizier-content-magic
  -p vizier-content-magic-compiler
  -p vizier-compliance
)
test_packages=(
  -p vizier-content-magic
  -p vizier-content-magic-compiler
  -p vizier-compliance
)
if [[ $systemic == true ]]; then
  packages+=(
    -p vizier-magic
    -p vizier-magic-wire
    -p vizier-client-core
    -p vizier-client-protocol
    -p vizier-protocol
  )
fi
if [[ $candidate_only == false ]]; then
  CARGO_TARGET_DIR="$repository_root/target/verify-checks" \
    cargo clippy --locked --manifest-path "$repository_root/Cargo.toml" \
    "${packages[@]}" --all-targets --all-features -- -D warnings
  cargo test --locked --manifest-path "$repository_root/Cargo.toml" \
    "${test_packages[@]}" --all-features --lib
fi
if [[ $systemic == true ]]; then
  cargo test --locked --manifest-path "$repository_root/Cargo.toml" \
    -p vizier-magic -p vizier-magic-wire -p vizier-client-core \
    -p vizier-client-protocol -p vizier-protocol \
    --all-features --lib
fi
cargo build --locked --manifest-path "$repository_root/Cargo.toml" \
  -p vizier-compliance --features oracle-grammar --bin vizier-compliance-adapter

passed_cases=()
selection_arguments=()
if [[ ${#promotion_case_ids[@]} != 0 ]]; then
  for promotion_case in "${promotion_case_ids[@]}"; do
    selection_arguments+=(--case "$promotion_case")
  done
fi
if [[ ${#required_case_ids[@]} != 0 ]]; then
  for required_case in "${required_case_ids[@]}"; do
    selection_arguments+=(--case "$required_case")
  done
fi
if [[ ${#case_filters[@]} != 0 ]]; then
  for case_filter in "${case_filters[@]}"; do
    selection_arguments+=(--filter "$case_filter")
  done
fi
selected_cases=$("${compliance_command[@]}" select all "${selection_arguments[@]}")
while IFS= read -r selected_case; do
  passed_cases+=("$selected_case")
done <<<"$selected_cases"

timing_directory=$(mktemp -d)
timing_report="$timing_directory/focused-evidence.json"
oracle_pack="$timing_directory/oracle-base"
cleanup_timing_directory() {
  rm -rf "$timing_report" "$oracle_pack"
  rmdir "$timing_directory"
}
trap cleanup_timing_directory EXIT
# The pack is a release directory; a checkout from before the switch has one artifact.
published_pack="$repository_root/fixtures/cardpacks/supported-playtest"
[[ -d $published_pack ]] || published_pack="$published_pack.vzc"
cp -R "$published_pack" "$oracle_pack"
"$adapter" --oracle-pack "$oracle_pack" check-published-pack
evidence_case_arguments=()
for passed_case in "${passed_cases[@]}"; do
  evidence_case_arguments+=(--case "$passed_case")
done
# Four adapters share the cases; each case still runs alone on its own process clock.
"${compliance_command[@]}" test all \
  --adapter "$adapter" --adapter-arg=--oracle-pack --adapter-arg="$oracle_pack" \
  --transport batch --jobs 4 \
  --timeout "$case_timeout_seconds" \
  "${evidence_case_arguments[@]}" --json-report "$timing_report"

if [[ ${#promotion_specs[@]} != 0 ]]; then
  python3 - "$timing_report" "$repository_root" "$set_code" \
    "${promotion_specs[@]}" <<'PY'
import json
from pathlib import Path
import sys

report_path = Path(sys.argv[1])
root = Path(sys.argv[2])
set_code = sys.argv[3]
elapsed_by_case = {
    case["id"]: case["elapsed_seconds"]
    for case in json.loads(report_path.read_text(encoding="utf-8"))["cases"]
}
print("Focused evidence timings:")
for specification in sys.argv[4:]:
    oracle_id, encoded_cases = specification.split("=", 1)
    case_ids = encoded_cases.split(",")
    elapsed = sum(elapsed_by_case[case_id] for case_id in case_ids)
    support_path = (
        root
        / "fixtures"
        / "card-support"
        / set_code
        / "cards"
        / oracle_id[:2]
        / f"{oracle_id}.json"
    )
    support = json.loads(support_path.read_text(encoding="utf-8"))
    print(f"  {support['name']}: {elapsed:.3f}s")
PY
fi

if [[ $framework == true ]]; then
  framework_command=("$repository_root/scripts/run-conformance.sh" framework)
  if [[ ${#pending_set_cases[@]} != 0 ]]; then
    for pending_set_case in "${pending_set_cases[@]}"; do
      framework_command+=(--pending-set-case "$pending_set_case")
    done
  fi
  "${framework_command[@]}"
fi

if [[ ${#promotion_specs[@]} != 0 ]]; then
  promotion_command=(
    python3 "$repository_root/scripts/card_promotion.py"
    --set-code "$set_code"
  )
  for passed_case in "${passed_cases[@]}"; do
    promotion_command+=(--passed-case "$passed_case")
  done
  promoted_oracle_ids=()
  for promotion_spec in "${promotion_specs[@]}"; do
    promotion_command+=(--promote "$promotion_spec")
    promoted_oracle_ids+=("${promotion_spec%%=*}")
  done
  "${promotion_command[@]}"
  # The set's published pack selects the supported membership, which lists a
  # newly verified card only once publication writes it. Refresh and check the
  # promoted cards' evidence from the verified records, as a packet's
  # implementation check does; selecting by membership dropped their rows.
  "$repository_root/scripts/check-card-agent-cardpack.sh" \
    "$set_code" "${promoted_oracle_ids[@]}"
fi

if [[ $systemic == true ]]; then
  publication_command=(
    "$repository_root/scripts/update-publication-artifacts.sh"
    --check
  )
  if [[ ${#pending_set_cases[@]} != 0 ]]; then
    for pending_set_case in "${pending_set_cases[@]}"; do
      publication_command+=(--pending-set-case "$pending_set_case")
    done
  fi
  "${publication_command[@]}"
  echo "Systemic increment requires scripts/verify.sh before publication"
else
  "$repository_root/scripts/update-vertical-slice.sh" --check
  # A promotion's rows are ahead of the membership until publication, so the
  # published pack is compared only when nothing was promoted.
  if [[ ${#promotion_specs[@]} == 0 ]]; then
    "$repository_root/scripts/update-card-set-playtest.sh" \
      --check "$set_code"
  fi
fi
git -C "$repository_root" diff --check HEAD
gate_elapsed_seconds=$(($(date +%s) - gate_started_epoch))
echo "$set_code focused increment gate passed in ${gate_elapsed_seconds}s"
