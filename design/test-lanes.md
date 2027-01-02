# Verification Lanes

Status: normative

## Required

Run `scripts/verify.sh` before publishing or merging a general change batch. It owns all
repository policy, Rust, compliance, client WASM, replay and projection checks
required for a pull request. Ordinary card-support commits
may use the focused gate in
[Rules Development Process](rules-development-process.md#6-use-the-card-iteration-gates);
batch validation remains mandatory at its boundary and for every systemic
change listed there. The isolated optimization runtime adds
`scripts/verify.sh --scope card --base TARGET` for card integration under the
[conditional selection contract](card-build-validation-optimization.md#conditional-validation-selection). It retains all
native and required analysis tests, adds affected consumer checks, and expands
to full validation for foundation core, host/wire/Protobuf interfaces,
platform-specific source, build, tooling, other consumer and unknown inputs. Its publisher verifies the
target independently. Enable it in production only after completing the rollout
evidence required by the optimization plan.

Run release validation in a clean, dedicated checkout. See
[isolated build and test worktrees](#isolated-build-and-test-worktrees).

Use `scripts/verify.sh --fast` at intermediate commit and push boundaries for
non-systemic shared work. It runs the same repository checks, canonical Rust
tests, compliance corpus and client WASM ABI checks through the
optimization-level-1 development compliance adapter, omitting only the release
adapter build. The default production-integration lane runs that corpus through
the release adapter and remains mandatory for systemic changes. Conditional card integration has its own publication contract
and optimized native adapter. CI and `--reference-budgets` reject
`--fast`.

The primary lane allows 3,600 cumulative seconds for actual test execution on a
local cold or source-edited run, including when other work shares the host.
Compilation, linting, typechecking, artifact preparation, and other checks are
measured and reported but do not consume this
hard limit. Rust tests, the release compliance adapter, and the client
transcript generator are built in explicit preparation stages before their
execution stages. Use `scripts/verify.sh --warm` for an unchanged-worktree
repeat with a 60-second test-execution limit. Public GitHub Actions runs the
full correctness gate with `--hosted-ci` and the cold execution budget. Its
workflow runs the gate in the independent parts of `scripts/hosted_parts.py`,
one job for each `--part`. A stage that belongs to no part is refused. On the
pinned reference runner, use `--reference-budgets` to enforce its 120-second
test-execution limit, each stage-group budget, and the serial release
transition probe. That probe enforces the reducer p95/p99,
ordinary-query p95, and replay-throughput targets from `spec.md`. All profiles
enforce a 300-second primary Rust-test ceiling and the one-second native
end-to-end limit. `verify.py` forwards the selected profile through
`VIZIER_REFERENCE_BUDGETS`. Keep two seconds as a Rust unit-test optimization target;
the report lists overruns as `test_budget_advisories`, without rejecting otherwise
passing cards. The owner expanded this headroom on 2026-09-12 so shared-host
timing failures stop consuming card integration runs. Local runs report reference-runner group overruns
without failing when the test-execution and per-test limits pass.

The owner increased the local aggregate limit from 180 to 600 seconds, then
to 3,600 seconds on 2026-09-12 to unblock integration while deferring optimization.
The same follow-up increased primary Rust limits from 10 to 300 seconds. The local limit accounts
for the expanded required suite and shared-host contention; its measurement and
headroom are recorded in the
[test performance plan](test-performance/plan.md#local-suite-growth-budget).
It is a fixed aggregate ceiling, not a per-card allowance or a change to the
pinned reference or product-performance contracts.

The [required analysis lane](required-analysis-test-lane.md) owns the exact
long reconstruction, root-audit and recipient-boundary tests declared in
`policy/required-analysis-tests.json`. It has a separate 600-second execution
allowance and 300-second per-test ceiling. The full gate always runs both
required lanes from the same compiled manifest; neither can supply missing
coverage for the other. All assertions, inputs, samples and canonical test
identifiers are retained. Compilation is shared preparation. The report records
primary time, analysis time and their sum; analysis time is not charged to the
primary local/warm/reference allowances. This is required correctness work,
not an optional scheduled sweep or the workflow suite.

After the shared compile-only stage, the analysis command is:

```sh
python3 scripts/run-rust-tests.py --run-only target/verify/rust-test-binaries.json \
  --lane analysis --report target/verify/analysis-report.json
```

Its source-bound report rejects missing, duplicate, ignored or canceled tests.
The primary command uses `--lane primary`. A standalone runner without
`--lane` uses `--lane backend` and executes primary and required analysis once.
The [separate bot lane](bot-test-lane.md), authorized on 30 September, owns
search policy, planning, transposition, MCTS and bot-learning tests. Its exact
committed inventory is `separate_lanes.bot` in `policy/required-tests.json`.
The canonical selection check verifies all three partitions against the full
inventory; the backend gate requires primary and analysis, while the bot lane
runs independently. `--lane all` explicitly executes all three. Compilation
remains shared preparation. `--report-only` lane reports are diagnostic and
cannot supply acceptance.

The release probe uses its own `reference-performance` group. Its build is
preparation and does not consume the 120-second test-execution limit or the
existing Rust-test group budget. Running the already-built probe does consume
the test-execution limit; its assertions are the performance budget.

CI selects against its independently supplied event base, falling back to full
validation when that base cannot be used. On a cache miss, it runs the selected
correctness lane in reporting
mode to provision and measure the cache, then runs the enforced lane against
those artifacts. A cache hit goes straight to the enforced lane. CI stores the
provisioning and enforced reports as separate artifacts.

`target/verify/report.json` contains the fast-correctness or
production-integration lane, stage commands, owners, preparation versus
test-execution classification, wall and CPU time, cumulative test-execution
time, environment data, test selection, and the slowest stages and tests.
`scripts/verify.py --list` prints the command inventory. Use
`scripts/verify.sh --report-only` to collect the same report without enforcing
time budgets. Correctness failures still fail reporting mode, and its result
does not replace the enforced gate. There is no numeric budget-override option;
use the default, `--warm`, or `--reference-budgets` profile as appropriate.

Rust formatting uses `scripts/check-rust-format.py`: Cargo supplies the same
local package and path-dependency roots as `cargo fmt --all`, including build
scripts, examples and integration tests. Four formatter processes handle
edition-homogeneous groups and retain module recursion. `--list` exposes the
inventory; `--jobs 1` checks it serially. Formatting remains a repository check
outside the test-execution timer.

The Rust topology fingerprints one stable all-feature test selection
across the two backend lanes and the independent bot lane, executes each
non-ignored test once in its owner, and leaves three long game sweeps to the
scheduled lane. The runner groups at most 32 exact test names from one binary
per process, with serial tests inside each. Hosts with up to eight logical CPUs
retain at most four concurrent processes; larger hosts use half their logical
CPUs, capped at six. `VIZIER_RUST_TEST_JOBS` overrides that bound for diagnosis
or a busy development host. It measures each
test between the stable harness's flushed start and result markers. Process
startup stays in stage wall time; the 300-second test ceiling excludes it.
The runner rejects missing, duplicate or unexpected results, inconsistent
summaries and process exits, and bounds output and per-test stalls. Retain
`scripts/run-rust-tests.py --run-only MANIFEST --process-mode isolated` for
process-isolation diagnostics and matched comparisons. Separate compile-only
checks cover the minimal protocol feature
set. The production compliance adapter executes the deduplicated corpus through
persistent batch workers. The client WASM ABI stage builds the client package
under `target/` and runs its ABI checks against that build. Vizier commits no
browser package; the hosted service builds its own from a pinned commit.

The Python engine lane excludes tests of the test infrastructure itself.
Build-cache health/cleanup, Python and Rust runners, runtime measurement parsing,
format inventory, Rust lane selection, the verifier and workflow-receipt tests
belong to `scripts/run-python-tests.py --lane workflow`. Changes to their scripts
or selection policy require a complete matching workflow receipt before executor
deployment; ordinary card and engine changes reuse it. The actual cache-health,
formatting, test-inventory and verifier checks still run at their required gates.
This changes ownership of their regression fixtures, not production checks.
Art, product and hosting tooling tests moved with the hosted service.

Compliance runner and grammar changes also require
`scripts/run-conformance.sh framework`. A path-filtered CI workflow runs this
command under Python 3.11 and 3.14 when the runner, grammar, schema vocabulary,
or compliance protocol changes. Routine engine and fixture changes do not run
the Python framework self-tests. The required corpus command still validates
the selected fixtures before it sends them to the compiled Rust adapter.
Each framework self-test targets two seconds. The reference runner enforces
that target. Public GitHub Actions and local runs use the six-second shared
host limit and report slower tests as optimization follow-ups.

## Isolated build and test worktrees

Create a dedicated checkout at the revision being validated:

```sh
git worktree add --detach ../vizier-verify REVISION
cd ../vizier-verify
scripts/verify.sh
```

Keep artifacts bound to the checked source and toolchain. If reusing a build
cache, use a cache setup that tracks file changes across checkouts. For an
exploratory sync, preserve fresh destination modification times on modified
source files so Cargo recompiles the changed bytes. Use a clean committed
checkout for release evidence.

## Scheduled

Run `scripts/run-conformance.sh scheduled` for exhaustive work that has a
bounded required counterpart. It includes the single-process-per-case adapter
check, the release deterministic-property sweep and the release transition budget
probe. Scheduled tests may increase sample
counts or scenario length. They may not own a rule, configuration, protocol
boundary, or integration invariant without a linked required replacement.

Before moving a test to this lane:

1. Add or identify the bounded required test that detects the same defect.
2. Give the scheduled test an `ignore` reason naming that owner.
3. Record the move and evidence in the active work tracker.
4. Update `policy/required-tests.json` when the canonical Rust selection
   changes.

## Diagnostic

Use a diagnostic command for one named investigation. Diagnostic output does
not replace required verification.

Build one immutable harness artifact, then profile the retained 120-card
transition workload with Darwin hardware and memory counters:

```sh
cargo build --release -p vizier-magic \
  --features runtime-profiling --bin runtime_perf
python3 scripts/runtime_performance.py --enforce-budgets
```

For conditional-mana additions before publication, P32 accepts a candidate
cardpack containing the usual supported pool and the three conditional land
sources:

```sh
python3 scripts/runtime_performance.py --workload p32 \
  --payment-cardpack target/performance/candidate.vzc \
  --query-samples 100 --replay-samples 1 --enforce-budgets
```

Prepare that artifact outside the measured process. The payment report records
its SHA-256 and whether the two 32-source conditional variants ran. Those
variants run automatically once the published pack contains their definitions.
An explicitly supplied pack missing any of the three sources fails closed.
The override applies only to P32, including its allocation mode; other workload
fixtures do not change. Use an uninstrumented `performance-harness` binary for
timing and a separate instrumented binary for counters and allocations.

Use `--workload l200-conditions` for permanent-set conditions on static
modifiers. The fixture combines four guarded global modifiers with 195
creatures and one land. It exercises both an absent match and a matching land
at the end of the live-object arena. The report includes condition queries,
candidate visits, and earlier-layer reads. It also measures a priority pass
and a viewer projection, with checked/production and replay comparisons.
`--enforce-budgets` applies the 5 ms p95 / 20 ms p99 command limits and the
10 ms p95 query limit to those operations. The bulk sweep alone cannot prove
command or query latency. Run allocation mode separately; it enforces a
4 MiB peak and zero teardown residue. The library test uses eight objects;
the release diagnostic retains the 200-object workload.

Combat membership, captured-object blocking restrictions, and temporary-absence
information use the `x` row. Its combat fixture has 64 combatants and 256 query
effects. It measures 32 blocking queries, removal of 32 changed-control blockers,
and phase-out of 32 blockers with retained information snapshots. The respective
p95 budgets are 10, 5, and 20 ms; the allocation run enforces a 4 MiB peak and
zero teardown residue. Checked and production reducers must agree for both
membership and phasing. Structural counters report combatants visited, removals,
captured-rule queries, and effects examined. Run timing and allocation modes
separately with `--workload x`; process RSS does not replace retained-heap data.

Resident WASM game-kernel profiling moved with the game kernel to the hosted
service.

The JSON report contains retired instructions, cycles, instructions per cycle,
maximum RSS, peak memory footprint, faults, structural counters, reducer
p95/p99, query p95, and replay throughput. Host metadata collection and
executable hashing happen after the measured process exits. The command fails
above the reducer latency, query, or replay limits in `spec.md`. Compare
repeated runs of the same binary before accepting an engine optimization.

Ordinary development and test builds omit debug information. Use the
`dev-debug` Cargo profile when LLDB needs full packed symbols. Required builds
disable split debug objects. Clippy and the minimal feature check use isolated
directories under `target/` so they cannot invalidate executable artifacts.
Build the native transcript example with `--workspace --all-features`, matching
the canonical test graph. A package-only build changes client-core's dependency
fingerprint and forces the next native test preparation to rebuild its clients.
The aligned example reuses the existing target directory.
