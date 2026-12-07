# Guarded-condition command performance

Status: active

Command and query latency still exceed the limits.

The query-cache follow-up found that the original projection fixture had
not kept opening hands. Those projections included battlefield and rules
text but offered Keep hand instead of normal legal actions. The source-index
comparison below used identical inputs and remains evidence of reduced work;
its projection times do not cover ordinary legal-action enumeration. The
corrected fixture now requires pass-priority and mana-activation offers. See
the [query-local condition cache](condition-query-cache.md) for that baseline
and the next optimization.

## Scope and measurement

The eight-card admission at `7ef4916da` left the guarded-condition capacity
cost with the integration owner. I extended L200-conditions to measure an
ordinary priority pass and a viewer projection on its 200-object board,
alongside the existing characteristic sweep. Both witness variants compare
checked and production events, state, and both players' views, then replay
the committed events. The small library fixture now uses eight objects.

The timing binaries use the same pack, fixture, and version tuple. Both
include the new command measurements. I ran three interleaved before/after
pairs per workload with `--query-samples 5 --replay-samples 1`, through
`scripts/runtime_performance.py` and Darwin `/usr/bin/time -lp`. The tables
show the median of the three process counts or per-run p95 values. These
five-sample distributions establish an optimization comparison, not a final
capacity latency certification.

Reports and immutable binaries live under
`target/performance/m5-b-condition-commands/`:

| Binary | SHA-256 |
|---|---|
| `runtime-perf-before` | `0b6391657a8213dc1fe6053f6636403fec26500a47f7010cde6a59d6857f1878` |
| `runtime-perf-layer-scoped` | `b3e2cc0f63fca4d4ed4f33e52f6cd063a6b7145210482d64c8126a5eab79b8d0` |

The report names are `{before,layer-scoped}-repeat-{1,2,3}.json` for guarded
conditions, with an `l200-` or `c4-` prefix for the other workloads. Initial
single runs remain separate and do not contribute to these medians.

## Layer-scoped static sources

Earlier-layer queries used to visit four numeric-modifier sources for each
permanent-set candidate. I added an earlier-layer lane to the existing
static-source index. It excludes programs containing only numeric P/T
modifiers; mixed or unclassified programs remain candidates. Full
characteristic and restriction queries keep the complete source lane.

The index retains its existing invalidation and clone/restore lifecycle.
Checked validation compares each lane against active sources from a full
scan. The omission regression now covers both lanes and retains a land-type
modifier as an earlier-layer contributor. This change adds no authoritative
state, format version, derived-result cache, or card-specific dispatch.

| Workload | Retired instructions before | After | Change |
|---|---:|---:|---:|
| Guarded conditions, including commands and projections | 257,356,634,278 | 27,664,688,146 | -89.3% |
| L200 | 337,041,081 | 178,647,394 | -47.0% |
| C4, including replay | 82,877,629,158 | 82,499,026,375 | -0.46% |

Guarded-workload process wall time fell from 32.20 to 3.51 s. C4's whole
process includes long replay; its characteristic and payment queries show
the effect of source pruning below.

| Operation | Before p95 | After p95 |
|---|---:|---:|
| Absent witness: characteristic sweep | 413.089 ms | 45.666 ms |
| Absent witness: priority pass | 861.048 ms | 88.452 ms |
| Absent witness: projection | 865.886 ms | 85.390 ms |
| Late witness: characteristic sweep | 411.568 ms | 44.510 ms |
| Late witness: priority pass | 847.685 ms | 88.931 ms |
| Late witness: projection | 842.022 ms | 78.942 ms |
| L200 characteristic sweep | 5.118 ms | 1.673 ms |
| C4 characteristic sweep | 19.361 ms | 10.184 ms |
| C4 payment query | 2.200 ms | 1.697 ms |

