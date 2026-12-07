# Query-local permanent-set conditions

Status: active

The native query increment is verified. Publication and the set audit remain
open.

## Contract

The layer-scoped source index removed nested numeric-modifier work, but a
guarded 200-object sweep still evaluated 780 conditions and read 156,000
candidate characteristics. This increment reuses condition results within
an immutable characteristic query.

`CharacteristicQuery` owns a map from source object IDs to complete typed
conditions and Boolean results. The query borrows one state, catalog, and
characteristic-rules object. Its callers cannot mutate those inputs during
the query, and the map drops with the query. No cache lives in match state
or survives a new query, clone, checkpoint, or replay transaction. The key
includes negation and the complete effective predicate, including text-word
substitutions. Separate sources retain separate entries.

The reference query computes conditions without storing results. Checked
queries recompute hits and return `ConditionCacheMismatch` if a cached
Boolean differs. Counters distinguish logical requests, hits, misses, and
reference checks. The small fixture compares complete characteristics against
the reference, exercises source-controller and predicate distinctions, changes
the witness between queries, and corrupts a cached result to prove detection.

The implementation passes the query through full characteristic derivation
and static contribution application. Projection shares it across activated
offers, battlefield output, and permanent rules text. State-based scans and
battlefield mana enumeration own their query scopes. The mana-enumeration
method moves from `payment.rs` to `effective_mana.rs`; payment planning still
uses that same production implementation.

The first shared-base measurements exposed uncached sweeps in state-trigger
collection and global cast restrictions. Trigger collection now checks for a
registered state-trigger ability before deriving its source characteristics;
it shares condition results across relevant sources. Engine-owned restriction
queries also share a query. Bare staged `RulesQuery` callers keep the reference
path, preserving their existing state and execution-mode contract. The ordinary
command fixture rejects condition requests outside the cache in production.

## Shared-main integration

The user requested the verified `49af1ed64` main checkpoint as the new base.
The backend branch rebases both performance commits onto that history.
The boundary conflict retains main's atomic subgame-return stages and adds
checked query sharing to its state-based scans. Main publishes six M5-B cards
(451 identities) and keeps Jihad/Ydwen partial; their
[architecture repair](entry-combat-consolidation.md) remains due.

The old benchmark accepted a priority pass but projected the Keep hand offer.
The corrected fixture sets the shared `OpeningHandStatus::Kept` field and
requires ordinary pass-priority and mana-activation offers. The earlier
`3867476f9` measurements remain historical and do not establish the new tuple's
performance. Their corrected pre-rebase sample remains under
`target/performance/m5-b-condition-query/`.

The new before source is `5787386e3`, retained on branch
`codex/m5b-shared-query-baseline`: main plus the source-index optimization and
corrected opening fixture, without the query cache. The temporary checkout
has been removed. The after source adds query sharing on the same version
tuple. Logs and immutable binaries use
`target/performance/m5b-shared-condition-query/`.

| Binary | SHA-256 |
|---|---|
| `runtime-perf-before` | `bcd7c9440c61d981100532e414416bf9c31622b9af70ab7b6e2ee88c81086925` |
| `runtime-perf-complete-query` | `9b9dc995c2702853234ddf2eaac27c78c32c178eb6256a9bbf1b8877c498bce7` |
| `runtime-perf-complete-diagnostic` | `21bff571c9fc94b76c99fcad07a6ade9d79fa85d6665accc665acec0e110b177` |
| `runtime-perf-complete-allocation` | `5024d993879b7dea57eebb7746d7087775ab989dbc709a8bede0581e60d447b9` |

## Matched timing and counters

Three interleaved before/after pairs use five query samples and one replay
sample, in uninstrumented release mode. Both 200-object variants exercise four
guarded sources; the matching permanent appears last or is absent. The table
reports medians of each run's p50, in milliseconds.

| Operation | Absent before | Absent after | Present before | Present after |
|---|---:|---:|---:|---:|
| Complete characteristic sweep | 48.585 | 0.929 | 48.615 | 0.911 |
| Ordinary priority pass | 97.583 | 1.147 | 97.976 | 1.170 |
| Ordinary projection | 245.840 | 4.165 | 243.065 | 4.202 |

Median process instructions fall from 41,816,831,040 to 5,172,635,127
(87.63%); wall time falls from 5.97 s to 0.75 s. These totals include fixture
construction and checked/replay verification, not just the timed operations.

The separate 100-sample `final-budgets.json` run passes the declared limits.
With competing worker activity, the worst pass p95/p99 is 2.752/3.239 ms
against 5/20 ms limits. Worst projection p95 is 8.737 ms against 10 ms.
Projection p99 reaches 10.052 ms; the specification gives that query a p95
limit. No build under this lane's control overlaps runtime measurement.

One diagnostic sample records these counts in both variants:

