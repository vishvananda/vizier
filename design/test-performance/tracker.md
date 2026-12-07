# Test Suite Performance Tracker

Status: implemented

This tracker records implementation and measurement evidence for the
[test performance plan](plan.md). Keep raw timing artifacts out of this file;
link or summarize stable evidence instead.

## Baseline findings

| Area | 2026-08-24 observation | Target | Status |
|---|---:|---:|---|
| Required verification | More than 10 min reported | At most 210 s cold/source-edited and 120 s restored-cache reference | three representative-edit runs pass at 77.63-84.69 s; restored-cache CI passes at 33.80 s; a 180.16 s compiler-cache invalidation established the need for cold-run headroom |
| Warm repeat | Not instrumented | At most 60 s | three runs pass at 50.68-56.35 s; median 51.11 s |
| Slow generic-mana lobby test | About 50 s | At most 1 s for its boundary scenario | replaced by direct typed solver cases |
| Compliance self-tests | About 23 s | Run only for framework changes | 26 tests in 4.44 s; path-filtered Python 3.11/3.14 CI added |
| Full corpus in batch mode | About 0.2 s | Retain | 67 deduplicated cases pass through persistent workers |
| Rust workspace runtime runs | 2 runs of the same 283 tests | 1 canonical run | 284 identities selected; 281 tests run and 3 long games stay ignored for scheduled execution |
| WASM compilation | Debug check plus release artifact build | 1 CI release build | local source/package validation skips compilation; CI verifies provenance and bindings and exercises the rebuilt artifact's ABI |
| Vitest | 101 cases in about 2.2 s | Retain within web budget | passing |
| Chrome hit tests | 1 shared browser for 9 cases | Retain shared startup | passing |
| Warm native test-binary startup | About 0.01 s with a bounded `deps` directory | Below 0.1 s | passing |
| 120-card, four-turn release play | Median 24.6 ms for 101 commands; p95 0.33-0.44 ms and p99 0.48-0.64 ms over five runs | 5 ms p95 and 20 ms p99 per common action | passing |
| 120-card release replay | Median 20.4 ms for 225 events over five runs | At least 10,000 events/s/core | passing locally at about 11,000 events/s and on pinned CI at 46,420 events/s |

The initial observation was followed by three instrumented runs on commit
`6c39e38b076c688599bb84d621c8d2e5d6ea1545`, using macOS 26.3 on a 12-thread
Intel host, Rust/Cargo 1.98.0, Python 3.14.3, Node 26.0.0, and wasm-bindgen
0.2.127. Dependencies and local web packages were present. The first run took
537.96 seconds; immediate warm repeats took 332.61 and 327.67 seconds. The
dominant warm costs were the duplicate workspace test runs at approximately
135 and 129 seconds.

## Implementation checklist

### Measurement

- [x] Add readable and machine-readable stage timing to `scripts/verify.sh`.
- [x] Capture command, environment, cache, feature, target, and profile data.
- [x] Report the ten slowest stages and tests.
- [x] Record three representative-edit and three warm final runs.

### Selection and ownership

- [x] Inventory every required command and the unique invariant it owns.
- [x] Select one workspace runtime-test feature topology.
- [x] Replace the second workspace test run with compile-only feature checks.
- [x] Stop repeating deterministic and mutation tests in the conformance lane.
- [x] Keep the release deterministic sweep in the scheduled lane; no required
  test depends on release-only semantics.
- [x] Validate WASM source provenance locally and rebuild the release artifact
      once in CI.
- [x] Add a guard that detects tests lost through command consolidation.

### Fast scenarios

- [x] Replace the 39-seed generic-mana lobby search with explicit solver cases.
- [x] Keep only bounded boundary cases for generic-mana client selection.
- [x] Inventory seed sweeps, high-limit loops, polling, sleeps, and repeated
      process startup in the required lane.
- [x] Consolidate typed deterministic scenario setup and bounded drivers.
- [x] Add per-scenario time, command, reduction, projection, and byte counts.
- [x] Add a lobby-to-terminal native production-path game under one second.
- [x] Add a two-context persistent-Chrome smoke game under five seconds.
- [x] Retain a release transition probe with 120 cards and structural counters.
- [x] Separate startup, setup, live commands, replay, hashing, and validation.
- [x] Meet the reducer latency and replay throughput contract in `spec.md` for
  the retained probe. Broader benchmark coverage remains separate work.

