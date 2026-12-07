# Test Suite Performance

Status: implemented

## Local suite growth budget

The current timing contract is in [Verification Lanes](../test-lanes.md).
The original implementation targets and measurements below are retained as
history; preparation is now reported separately from test execution.

At main `4ea00b0e0`, the canonical Rust inventory contains 1,819 tests, compared
with 283 in this plan's initial diagnostic. The
[continuation publication receipts](../backend-staged-evaluation.md#final-verification-and-approved-sync)
record a stop at 120.08 seconds and successful separate completion of the
remaining stages. Summing only passing execution stages from the two reports
gives 140.74 seconds across all 32 reference stages, including the 11.44-second
reference-only probe. The local selection accounts for 129.30 seconds. This is
a reconstructed diagnostic total, not a passing uninterrupted gate or a paired
performance comparison.

The original approved local cold/source-edited default was 180 seconds of
cumulative test execution: about 51 seconds (39%) of headroom over that local
selection, and 39 seconds (28%) over the conservative all-stage total.

On 2026-09-12 the owner increased that default to 600 seconds to accommodate
separate concurrent work on the development host. The retained mainline gate
at `b709c6803` exhausted its former aggregate budget at 180.09 seconds under
concurrent host load. This allowance is a fixed shared-host ceiling, not a
performance improvement or a limit scaled with card or test count. The
unchanged-worktree warm limit remains 60 seconds; the pinned reference aggregate
remains 120 seconds. No assertion, required stage, or selected test is
removed. A fresh enforced full gate must establish acceptance of the combined
source under the new local limit.

Later that day, the owner explicitly deferred optimization and requested
dramatically longer timeouts after correct integration tests repeatedly caused
full reruns. The current local aggregate is 3,600 seconds, primary Rust tests
allow 300 seconds, and web unit tests and hooks allow 60 seconds. Rust and web
unit measurements retain a two-second advisory target. The runner's synthetic
deadline-reset test uses two three-second sleeps and a five-second per-test
deadline, retaining the proof that the combined duration may exceed one test's
deadline. Required analysis remains at 300 seconds per test and 600 seconds
aggregate; warm/reference, browser end-to-end and product-runtime budgets are
unchanged. These are operational allowances, not performance improvements.

## Objective

Keep the warm local and restored-cache continuous-integration verification
lane under two minutes without weakening its behavioral coverage. Allow a
local cold or source-edited run up to three and a half minutes when
compiler-cache invalidation dominates. A complete game through the production
client, protocol, server, and engine path must be a small, bounded test. Slow
exhaustive searches belong in a separate scheduled lane.

The required lane is the complete correctness suite, not a smoke subset.
Scheduled checks may repeat cases with larger samples or longer durations, but
they may not own a unique rule, feature, configuration, or integration
invariant.

The work should reduce repeated execution, process startup, compilation churn,
polling, and oversized scenarios before adding new tools. The implementation
should use Cargo, shell, and the Python standard library unless measurements
show that they cannot meet the budget.

## Performance contract

`scripts/verify.sh` remains the command that decides whether a change is ready
to commit. The optimized command must meet both of these conditions from a
repository with no unrelated or generated changes:

- A local cold or source-edited run, with dependencies already downloaded,
  completes in at most 210 seconds even when the edit invalidates compiler
  caches.
- An immediate unchanged-worktree repeat completes in at most 60 seconds.

CI with restored dependency and build caches must also complete the required
lane in at most 120 seconds. A checkout with no toolchain, registry, package, or
build cache is a provisioning measurement and must be reported separately. It
does not relax the two-minute verification requirement.

Record the reference machine, operating system, tool versions, cache state,
commit, command, and per-stage elapsed times with every accepted baseline. Use
three consecutive runs. Each run must meet the limit; the median is the value
reported in the tracker.

### Stage budgets

These are implementation budgets, not independent optional lanes. Their sum
leaves ten seconds of headroom under the hard limit.

| Required work | Budget |
|---|---:|
| Tools, generated data, formatting, and structure | 8 s |
| Rust checks, Clippy, and feature compile matrix | 28 s |
| All required native Rust tests, including end-to-end | 20 s |
| Compliance corpus against the production adapter | 5 s |
| Release WASM build and ABI validation | 15 s |
| Web type, unit, persistent-Chrome, and build checks | 28 s |
| Reserve for orchestration variance | 6 s |
| **Required lane** | **110 s target, 120 s hard limit** |

The implementation may run independent stages concurrently when their output
and caches remain deterministic. The timing report must show both stage CPU
time and wall time so concurrency cannot hide an individual runaway test.

### Test-level budgets

- A unit or value-object test should complete in 100 milliseconds or less.
- A subsystem integration scenario should complete in 250 milliseconds or
  less.
- A native production-path end-to-end scenario must complete in one second or
  less.
- A browser scenario, excluding the one shared browser startup, must complete
  in two seconds or less.
- Required Rust tests have a ten-second hard ceiling and a two-second
  optimization target. Keep slower correct scenarios in the required lane;
  retain their timings for a separate engine/test optimization pass. Do not
  weaken assertions, remove cases, or spend a card worker's remaining budget
  chasing the advisory target. Native/browser limits remain unchanged.

Budgets apply to elapsed execution after the test binary or persistent worker
starts. Compilation and worker startup remain covered by the stage and total
budgets.

#### The two tests closest to the hard ceiling

`checkpoint_roundtrip_across_duration_boundaries` and
`tapped_interval_continuity` are the slowest required Rust tests. Paying for
replay hashing once per batch left them at 4.6s and 3.8s on the reference
runner, and they still measure 4.4s and 3.8s there. A contended host scales
both by roughly the same factor, so the first is the test that crosses the
ten-second ceiling when the whole lane runs slow: one validation run measured
10.39s and 9.22s while every stage-group budget overran by three to twenty
times.

Their file, `crates/vizier-magic-wire/src/wire/checkpoint_conditional_duration_tests.rs`,
is inside the characterization proof's fence, so splitting or re-fixturing them
cannot travel with a card batch; that change is reverted whenever it is tried.
Profiling also shows no single hot component to remove: dropping the
per-command replay or the per-command canonical hash saves about 12% each, and
the checked twin costs nothing measurable. The remaining cost is the command
pipeline itself.

Further reduction therefore belongs to a dedicated engine or test optimization
pass on a commit that is allowed to change that crate, not to a card batch.
Until then, treat a ceiling failure for these two tests as a signal about the
host rather than about the commit under test: confirm the crate is unchanged
against the target before looking anywhere else.

## Initial findings

The 2026-08-24 diagnostic run is evidence for the first changes, but it is not
the formal instrumented baseline:

- `one_generic_mana_accepts_either_land_type` takes about 50 seconds when warm.
  It starts 39 complete lobby games and drives as many as 400 actions per game
  to find two ways to pay `{1}{G}`. The workspace test commands run it twice.
- The compliance self-tests take about 23 seconds. Roughly 17.5 seconds come
  from starting an independent adapter for every case in three overlapping
  suites. Batch execution of the full corpus takes about 0.2 seconds.
- The default and all-feature workspace commands each run the same 283 Rust
  tests. The conformance script separately repeats deterministic core and
  client-protocol mutation tests that the workspace commands also own.
- Switching between default, all-feature, release, and WASM configurations
  causes repeated compilation. The diagnostic run observed compiles of about
  40, 62, 35, and 34 seconds around those transitions.
- The WASM client is compiled once as a debug check and again by the release
  artifact check. The release build already proves the target and feature
  combination needed by the ABI test.
- The web lane is not the main problem. Its 101 Vitest cases take about 2.2
  seconds, and the hit-test suite already shares one Chrome process across its
  cases.
- Compliance subprocess cleanup emits `ResourceWarning` messages for open
  streams under Python 3.14. Those handles and capture threads need explicit
  cleanup.

## Test ownership and lanes

Every invariant needs one cheapest canonical test and only the boundary tests
needed to prove integration. Similar-looking tests are not duplicates when
they protect different boundaries. The owner matrix makes that distinction
explicit.

| Concern | Required owner | Additional boundary coverage |
|---|---|---|
| Pure rules, payment, reducers, and value objects | Rust unit tests | Selected compliance and end-to-end cases |
| Crate interactions | Rust integration tests | None unless serialization or process boundaries change |
| External rules contract | Compliance fixtures through the production adapter | Runner self-tests use synthetic fixtures |
| Feature combinations | Compile-only feature matrix | Runtime tests only when behavior differs by feature |
| Protobuf and client semantics | Protocol and client-protocol tests | One native two-client end-to-end path |
| WASM exports and serialization | Release WASM ABI test | No second debug WASM build |
| View-model rendering and interaction | Vitest | Chrome only for browser layout, hit testing, and event delivery |
| Lobby-to-terminal behavior | Bounded native end-to-end harness | One persistent-Chrome full-stack smoke game |
| Randomized, exhaustive, and soak properties | Scheduled lane | Small deterministic representative in required lane |

When a failure needs a regression, add it to the canonical owner. Do not copy
the same scenario into several crates or create a generic regression bucket.
Keep a boundary case only when it can detect a class of failures that the
canonical lower-level test cannot.

## Fast end-to-end design

The suite needs end-to-end coverage that is fast because its inputs are exact,
not coverage that is fast because it bypasses production behavior.

### Native harness

Build one shared harness around the production lobby, command validation,
engine reducer, protocol serialization, client reducer, and viewer projection.
It should:

1. Start one in-process server and exactly two client sessions.
2. Accept typed deck lists, deterministic deck order, and an explicit random
   seed instead of searching seeds for a useful opening hand.
3. Select actions by typed identifiers from the current action request. It
   must not parse display text or guess generated entity identifiers.
4. Offer bounded helpers such as `advance_to`, `cast`, `choose_targets`,
   `declare_attackers`, and `pass_until`. Each helper must state its maximum
   accepted commands and fail with the last state and action request if the
   bound is reached.
5. Count commands, state reductions, projections, encoded bytes, and elapsed
   time. A scenario fails when either its command budget or time budget is
   exceeded.
6. Keep production validation, event reduction, serialization, replay, and
   viewer-specific hidden information in the path. Test-only setup may create
   the initial typed state or deterministic decks, but may not mutate state
   after play begins.

Use the harness for focused boundary cases and one complete game. The complete
game starts with lobby deck selection for both players, proceeds through normal
priority, casting, combat, and state-based actions, and ends at an engine
reported winner. Its script must have no polling loop, seed sweep, sleep, or
open-ended “play until” behavior. Target at most one second and record its exact
command count as a regression limit.

### Browser harness

Retain one persistent headless Chrome process for the entire browser lane. Add
one full-stack smoke scenario that connects two isolated browser contexts to
one local server, selects the two players and decks, plays a short deterministic
game, and observes the terminal result in both views. Reuse the same server and
browser for DOM hit-test scenarios where isolation permits it.

Measure browser and server startup once, then measure each scenario separately.
The full-stack game should take at most five seconds including its share of
startup and at most two seconds after both clients connect. Browser coverage
must stay focused on wiring, visible state, and real input delivery; rules
combinations remain in cheaper Rust and compliance tests.

## Work plan

### Phase 1: Instrument the verification command

Create a standard-library timing wrapper used by `scripts/verify.sh`. It must
emit a readable summary and a machine-readable artifact containing:

- stage name, command, start time, wall time, CPU time, and result;
- build and test configuration, including target, profile, and features;
- test-binary and individual-test timings where the harness can report them;
- environment metadata needed to compare runs; and
- the ten slowest tests and stages.

Preserve fail-fast behavior for local use. CI should upload the timing artifact
even after a failure. Add a reporting-only mode first, capture three baseline
runs, then turn budgets into failures after the known problems are fixed.

### Phase 2: Remove repeated required work

Create an inventory of every command in `verify.sh`, the tests it selects, its
feature set, and its unique reason to exist. Apply these initial decisions:

- Run the workspace runtime tests once. Prefer the feature superset, then use
  targeted compile-only checks for default, no-default, target-specific, or
  feature-specific configurations whose compilation remains part of the API.
- Remove the deterministic core and client-protocol mutation invocations from
  the conformance fast lane once the workspace run demonstrably includes them.
- Replace the full release-mode core rerun with a targeted release-only check
  if a real debug/release semantic risk exists. Otherwise keep release stress
  coverage in the scheduled lane.
- Build the release WASM artifact once in CI and run ABI checks against that
  rebuilt artifact. A normal local gate validates the checked package and its
  source provenance without compiling it. Changes to the client kernel,
  client protocol, or relevant schemas refresh the package natively on any
  supported host; unrelated card and rules iterations do not touch it.
  Path-remapped same-host builds must be byte-identical. Across hosts, compare
  source provenance and generated bindings and exercise the rebuilt artifact's
  ABI, so a local Linux environment is never part of the development workflow.
  Remove the preceding debug build of the same target and feature.
- Keep compliance fixture validation and production-adapter execution. These
  protect an external contract and are not substitutes for Rust tests.
- Keep both Vitest and Chrome hit testing because browser geometry and pointer
  delivery cannot be established in a DOM simulator.

Add a test-selection report or CI assertion that proves each removed command's
tests still run in its canonical lane. A faster command is not acceptable if a
test silently disappears.

### Phase 3: Replace brute-force scenarios

Refactor `one_generic_mana_accepts_either_land_type` first. Prove the payment
solver directly with explicit `{G}{R}` and `{G}{G}` resources. Retain no more
than two small protocol scenarios if they establish a separate selection or
serialization boundary. Do not search seeds or play whole games to arrange a
payment input.

Audit the required lane for:

- seed ranges and randomized searches;
- loops with high fixed limits;
- repeated lobby, server, runtime, or browser startup;
- sleeps and polling;
- full games used to establish a local reducer invariant;
- repeated serialization or projection when only one boundary crossing is
  relevant; and
- cloned fixture builders or driver loops.

Move broad property sweeps and soak checks to the scheduled lane only after a
bounded required representative exists. Consolidate typed scenario builders,
drivers, assertions, and deterministic decks in the narrowest shared test
support crate or module that can serve their true consumers.

The audit must also distinguish slow test arrangement from slow engine work.
Keep one release-profile transition probe with 60-card decks per player. The
probe records process startup, setup, command execution, event count, replay,
canonical hashing, and state validation. A smaller fixture may replace repeated
arrangement in rule tests only after this probe shows where the removed work
went.

The probe enforces the production targets in `design/spec.md`: common reducer
actions at 5 ms p95 and 20 ms p99, plus replay throughput of at least 10,000
events per second per core. Structural counters must include live objects,
commands, events, full-state hashes, and full-state validations. If hashing or
validation scans the full state for each event, design a production and checked
mode split or a new canonical hash profile. Preserve event order and hashes
unless the change increments the declared event or state-hash profile and
updates its known-answer tests.

Audit binary startup apart from test execution. Check linked libraries and Rust
runtime initialization, then time a test binary with no selected tests. Keep a
startup fix only when repeated measurements show a gain.

### Phase 4: Make compliance execution persistent

Run the entire corpus through persistent batch workers in the required lane.
Test single-execution portability with a small representative set containing a
legal result, an illegal result, a choice, a state assertion, and a protocol
failure. The same fixtures must run through both modes and compare identical
typed results.

Keep an exhaustive single-process-per-case portability check only in the
scheduled lane if the representative contract tests cannot cover a real
adapter requirement. Deduplicate overlapping suite membership before process
dispatch so one corpus case is not executed several times merely because it
appears in foundation, comprehensive, and set manifests.

Ensure every worker closes stdin, stdout, and stderr, terminates or waits for
its child on every path, and joins capture threads. Add self-tests for normal
exit, illegal result, malformed output, crash, timeout, worker restart, and
cleanup without `ResourceWarning` output. Run those Python framework tests in a
path-filtered CI lane when the runner, grammar, schema vocabulary, or adapter
protocol changes. The normal required lane runs fixture validation and the
complete deduplicated corpus against the compiled Rust adapter without
retesting the Python framework.

### Phase 5: Control compilation and startup cost

Order Cargo commands so compatible feature, target, and profile configurations
reuse artifacts. Use a single runtime-test feature topology and the smallest
compile-only matrix that proves public configurations. Avoid alternating
between default and all-feature builds.

Measure before introducing separate Cargo target directories. Use them only
when preserving incompatible native, release, and WASM caches reduces total
wall time and storage remains bounded. Do not add `cargo-nextest`, a timing
binary, or another package until the standard tools have been measured and
shown insufficient.

For the web lane, keep `npm ci` mandatory in clean CI. A local verified install
may be reused only when a stamp covers the Node version, platform,
`package.json`, and lockfile. A cache hit must never skip type checks, Vitest,
Chrome, or the production build.

### Phase 6: Orchestrate independent stages

After removing duplicate work and stabilizing caches, run independent groups
concurrently where measurements show a gain. Good candidates are compliance
runner tests and web tests alongside one Cargo group. Do not launch competing
Cargo commands against the same target directory, and do not interleave output
in a way that hides the failing command.

Buffer each stage's output, print it immediately on failure, and print concise
passing summaries in declared order. On the first failure, stop work that is
expensive and no longer useful, then reap every child process.

### Phase 7: Enforce budgets and document lanes

Turn the total, stage, and individual-test budgets into CI failures on the
reference runner. Provide a local diagnostic command that reports overruns
without requiring CI. Quarantine and retry are not valid fixes for deterministic
slowness.

Document three lanes:

- `required`: all checks needed for every commit and pull request, under two
  minutes;
- `scheduled`: larger deterministic properties, exhaustive single-mode adapter
  execution if retained, stress, and soak tests; and
- `diagnostic`: profilers and verbose traces selected by a developer for a
  named failure.

Moving a required test to scheduled needs a linked replacement that protects
the same invariant in the required lane and a short explanation in the
tracker.

### Phase 8: Prove the final suite

Run three consecutive representative-edit verifications, three consecutive
warm verifications, and the restored-cache CI lane. Record all timing artifacts
and confirm:

1. Every local cold or source-edited run is under 210 seconds, every restored-
   cache reference run is under 120 seconds, and every warm run is under 60.
2. The complete native game is under one second and its command count is at or
   below its recorded bound.
3. The persistent-Chrome full-stack game is under its five-second lane budget.
4. No required Rust test exceeds ten seconds; record two-second target overruns
   for optimization. Native/browser limits remain unchanged.
5. The scheduled lane still owns every intentionally removed sweep or stress
   case.
6. The compliance corpus, release WASM ABI, browser hit tests, replay,
   projections, and hidden-information checks still run.
7. Verification leaves the worktree unchanged and produces the same pass or
   failure from the same inputs.

The item is complete only after the timing gates are enforced. A one-time fast
run or a plan to monitor performance later is not completion.