C4's tap transaction remains about 0.027 ms. L200 and guarded conditions exceed
the process's 5% instruction-reduction threshold for keeping an optimization.
Guarded commands still exceed the 5 ms p95 target, and projections exceed
the 10 ms query target. This increment cannot close the performance gate.

## Counters and heap

One guarded sweep now performs 157,780 characteristic lookups, down from
784,900, and visits 800 static sources, down from 627,920. The condition
query/candidate/earlier-layer-read counts remain 780 / 156,000 / 156,000.
One command or projection executes twice that work. L200 performs 2,608
lookups and 800 static-source visits, down from 9,040 and 7,232. Its
effect index still scans the 200 live effects once per fresh state.

The diagnostic binary SHA-256 is
`03f8d624e08048fd89ac0e63c51053a962f272a9afe474c0b8fdbe764dfb24e7`.
The `*-counters.json` and `*-heap.json` reports use one query and one replay
sample. Instrumented timing does not enter the comparison above.

| Heap workload | Allocations | Allocated bytes | Peak live bytes | Retained bytes |
|---|---:|---:|---:|---:|
| L200 | 10,454 | 1,477,268 | 279,030 | 274,196 |
| Guarded conditions, either witness | 318,936 | 1,841,908 | 177,772 | 175,564 |
| C4 | 82,495 | 3,330,675 | 397,936 | 374,540 |

The three heap rows pass their enforced limits and report zero teardown
residue and zero preexisting bytes released. The second source lane retains
32 additional bytes in C4. The guarded and L200 fixtures retain no additional
bytes because their static sources affect only P/T.

## Verification and preparation

The three focused L200/index/condition tests pass. The engine library passes
all 386 tests, and the canonical workspace selection passes 1,353 active
tests with five scheduled tests ignored. Workspace all-target/all-feature
Clippy and the architecture ratchet pass. No test names or inventory policy
changed. The release adapter passes all 1,073 compliance cases with zero
unsupported cases or engine faults; see
`target/verify/m5b-layer-scoped-conformance.json`.

The first workspace execution overlapped my release-adapter build. It passed
correctness but recorded Tetravus at 2.096 s against its 2 s advisory limit.
The repeat after that build passed without advisory overruns: Tetravus took
1.949 s and the small guarded fixture took 0.591 s. Another worktree had a
test build active during this period, so neither execution is an isolated
timing comparison. Per-test records are
`target/verify/m5b-layer-scoped-rust-{timings,quiet}.jsonl`.

Preparation took 50.29 s for the focused test build, 57.35 s for the timing
binary, 65 s for the diagnostic binary, 34.04 s for the successful workspace
test build, 26.22 s for the successful Clippy repeat, and 128 s for the
release adapter. I fixed a missing test-helper semicolon after the first
Clippy run and an unsupported report status after the first workspace build.
Those failed preparation durations and the standalone workspace execution
wall times are unavailable. Keep these reruns in the final throughput audit.

The full default repository attempt stopped at `card-sets`: admitted ARN
support shards generate different content from the pending published
catalog. It took 40.14 s, including 7.55 s of test execution; see
`target/verify/m5b-layer-scoped-full.json`. I left the shared artifacts
unchanged. This is an open publication check, not a passing full gate.
Integration still owes the downstream full-gate stages after publishing all
nine cards, along with the reference and capacity checks.

## Remaining work

Profile the repeated condition scans next. Each full 200-object sweep still
asks 780 conditions and reads 156,000 candidate characteristics. Source
pruning removes irrelevant nested work without reducing those counts.
Evaluate reuse within an immutable query scope before adding a retained
cross-event result cache. Any accepted cache needs complete typed keys,
checked/reference comparisons, mutation and restore proofs, counters, and
heap evidence under the normative process.

The card process now requires ordinary command and projection measurements
for guarded modifiers. Shared nine-card publication, its full/reference and
capacity gates, and the mandatory 163-card audit remain with integration.
Do not rerun the unchanged reference probe that reached its 120-second cap.