### Compliance runner

- [x] Execute the deduplicated full corpus through persistent batch workers.
- [x] Limit required single mode to representative contract fixtures.
- [x] Retain exhaustive single mode in the scheduled lane.
- [x] Close worker streams, wait for children, and join capture threads.
- [x] Test pass, illegal result, malformed output, crash, timeout, restart, and
      warning-free cleanup.
- [x] Move runner self-tests from the normal gate to a path-filtered framework
      workflow while retaining corpus validation and adapter execution.

### Build and orchestration

- [x] Order Cargo configurations to minimize recompilation.
- [x] Isolate Clippy and the minimal feature check after measuring rustc/Clippy
  artifact invalidation.
- [x] Add a content-addressed local web-install cache without weakening CI.
- [x] Reject concurrent compliance and web execution after it increased wall
  time on the reference development host.
- [x] Preserve readable failure output and reap all child processes.
- [x] Disable unbounded Cargo incremental sessions and enforce a 20 GiB cap
      across the normal debug, isolated Clippy, and minimal-feature caches.

### Enforcement

- [x] Enforce the 210-second local cold/source-edited limit.
- [x] Enforce the 120-second required-lane limit in CI.
- [x] Enforce the 60-second warm-repeat limit locally.
- [x] Enforce reference-runner stage budgets and the two-second test ceiling.
- [x] Document required, scheduled, and diagnostic commands in
  [Verification Lanes](../test-lanes.md).
- [x] Require a bounded replacement before moving coverage to scheduled.
- [x] Record the restored-cache CI acceptance run; all six local runs pass.

## Decision record

| Decision | State | Evidence |
|---|---|---|
| Use standard repository tools before adding dependencies | accepted | Shell, Cargo, and Python can expose the current costs |
| Preserve compliance and browser boundary tests | accepted | They cover contracts that Rust unit tests cannot |
| Use one persistent Chrome process per lane | accepted | Existing hit tests already amortize startup |
| Disable split debug info for the required test profile | accepted | Cargo's macOS `unpacked` default created 568,114 `.rcgu.o` entries and a 70 GB `target/debug/deps`; a clean probe with `split-debuginfo=off` retained no `.o` files |
| Keep debugger artifacts in a separate `dev-debug` profile | accepted | Packed dSYM output preserves an explicit LLDB workflow without polluting required test artifacts |
| Disable incremental compilation in required profiles | accepted | 743 crate/configuration directories retained 1,281 rustc sessions and consumed 34 GiB; the surrounding managed caches reached 47 GiB while the filesystem fell to 13 GiB free |
| Bound disposable Cargo caches | accepted | Focused and full gates reject more than 20 GiB across the three managed target directories or critically low disk; `scripts/prune-build-cache.sh` preserves optimized release artifacts |
| Treat smaller combat fixtures as test cleanup only | accepted | The old 120-card Bolt-on-Bear setup issued 101 commands and 225 events; reducing setup does not repair reducer or replay cost |
| Batch small writes to the SHA-256 hasher | rejected | Frozen hash vectors stayed equal, but debug time changed from 1.73 s to 1.68 s and release time did not improve |
| Hash the complete state at command boundaries rather than event-chain steps | accepted | Event codec 13 and state-hash profile 15 retain complete event envelopes and command state hashes; debug live/replay time fell from 882/851 ms to 267/252 ms |
| Canonical workspace runtime feature set | accepted | One all-feature test topology selects 294 tests; 3 scheduled games remain ignored, and the selection fingerprint plus named properties guard it |
| Release-only Rust runtime coverage | scheduled | The required topology owns behavior; scheduled release properties retain optimizer-sensitive stress |
| Separate Cargo target directories | accepted for checks | Isolated Clippy and minimal-feature targets prevent 87-second rustc rebuilds caused by artifact invalidation |
| Exhaustive compliance single mode | scheduled | Five representative fixtures compare single and batch semantics in required; all 67 remain scheduled |
| Concurrent compliance and web commands | rejected | Existing tools use internal parallelism; the experiment increased self-tests from about 3 to 7 seconds and web commands from about 19 to 30 seconds |
| Optimized compliance adapter profile | accepted after corpus growth | At 399 cases, direct fact parsing added only 0.39 seconds while the release adapter completed the full comparison in 2.31 seconds; the debug adapter took 6.18 seconds locally and exceeded the CI advisory |
| Serialized adapter warm-up | accepted | One capabilities probe avoids multiplying cold executable initialization across eight persistent workers and verifies the production protocol before batch execution |
| Per-test timing writes | buffered | Opening the timing file for each Vitest and Chrome result distorted the measured lane; each reporter now flushes one batch |
| Browser test assets | superseded | The in-core hit-test page was retired with the duplicate Vue app; the Chrome lane keeps its two-context game through the pinned frontend |
| Browser hit-test synchronization | superseded | The old core `GameScreen` hit-target suite was retired; visual interaction coverage belongs in `vizier-frontend` |
| CI cache miss | provision, then enforce | Cold setup gets a separate report; the second run must meet restored-cache budgets before the job can pass |
| Exact CI build cache | accepted | The key hashes tracked Cargo artifact inputs once before restore and save; a hit normalizes only those tracked source timestamps so Cargo can reuse the exact artifacts |
| WASM release package | host-portable, CI-rebuilt package | Path remapping removes checkout paths, but Rust 1.98 can arrange linked code differently on Darwin and Linux; same-host rebuilds remain byte-exact while CI verifies source provenance and generated bindings and runs the rebuilt artifact's ABI transcript |