| Path | Condition requests | Hits | Misses | Candidate/earlier-layer reads |
|---|---:|---:|---:|---:|
| Bulk sweep | 780 | 776 | 4 | 800 |
| Priority pass | 780 | 776 | 4 | 800 |
| Projection | 3,900 | 3,888 | 12 | 2,400 |

Production reference checks remain zero. The small library fixture compares
complete typed characteristics and detects a corrupted cache entry. The
existing instance-isolation case now tests parent and child source conditions
through the same query, then a fresh query after a child witness enters.

The neighboring three-pair comparisons use identical sample counts.
Median instructions change by +0.34% in L200, -0.31% in T500, and +0.007%
in C4. C4's final payment-query p95 ranges from 4.655 to 7.641 ms; replay
ranges from 10,428 to 13,126 events/s. Other workers run Cargo/Clippy during
this matrix. Their interference affects wall time; these observations do not
establish an idle-machine timing regression.

The final allocation build took 119 s. The affected-row allocation checks pass
their heap limits, with shared cardpacks excluded:

| Workload | Allocations | Allocated bytes | Peak bytes | Retained bytes |
|---|---:|---:|---:|---:|
| Guarded board, either variant | 5,445 | 590,420 | 180,300 | 175,772 |
| L200 | 10,454 | 1,477,476 | 279,238 | 274,404 |
| C4 | 82,475 | 3,328,307 | 396,568 | 373,172 |

All three report zero teardown residue and zero release of preexisting bytes.
The guarded allocation row measures its state and bulk-query lifecycle; it
does not measure browser-host retained memory or a projected command delta.

## Verification and process findings

All 472 engine library tests pass after the caller changes: 27.25 s compilation,
12.32 s execution, 41.60 user CPU and 0.43 system CPU, four test threads.
The later removal of an unused wrapper required one test call-site update;
the final workspace all-target/all-feature Clippy run passes in 67 s.
The first full repository gate completes all 30 correctness stages, including
1,083 release-adapter cases, browser tests and the retained shared package's
WASM ABI/provenance checks. It takes 604.64 s wall: 104.93 s test execution
against the 120 s limit, with 499.71 s of preparation/checks. No new WASM
package or deployment accompanies this native performance increment.
Its overall result remains failing because of seven per-test timing limits.

The full gate's native stage passes 1,473 active tests (five ignored) in
69.72 s after 115.24 s of preparation. Another worker's Clippy overlaps test
execution. Seven tests exceed the enforced 2 s per-test limit: the departed-extra-turn duration
matrix takes 27.679 s, extra-turn active departure 18.266 s, remaining-phase
active departure 10.736 s, child active departure 4.034 s, portable concessions
3.396 s, Tetravus ordering 3.208 s and the complete combat wire scenario 2.044 s.
Retain their names and timings in
`target/verify/m5b-shared-query-full-timings.jsonl`. Profile those integrated
departure fixtures against a matched baseline before attributing their time
to either query sharing or host contention. The guarded-action improvement
does not close the repository-wide test-throughput audit.

A focused duration test still takes 9.94 s and 71,858,901,584 instructions
after the full gate. The cause is in the fixture's turn driver: after each
priority pass it restores the whole growing history, then replays that history
again. The revised driver restores after each completed turn, while explicit
concession and choice checkpoints remain in place. The phase matrix still
restores departures from each tested phase. Restore already verifies the
complete event history, including intermediate batch hashes, so the helper
also removes its duplicate explicit replay. This changes test scheduling,
not production restore validation or the rule assertions.

Three interleaved runs of immutable canonical native binaries reduce the
duration test from a 10.13 s median to 0.51 s, and from 71,877,876,181 to
3,446,067,859 instructions (95.21%). The logs use
`target/verify/m5b-shared-turn-{before,after}-{1,2,3}.log`; binaries use
`native-{before,after}-turn-checkpoints` in the performance directory above.
Preparation takes 29.39 s. The card process now calls out this growing-prefix
replay cost and retains checkpoints at the behavior's meaningful boundaries.

The second full gate passes all 30 stages and enforced per-test limits on the
same shared-main base. Its report is
`target/verify/m5b-shared-query-final.json`, with the timing ledger beside it.
It takes 160.14 s wall: 61.78 s test execution and 98.36 s preparation/checks.
The native stage takes 28.45 s for the unchanged 1,478-test selection (1,473
active, five ignored); the 1,083-case conformance stage takes 10.18 s. Warm
build outputs contribute to the lower preparation time, so the total-time
change is not an isolated test-helper comparison. The paired native binaries
above establish that comparison. Reference-runner group overruns remain local
advisories; this run does not claim the final reference-budget audit.

The before timing build took 95 s. Reusing a writable target across worktree
paths first left Cargo treating the before executable as fresh, which the
identical binary hash exposed. A source refresh forced the 63 s after build;
no comparison uses the stale executable. Initial diagnostic/allocation builds
took 79/99 s before their counters exposed the uncached callers. The completed
caller timing/diagnostic builds took 76/128 s, including Clippy interference.