## Completion evidence

- [x] Three representative-edit runs at 77.63, 83.13, and 84.69 seconds;
  median 83.13 seconds.
- [x] Three warm runs at 56.35, 51.11, and 50.68 seconds; median 51.11
  seconds.
- [x] Restored-cache CI required lane at 33.80 seconds on commit `7a2e3b7`,
  GitHub run [32827123825](https://github.com/vishvananda/vizier/actions/runs/32827123825).
  The Linux x86_64 runner restored the exact build cache, selected all 284
  required Rust identities, reported no failures or budget failures, and left
  the worktree unchanged.
- [x] Native complete game median 0.054 seconds with 8 client commands, 8
  batches, 14 projections, and 68 protocol frames across the six accepted
  local runs.
- [x] Browser complete game median 4.487 seconds including allocated startup
  and 0.287 seconds after connection across the six accepted local runs.
- [x] Required test timing sources enforce two seconds for Rust tests,
  compliance cases, Vitest cases, Chrome cases, and native end-to-end
  scenarios. The slowest non-startup measurement in the accepted local runs
  was 1.649 seconds. The path-filtered framework lane applies the same limit to
  runner self-tests.
- [x] No required invariant removed or left only in a scheduled lane.
- [x] All six accepted local verifications leave the worktree unchanged and
  select the same 284 Rust test identities.

## Transition investigation

The Intel reference host links the MTG test binary only to `libSystem` and
`libiconv`. Source inspection found one Rust `OnceLock`, the Protobuf descriptor
pool, and callers initialize it on first reflection use. A no-match invocation
of the MTG test binary takes about 0.01 seconds after the first launch. Static
initialization does not explain the four-turn test.

The retained 120-card Bolt-on-Bear workload creates 101 command transactions
and 225 events. Before the event-chain change, the unoptimized test profile
spent 882 ms on live execution and 851 ms on production replay. Release spent
166-185 ms on live execution and 159-268 ms on replay. One release probe
measured a complete state hash at 508 microseconds and a complete validation at
229 microseconds under that run's load.

A one-second process sample caught 53 of 68 worker samples in
`production_replay`; 42 of those samples were under `canonical_hash`, dominated
by object traversal and SHA-256 compression. The reducer computes a complete
state hash after each event for the event chain, computes another at each
command boundary, and validates the complete state once per transaction.
Replay repeated the same work. Event codec 13 now commits each complete event
envelope to the chain and stores the complete state hash at the atomic command
boundary. State-hash profile 15 records the changed chain contract.

Five runs of one immutable local release binary took 19.6-24.0 ms to replay 225
events, with a 20.4 ms median, and 23.8-26.6 ms for live play. Per-submission
p95 was 0.33-0.44 ms, p99 was 0.48-0.64 ms, and the slowest submission was
0.68 ms. Complete hashes took 140-153 microseconds and validation took 57-75
microseconds. The median replay rate is about 11,000 events per second on this
local Intel host. Pinned scheduled run
[32827375479](https://github.com/vishvananda/vizier/actions/runs/32827375479)
confirmed the same 120-card workload at 0.101 ms p95, 0.146 ms p99, and 46,420
replayed events per second. The retained workload meets both performance
targets on the local and pinned Linux runners.