The process now requires separate writable targets for independent worktree
comparisons, captured binary hashes, and small command/projection counter
assertions before building the timing/allocation variants. Include this
avoidable repeated preparation, the opening-fixture correction and rebase
repair in the final set throughput audit. Lint retries exposed the retired
wrapper and its test caller; no lint allowance was added.

The shared main checkpoint resolves the old partial-publication mismatch.
Keep the previously capped, unchanged reference probe stopped. Jihad/Ydwen
admission, Shahrazad integration and the final 163-card audit remain open.

## Turn-continuation rebase and adapter test scope

The branch then rebases without conflicts onto `fa1d9bc43`, which preserves
turn-replacement choices through untapping. This adds six native tests and two
compliance cases. A report-status vocabulary error stops the first gate before
Rust checks; correcting the document requires no code change.

The second run (`target/verify/m5b-turn-rebase-v2.json`) passes all 30 correctness
stages, 1,479 active native tests plus five ignored, and 1,085 compliance cases.
It takes 532.98 s wall, including 89.97 s test execution and 443.01 s
preparation/checks. Competing worker builds overlap. Three enforced per-test
limits still fail: concession adapter fixtures at 3.271 s, the phase-departure
matrix at 2.028 s and Tetravus ordering at 2.178 s. Isolated probes take
2.50/1.73/1.80 s, respectively; the adapter test remains above its limit.

That native adapter test runs eight existing compliance fixtures, including
five turn/deadline cases. It now keeps three routing examples: concession
without priority, during a target choice and in a multiplayer game. The
mandatory comprehensive suite still selects the five turn/deadline cases and
checks their observations, final checkpoints and replay. No corpus fixture,
rule assertion, native test name or required selection is removed.

Three interleaved immutable-binary pairs reduce the adapter test's median
from 2.85 s to 0.89 s and from 6,154,469,297 to 2,090,077,645 retired
instructions (66.04%). Preparation takes 73 s. Logs use
`target/verify/m5b-concession-{before,after}-{1,2,3}.log`; binaries are
`native-{before,after}-concession-routing` in the performance directory above.
The process now assigns adapter routing checks and full rules matrices to
their respective suites.

## Combined runtime boundary

The next increment consolidates resolved combat membership effects without
changing serialized IR. Eight focused combat/evaluator cases pass, including
parent/child isolation. The complete gate then passes on the `fa1d9bc43` base
with two native-test workers:
`target/verify/m5b-combat-bounded-parallel.json` and its adjacent timing ledger.
All 30 stages pass, with 1,479 active native tests, five ignored and 1,085
compliance cases. The 1,484-test selection remains unchanged. Test execution
takes 105.53 s against 120 s; preparation/checks take 273.82 s, for 379.35 s
total. The native stage takes 62.54 s, and its slowest test is Tetravus ordering
at 1.742 s. Conformance takes 14.42 s. Reference-runner group limits remain
local advisories; this is not the final set reference-budget audit.

An earlier attempt with one native-test worker reached the configured total
cap: 114.58 s in the native stage and 120.04 s test execution. The gate stops
and retains `target/verify/m5b-combat-consolidation.json`; it is not a passing
run. The runner emits its selection after completion, so the canceled run
also reports zero selected tests. That diagnostic does not mean tests were
removed. The two-worker run changes concurrency while keeping the source,
selection, 2 s per-test limits and 120 s total limit intact. Do not repeat the
serial configuration. The final throughput audit should inspect this runner's
per-process overhead and missing partial-run diagnostics.

The serial attempt prepared native binaries in 92.49 s; the two-worker run
reuses them in 0.85 s. Its release adapter still requires 151.63 s of
preparation. An ad hoc Clippy invocation also uses the default target instead
of the gate's `target/verify-checks`, adding 119 s of preparation; the canonical
gate's Clippy stage takes 42.65 s on that source, then 0.79 s warm. These cache
states differ and do not support a compiler speedup claim. The process now
requires the recorded stage environment for ad hoc reproductions.

## Host follow-up from the restore review

The test-helper change leaves production restore validation intact. A source
trace of the shared-main host finds a separate performance issue:
`GameCoreHost.run` and `browserDispatch` retain a live engine and use generation
handles, but `createGameWorkerRuntime` shares one host per artifact tuple. Each
WASM instance holds one resident game, so colocated matches can displace it.
The Durable Object's `appendRecoveryPoint` also invokes `replayTail` on eligible
ordinary commits to check compaction. That path can restore a prior checkpoint
and revalidate the full history despite having the live post-command state.

The host follow-up should measure durable acknowledgment, restore counts and
replayed-history work across a long match and two interleaved matches. Review
per-match ownership or a bounded resident pool, and periodic snapshots without
synchronous replay checks during ordinary persistence. Keep journal durability,
rollback/retry guarantees, cold recovery and import validation. The backend
query measurements do not establish this host path's performance; no host
implementation changes accompany this increment.
