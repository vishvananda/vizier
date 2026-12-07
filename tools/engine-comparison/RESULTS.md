# Undo/redo and raw engine comparison — 29 October 2026

Status: historical

The investigation is paused after wrap-up. Search CPU parity remains open.

## Small memo table trials (rejected)

Both final cache-storage trials are removed before integrating `origin/main`
`e1db150d45`. Five object-keyed tables used contiguous entries through eight
keys, with a boxed hash-table fallback for larger sets. Epochs, invalidation,
verification and eviction policies stayed intact. The sorted variant adds
1.28%/1.41% Search instructions at 60/240 cards; an unsorted variant adds
1.66%/1.86%. Every one of the 16 pairs for each variant executes more Search
instructions. All pairs are retained, without a thermal gate or PGO/LTO.
[Sorted comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-small-tables/instruction-assessment.json),
[unsorted comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-small-tables/unsorted/instruction-assessment.json).

Each variant retains 98,832 fewer requested heap bytes after 512 games, stable
from games 256 to 512 in both modes and deck sizes. Allocation calls rise
slightly and requested traffic is approximately flat. Isolated small-table
lookup gains do not translate to lower full-game work. Both headers measure
32 bytes; the original assumption of a smaller header was incorrect.
The unsorted variant passes 51 targeted native tests, 836 fingerprints and
all format/Clippy gates. The sorted variant passes the same semantic checks
but fails Clippy on two Copy-key reference arguments; the unsorted version
repairs those signatures. Neither trial establishes a CPU improvement.
[Memory](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-small-tables/unsorted/retained-memory-summary.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-small-tables/unsorted/validation-assessment.json),
[restoration](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-small-tables/unsorted/runtime-restoration.json).

Keep `f1129fc30f` as the final pre-integration performance runtime. The main
merge receives separate integration checks; earlier performance numbers below
must not be presented as measurements of the newly integrated card baseline.
The integrated tree passes 80 targeted native tests, workspace and enabled-feature
harness Clippy, formatting, and repository status/link checks. Fresh release
games and traversals verify at 60/240 cards with 152 matched priority boundaries;
the fingerprint run covers 836 state/event pairs.
[Integration evidence](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/main-wrap-up/assessment.json).

## Thread-local Search event buffer

Search now reuses one empty event-staging vector per worker thread. Taking the
vector transfers ownership before engine work; discarding Search history drops
all events before returning the allocation. Capacity above 32 events is released.
Checked and Production modes do not use the pool. Engines and search nodes gain
no fields, and event order, rollback, hashes and codecs remain unchanged.

| Matched raw-game work | 60 cards | 240 cards |
|---|---:|---:|
| Search million instructions/game, before → after | 21.605 → 21.096 | 22.818 → 22.329 |
| Median paired instruction reduction | 2.35% | 2.16% |
| Pairs with fewer Search instructions | 9/9 | 7/7 |
| Unchanged Cantrip instruction reduction | −0.03% | +0.05% |
| After Search / Cantrip instructions | 1.248× | 1.127× |
| Search allocations removed/game | 264 | 264 |
| Search requested bytes removed/game | 403,248 | 403,248 |

The comparison alternates nine 100-game pairs and seven 60-game pairs, using
the same release settings for both engines without PGO or LTO. No thermal gate
is used. Validation overlaps part of the session, and the 240-card run records
88–100% CPU speed limits. Search instruction variation across candidate processes
is about 0.06% at both sizes. All pairs remain in the evidence.
[Instruction counts and conditions](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/thread-event-buffer/instruction-assessment.json),
[source and binary bindings](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/thread-event-buffer/metadata.json).

This is a measured reduction in work, **not an established CPU speedup**. Observed
paired CPU ratios are 1.022×/0.989×; the 240-card Cantrip control also shifts.
The after-change Search/Cantrip cycle ratios are still 2.014×/1.723× under these
conditions. Fewer instructions alone cannot establish throughput parity.

Three allocator rounds of 20 games show 7,386/7,384 Search calls per game after
the change. Production allocation totals are identical. Fresh Search trace
totals fall from 7,903 calls and 1,976,610 bytes to 7,639 and 1,573,362; the
boundary-staging site falls from 256 to 34 calls. The Search batch peak falls
8,928 bytes. Eight fresh 512-game processes remain stable from games 256 to 512:
Search retains 5,952 additional requested bytes per thread, while Production is
unchanged. The cap is 15,872 bytes per thread on this build, not per retained
engine. These are requested heap measurements, not RSS or allocator overhead.
[Allocation assessment](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/thread-event-buffer/allocation-assessment.json),
[retained memory](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/thread-event-buffer/retained-memory-summary.json).

All 35 targeted native tests and 836 state/event fingerprints pass. Three pool
tests repeat successfully after test-only Clippy repairs; final formatting and
workspace/harness all-target Clippy pass. Coverage includes overlapping engines,
thread isolation, oversized disposal, normal-mode rollback, event reduction,
resumed boundaries and owned search execution. The default executable verifies
the game with instruction and allocator counters disabled.
[Validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/thread-event-buffer/validation-assessment.json).
Retain the bounded pool for its instruction and allocation reductions; leave
clean throughput validation and CPU parity open.

## Process instruction counts and memo work

The optional harness `instruction-counts` feature reads macOS process-level
retired instructions and cycles around each measured closure. Counter calls
sit outside the elapsed-time interval. Raw-game counts exclude preparation,
initial clones and final-state assertions, and include work charged to the
process and counter/clock overhead. Unsupported or non-increasing readings
produce null fields. The ordinary engine has no added instrumentation.
Both engines retain the same release settings, without PGO or LTO.
[Usage and scope](README.md#instruction-counts-under-load),
[source and binary bindings](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/process-instruction-counts/metadata.json).

| Pre-buffer `3406c0ba77` runtime | 60 cards | 240 cards | 960 cards |
|---|---:|---:|---:|
| Batch size, games | 100 | 60 | 20 |
| Vizier Search, million instructions/game | 21.675 | 22.931 | 27.889 |
| Cantrip, million instructions/game | 16.921 | 19.844 | 29.989 |
| Search / Cantrip instruction ratio | 1.281× | 1.156× | 0.930× |
| Search / Cantrip observed cycle ratio | 2.070× | 1.863× | 1.457× |

Seven measured rounds follow one discarded warmup round in each process. All
152 priority boundaries and final states verify. These runs deliberately use
no thermal gate, and native tests overlap part of the measurement session.
Within-process instruction coefficients of variation are 0.079%/0.110%/0.307%
for Search and 0.084%/0.104%/0.241% for Cantrip. Additional 60-card batches of
20 and one game demonstrate the need to batch: the single-game Search
coefficient is 1.81%, and its median is higher. This establishes a useful work
metric under load, not a new clean throughput result or a speedup over the
preceding runtime. Preserve all rounds and conditions.
[Raw measurements and assessment](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/process-instruction-counts/assessment.json),
[interpretation and conditions](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/process-instruction-counts/interpretation.json).

The instruction gap is substantially smaller than the observed cycle gap; at
960 cards Search executes fewer instructions and still consumes more cycles.
Instruction reduction alone therefore cannot establish CPU parity. Allocation,
copying, memory locality, atomics and instruction mix remain plausible sources
of cost per instruction. These totals do not identify a particular cache miss
or stall; that requires hardware miss counters or controlled ablations.

Separate feature-gated memo counters cover the five object-keyed tables. Across
20 warmed Search games at each of 60/240/960 cards, every per-game count is
identical: 6,269 lookups, 5,112 direct hits, 898 inherited hits, 259 misses,
8,671 epoch probes, 301 inherited layers, and 17 flattenings over 221 ancestor
layers. All 259 explicitly remembered answers are isolated in this fixture.
The 95.87% hit rate argues against removing the cache because of misses;
inheritance/copying and lookup cost remain candidates. These counts do not
explain unused-library scaling, and the fixture does not exercise remembered
board-dependent answers. The new native regression covers that counter path,
object invalidation, missing epochs and copy-up classification.
[Memo counts](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-work-audit/summary.json),
[scope and assessment](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-work-audit/assessment.json).

All 26 targeted engine tests and two native counter-reader tests pass, as do
workspace Clippy, enabled-feature harness Clippy and both format checks. The
Python summary preserves existing timing/allocation results when instruction
fields are absent. The default ordinary release executable is restored, and
its verified smoke run has null counter fields.
[Validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/process-instruction-counts/validation-assessment.json),
[command ledger](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-work-audit/validation.json).
No cache policy, rule behavior, codec number or rollback policy changes.

## Inline characteristic ID lists

Characteristic ability and keyword lists now use the existing ordered `TypeList`
storage: two inline IDs, with unbounded heap spill. Printed face and token IDs
are collected directly into that storage. Copiable values, current values and
earlier-layer predicates retain order and duplicates; existing rule operations
still own sorting, filtering and deduplication. Callers that require owned
vectors retain that boundary, while the day/night observer borrows its list.
No codec numbers, canonical sequences, memo policies or rollback behavior change.

| Verified allocation change per game | Search | Production |
|---|---:|---:|
| Calls removed, at both deck sizes | 370 | 972 |
| Requested bytes removed, at both deck sizes | 1,480 | 3,888 |
| Peak extra live-byte change, 20-game batch | +176 | −7,564 |

Three rounds of 20 warmed games yield 7,650/7,648 Search allocation calls at
60/240 cards, versus 8,020/8,018 before. The fresh Search/60 trace falls from
8,273 to 7,903 calls; its entire size-histogram difference is 370 fewer four-byte
allocations. All 233 allocations attributed to `values_for_card_like` disappear.
The requested-byte reduction is small; allocation-call reduction does not prove
a CPU speedup.
[Counts](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/characteristic-id-lists/allocation-summary.json),
[stack attribution](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/characteristic-id-lists/allocation-attribution.json),
[size histogram](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/characteristic-id-lists/allocation-size-delta.json).

The storage diagnostic verifies construction and cloning at nine lengths through
1,025 IDs. Lists up to two IDs allocate nothing; larger lists have the same
measured allocation size as vector clones. Both list headers are 24 bytes with
8-byte alignment on this build. Eight fresh 512-game processes are stable from
games 256 to 512. After accounting for the one-byte executable-name difference,
held heap is 728 bytes lower in Search and 976 bytes lower in Production. These
totals include the surviving transcript and thread-local caches, not a general
per-position footprint. The small Search batch-peak increase is retained above.
[Storage diagnostic](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/characteristic-id-lists/storage-diagnostic.json),
[memory scope and raw totals](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/characteristic-id-lists/retained-memory-summary.json).

All 112 targeted native tests and 836 state/event fingerprints pass, along with
workspace/harness Clippy and formatting. Coverage includes copies and merged
permanents, face-down and day/night behavior, duplicate trigger instances,
semantic snapshot limits, memo forks, wire round-trips and copy/LKI checkpoints.
Native tests preceded spelling-only lint fixes; both patches are preserved and
the final source is bound to the release binaries and Clippy results.
[Validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/characteristic-id-lists/validation-assessment.json),
[source and binary bindings](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/characteristic-id-lists/metadata.json).

**CPU improvement remains unverified.** The first paired attempt recorded 95%
CPU speed limits at 60 cards and 71–73% at 240 cards. The follow-up refused to
start after 31 thermal checks. Keep all samples without promoting their apparent
speedups to evidence. Disk exhaustion during subsequent report processing was
resolved by losslessly archiving earlier executables; every raw JSON file was
then checked. Both engines still use ordinary release settings without PGO or LTO.
[First attempt and conditions](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/characteristic-id-lists/first-attempt/cpu-assessment.json),
[repeat gate and decision](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/characteristic-id-lists/disposition.json).

A third paired attempt started when the host recovered, but both deck sizes
subsequently throttled: recorded speed limits reach 66% at 60 cards and 73%
at 240. Its Search paired CPU ratios are 0.903×/0.985×, with unchanged Cantrip
controls of 0.964×/0.961×. This attempt establishes neither a gain nor a clean
regression. Every pair is retained; no unthrottled subset is selected.
[Third attempt](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/characteristic-id-lists/third-attempt/cpu-assessment.json).
Use instruction counts for subsequent work comparisons instead of waiting on
another thermal gate; final throughput validation remains required.

Retain the verified allocation reduction and keep a clean CPU comparison open.
The last clean 2.03×/1.84× comparison below measures the preceding `c53d5d84e1`
runtime, not this change. The candidate hardware capture has 42,011
execution-rooted samples: boundary staging remains about 28.4%, characteristic
queries and memo handling 11.6%, and allocator frames 16.6%. These inclusive
shares overlap and are attribution, not throughput measurements. Parity remains
open; repeated staging work and cache maintenance remain larger targets.
[Cycle attribution](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/characteristic-id-lists/cycle-assessment.json).

## Shared unmodified characteristics trial (rejected)

This trial restored the runtime to **`c53d5d84e1`** before the ID-list change above.
The candidate reused a cached
without-static characteristic result for a full query when the existing absence
proof established equality and power/toughness needed no normalization. It
preserved fresh verification and all modifier fallbacks, adding no cache storage
or epoch policy. Main is already included; no codec numbers changed.
[Source and binary bindings](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/shared-unmodified-characteristics/metadata.json),
[main ancestry](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/shared-unmodified-characteristics/main-integration.json).

The intended saving does not occur in the benchmark. Three rounds of 20 warmed
games have identical allocation counts and requested bytes before and after,
in both Search and Production at both deck sizes. Fresh Search/60-card traces
are also identical at **8,273 calls / 1,978,090 requested bytes**, including
415 calls beneath full characteristic queries and 233 four-byte allocations
in `values_for_card_like`. The targeted reuse test passes, but that does not
establish useful reuse in these games.
[Allocation counts](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/shared-unmodified-characteristics/allocation-summary.json),
[stack attribution](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/shared-unmodified-characteristics/allocation-attribution.json).

| Candidate versus retained baseline | 60 cards | 240 cards |
|---|---:|---:|
| Search CPU median before → candidate, ms/game | 6.205 → 6.152 | 6.744 → 6.325 |
| Median paired Search CPU speedup | 1.009× | 1.018× |
| Search pairs faster | 5/9 | 4/7 |
| Median paired Production CPU speedup | 1.034× | 1.002× |
| Unchanged Cantrip paired CPU control | 1.032× | 0.996× |
| Search allocation-call / requested-byte change | 0 / 0 | 0 / 0 |

Nine alternating 100-game pairs and seven alternating 60-game pairs retain all
samples. Every recorded timing CPU speed limit is 100%; all owned builds and
diagnostics finished first. Both engines use ordinary release settings without
PGO or LTO. Individual pairs vary substantially. Control-normalized paired
Search medians are 0.997×/1.052×; these diagnostics are not corrected timings
or ratios of medians. With no allocation saving and no consistent Search gain,
reject the added cache lookup and reuse path.
[CPU assessment and all pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/shared-unmodified-characteristics/cpu-assessment.json).

All **41 targeted native tests and 836 state/event fingerprints** pass,
including modifier refusal, noncreature normalization, memo verification,
event reduction and search forks. Workspace/harness Clippy and formatting pass.
The candidate patch and tests remain in the evidence. Every crate byte and all
five default benchmark binaries are restored to the baseline. No new hardware
capture or retained-memory run was needed to reject this trial.
[Validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/shared-unmodified-characteristics/validation-assessment.json),
[restoration](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/shared-unmodified-characteristics/disposition.json).

The latest **retained-baseline** CPU medians are **6.205/6.744 ms** versus
Cantrip's **3.052/3.674 ms**, or **2.03×/1.84×**. These measure the same retained
runtime as the preceding session; cross-session differences are not speedups.
CPU parity remains open. Cantrip caches printed characteristics and copies a
fixed-layout value; Vizier still allocates short ability and keyword lists.
Inline storage with unbounded spill is a separate, unimplemented lead that
must preserve ordering, duplicates and canonical sequences.
[Reviewed source and remaining leads](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/shared-unmodified-characteristics/reviewed-leads.json).

## Search event-buffer trial (rejected)

The retained runtime remains **`c53d5d84e1`**. This candidate recycled one empty
committed-event vector across Search commands, capped at 32 slots per engine.
Clones and checkpoint restore started without spare capacity; no event payload,
codec number, hash policy or rollback policy changed. Main was already merged
at `fb1632a494`, before the earlier codec repair, and current local main is an
ancestor of the retained runtime.
[Main integration](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/search-event-buffer/main-integration.json).

| Candidate versus retained baseline | 60 cards | 240 cards |
|---|---:|---:|
| Search CPU median before → candidate, ms/game | 6.029 → 6.079 | 6.854 → 6.652 |
| Median paired Search CPU speedup | 0.996× | 1.002× |
| Search pairs faster | 3/9 | 4/7 |
| Median paired Production CPU speedup | 0.981× | 0.999× |
| Unchanged Cantrip paired CPU control | 1.039× | 1.014× |
| Search allocation-call change/game | −261 | −261 |
| Search requested-byte change/game | −392,832 | −392,832 |
| Search peak extra live-byte change, 20-game batch | +110,112 | +110,112 |

Nine alternating 100-game pairs and seven alternating 60-game pairs retain all
samples. Every recorded timing CPU speed limit is 100%. All owned builds,
tests and profilers finished before timing; the initial gate recovered from
77% to two consecutive 100% readings. Both engines use ordinary release builds
without PGO or LTO. Paired ratios differ from ratios of medians: the lower
240-card candidate median does not imply a consistent paired improvement.
Control-normalized paired Search medians are 0.993×/0.987×, also not evidence
of a gain. Reject the added per-engine capacity and plumbing: Search CPU is
essentially flat, and 60-card Production is slower in eight of nine pairs.
[CPU assessment and all pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/search-event-buffer/cpu-assessment.json).

Three rounds of 20 warmed games confirm 3.25% fewer Search allocation calls
and 20.4%/19.0% less requested traffic. Production and Cantrip allocations are
unchanged. A separate fresh-game allocation trace confirms the same 261-call,
392,832-byte reduction beneath the boundary transaction. Transaction-stage
allocation counts remain unchanged; the saving comes from reusing staging
capacity, not skipping events or reducers.
[Counts](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/search-event-buffer/allocation-summary.json),
[allocation attribution](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/search-event-buffer/allocation-attribution.json).

All eight 512-game memory processes are stable between games 256 and 512.
The transcript's surviving final Search engine holds 5,952 extra empty-buffer
bytes in this fixture; that difference disappears when the transcript is
dropped. Raw before/after totals also differ by one byte because the candidate
binary's argument-path string is shorter. The general cap is 15,872 bytes per
live engine on this build, plus a 24-byte inline vector header. The 20-game
benchmark holds completed engines alive, explaining its higher batch peak.
MCTS also retains reached positions, so this is a per-position cost, not a
single per-thread cache. This is not a full MCTS memory benchmark.
[Memory scope, raw results and interpretation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/search-event-buffer/retained-memory-summary.json).

All 836 state/event fingerprints and 34 targeted native tests pass, including
buffer disposal, clone/restore, command rollback, event reduction, history
reconstruction and search forks. Workspace/harness Clippy and formatting pass.
The candidate's patch and tests remain in the evidence; every crate byte and
the five default comparison executables are restored to the baseline.
[Validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/search-event-buffer/validation-assessment.json),
[source and binary bindings](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/search-event-buffer/metadata.json),
[rejection and restoration](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/search-event-buffer/disposition.json).

The candidate hardware capture contains 42,389 execution-rooted samples.
Boundary staging still accounts for 28.0% and event transactions for 11.7%
of sampled cycles; these inclusive shares overlap. The first subsequent gate
observed throttling, so this capture supplies call-stack attribution only.
Residual SHA accounts for 1.72%, with sampled paths through in-flight action
hashing and resume-fence validation. Disabling committed-state hashing does
not remove those local continuation hashes. A bounded per-thread staging
buffer could avoid the rejected per-position cost, but its performance is
unmeasured; neither lead establishes a further improvement.
[Cycle branches](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/search-event-buffer/cycle-assessment.json),
[remaining SHA callers](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/search-event-buffer/sha-callers.json).

The fresh **retained-baseline** measurements are **6.029/6.854 ms** versus
Cantrip's **3.024/3.656 ms**, or **1.99×/1.87×** its CPU time. The runtime is
unchanged from the zone-membership result below; differences between those
sessions are not a new speedup. CPU parity remains open.

## Zone membership copies

Read-only source-position checks now borrow zone membership instead of cloning
the complete list. The shared planner installs each successful membership copy
directly in its ordered map, avoiding a second map construction. Planning still
owns one mutable copy per distinct game/location, removes all departures before
placing successors, and preserves request order, error checks and reducer
admission. Three runtime functions change; no codec, hash profile, state layout,
cache or rollback policy changes.

The change removes **144 allocations/game** in both modes at both deck sizes.
Requested traffic falls by **40,464/63,504 bytes** at 60/240 cards. Search now
uses 8,020/8,018 warmed allocation calls against Cantrip's 4,746. These are
temporary allocation savings, not a smaller retained-state measurement.
A separate fresh-game trace confirms the same 144-call reduction, including
72 fewer allocations beneath position resolution. The hardware profile no
longer contains its redundant map-conversion branch; total position-resolution
share falls from 1.408% to 1.016% of execution-rooted sampled cycles. Relative
profile shares from separate captures are not throughput measurements.
[Allocation counts](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/zone-membership-copies/allocation-summary.json),
[allocation stacks](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/zone-membership-copies/allocation-attribution.json),
[hardware-cycle branches](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/zone-membership-copies/cycle-comparison.json).

| Ordinary-release CPU comparison | 60 cards | 240 cards |
|---|---:|---:|
| Search median before → after, ms/game | 6.331 → 6.248 | 6.519 → 6.262 |
| Median paired Search speedup | 1.058× | 1.043× |
| Search pairs faster | 6/9 | 5/7 |
| Median paired Production speedup | 1.012× | 0.997× |
| Unchanged Cantrip paired control | 1.005× | 1.040× |
| Candidate Cantrip median, ms/game | 2.946 | 3.666 |
| Candidate Search / Cantrip CPU ratio | **2.12×** | **1.71×** |

Nine alternating 100-game pairs and seven alternating 60-game pairs retain all
samples. All recorded timing speed limits are 100%; one-minute loads range
from 3.20–5.21 and 2.96–4.75. Compilation briefly throttled the machine earlier,
but every owned build, test and profiler finished before timing, and each size
started after two consecutive 100% readings. Neither engine uses PGO or LTO.
Paired speedups differ from ratios of medians. The 60-card result favors the
change beyond its control, while the 240-card gain tracks Cantrip and does not
establish an independent CPU improvement. Production paired medians are
approximately flat. Retain the simpler code and proven allocation reduction;
do not infer a uniform 4–6% gain. CPU parity remains open.
[CPU assessment and individual pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/zone-membership-copies/cpu-assessment.json).

All 836 state/event fingerprint pairs match. The 51 targeted native tests pass,
including 10 shared-planner, 16 Magic transition and 20 event-reducer checks.
They cover simultaneous placement, container/game scoping, stale and
missing membership, failure atomicity, last-known information, replay and
restore. Every benchmark process verifies the complete game, 152 matched
priority boundaries and undo/redo. Workspace/harness Clippy and formatting
pass; this is not a complete workspace test run.
[Validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/zone-membership-copies/validation.json),
[source and binary bindings](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/zone-membership-copies/metadata.json),
[retained disposition](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/zone-membership-copies/disposition.json).

## Lazy memo tables trial (rejected)

This trial left runtime **`9680676f57`** unchanged. Its then-current unthrottled
comparison remains **2.07×/1.80× Cantrip's Search CPU time** at 60/240 cards,
reported in the replacement-planning section below. The new trial does not
establish a further gain.

A fresh hardware-cycle capture of that runtime contains 42,407 samples rooted
in submission and search-history disposal. Memo inheritance accounts for 4.26%
of execution cycles, including about 2.89% in insertion. The candidate keeps
inheritance metadata inline and puts the six answer-table headers behind an
optional owned pointer. Tables are allocated when populated or flattened, and
their storage is reused on eviction. FIFO order, the 256-epoch limit, the
small-table recycling limit, dependency invalidation and fork identity remain
unchanged. This differs from the earlier slot trials: it reduces the table
headers moved during insertion and the outer map's value size.
[Retained-runtime cycle branches](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/post-replacement-profile/staging-branches.json).

| Candidate versus retained baseline | 60 cards | 240 cards |
|---|---:|---:|
| Median paired Search CPU speedup | 0.951× | 1.048× |
| Search pairs faster | 4/9 | 5/7 |
| Median paired Production CPU speedup | 1.009× | 1.010× |
| Unchanged-source Cantrip paired CPU control | 0.977× | 1.048× |
| Recorded CPU speed limits | 97–100% | 100% |
| Warmed allocation-call / requested-byte change | 0 / 0 | 0 / 0 |

The comparisons alternate preserved ordinary-release binaries: nine 100-game
pairs at 60 cards and seven 60-game pairs at 240 cards. Neither engine uses PGO
or LTO. No owned compiler, test or profiler overlaps timing. Each size starts
after two consecutive 100% CPU speed-limit readings; the 60-card session later
records minor throttling. Every sample is retained. The 240-card Search gain
accompanies the same-sized unchanged Cantrip control shift, and the 60-card
result is unfavorable. Paired control-normalized medians are 0.991×/1.010×;
they are diagnostics, not corrected measurements or evidence of a reliable gain.
[CPU assessment](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-lazy-tables/cpu-assessment.json).

Three rounds of 20 warmed games have identical allocation counts, requested
bytes and peak extra live bytes in both modes and deck sizes. A separate fresh
Search game adds 49 memo allocations and 9,408 requested bytes. Four candidate
processes execute 512 verified games each; all have identical retained live
requested bytes at games 256 and 512. That is a candidate stability check,
not a before/after retained-memory reduction measurement.
[Allocation comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-lazy-tables/allocation-summary.json),
[stack attribution](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-lazy-tables/allocation-attribution.json),
[retained-memory observations](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-lazy-tables/retained-memory-summary.json).

The candidate cycle capture puts memo inheritance at 3.95% and memory copying
at 4.64%, versus 4.26% and 5.12% before. These are relative shares from separate
captures, not isolated cost savings. They do not override the whole-game result.
[Cycle attribution comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-lazy-tables/cycle-comparison.json).

Reject the trial: no consistent Search CPU gain is demonstrated, warmed
allocations do not fall, and the initial memo allocations increase. Both changed
Rust files are restored byte-for-byte; the entire crates tree matches
`9680676f57`. All 42 candidate native regressions, 836 state/event fingerprints,
full-game and undo/redo checks, formatting and workspace/harness Clippy passed.
This was not a complete workspace test run.
[Validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-lazy-tables/validation.json),
[source/binary bindings](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-lazy-tables/metadata.json),
[restoration proof](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-lazy-tables/disposition.json).

The fresh retained-runtime breakdown attributes about 6.05% of execution cycles
to event reduction beneath transaction staging. Zone-batch application and
card-draw application account for 2.75% and 0.83% respectively within that
branch. Inspect transition validation and reference maintenance next; further
memo storage layout changes have not established a gain.
[Reducer branches](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/post-replacement-profile/reducer-branches.json).

## Replacement planning absence guards

Life replacement now returns the unchanged plan when its four event sections
contain no positive life change in the queried game. Discard replacement skips
hand snapshots and placement queries when neither effect-discard requests nor
random-discard instructions are present. It still rejects a foreign cursor and
unused placement answers or random witnesses. Applicable replacement paths,
event order, transaction rollback and codecs are unchanged.

| Warmed allocations per game | 60 cards, before → after | 240 cards, before → after |
|---|---:|---:|
| Vizier Search | 8,381.10 → 8,164.20 | 8,379.15 → 8,162.25 |
| Vizier Production | 15,660.05 → 15,443.00 | 15,654.05 → 15,437.00 |
| Cantrip | 4,746 → 4,746 | 4,746 → 4,746 |

The change saves about **217 allocations and 60 KB of requested bytes per
game**, or **2.6% of Search allocation calls**, in three rounds of 20 warmed
games. Compilation overlapped these allocation runs; their timings are excluded.
[Allocation comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/replacement-plan-absence/allocation-summary.json).

A separate one-game allocation-stack capture falls from 8,634 calls and
2,079,034 requested bytes to 8,417 calls and 2,018,554 bytes. Life replacement
falls from 69 allocations to zero; discard planner construction falls from 148
to zero. The 38 result-box allocations remain. Boundary event staging retains
the same 2,018 inclusive allocation calls: this removes planner work rather than
shifting its allocations to staging. Inclusive stack groups overlap and these
fresh-game counts differ from the warmed measurements above.
[Before attribution](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/replacement-plan-absence/baseline-planner-allocations.json),
[after attribution](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/replacement-plan-absence/candidate-planner-allocations.json).

Nine alternating 100-game pairs at 60 cards and seven 60-game pairs at 240 cards
compare preserved ordinary-release binaries. Both engines use the same release
settings without PGO or LTO. Two consecutive 100% CPU speed-limit readings gate
each size, and all recorded limits during timing are 100%. No owned compiler,
test or profiler overlaps timing.

| CPU comparison | 60 cards | 240 cards |
|---|---:|---:|
| Search median CPU ms/game, before → after | 6.762 → 6.368 | 7.716 → 6.964 |
| Median paired Search CPU speedup | 1.071× | 1.076× |
| Search pairs faster | 8/9 | 6/7 |
| Median paired Production CPU speedup | 0.991× | 1.003× |
| Unchanged-source Cantrip paired CPU control | 1.009× | 1.021× |
| Candidate Cantrip median CPU ms/game | 3.070 | 3.870 |
| Candidate Search / Cantrip CPU ratio | **2.07×** | **1.80×** |

Retain the guards: Search favors them in 14 of 16 pairs and both sizes, with
fewer allocations and approximately flat Production CPU. The median of paired
ratios differs from the ratio of medians. Individual pairs and the unchanged
Cantrip control still vary; these observations do not establish a precise
universal gain. All benchmark processes verify the same 152 priority boundaries
and full-game and undo/redo results. **CPU parity remains open.**
[CPU assessment and samples](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/replacement-plan-absence/cpu-assessment.json).

All **836 state/event fingerprint pairs** match baseline `9bdb1de418`.
**37 focused native tests** pass, including positive life replacement and
prohibition, Library of Leng choices, random-discard costs and replay, and
game-scope isolation. Two new regressions cover unchanged non-gain event order
and rejection of unused answers, witnesses and a foreign cursor. Workspace
Clippy, all-feature harness Clippy and workspace formatting pass. This is not a
complete workspace test run.
[Validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/replacement-plan-absence/validation.json),
[source and binary bindings](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/replacement-plan-absence/metadata.json).

## Step-trigger allocation reduction

Step-trigger collection now iterates the existing battlefield, graveyard and
exile source lists in their original order. It filters current abilities before
allocating, then sorts and deduplicates only eligible definitions. Instance
expansion still counts repeated independent grants. The change adds no cache,
state field, codec version or execution-mode exception.

| Warmed allocations per game | 60 cards, before → after | 240 cards, before → after |
|---|---:|---:|
| Vizier Search | 9,710.10 → 8,381.10 | 9,708.15 → 8,379.15 |
| Vizier Production | 16,989.05 → 15,660.05 | 16,983.05 → 15,654.05 |
| Cantrip | 4,746 → 4,746 | 4,746 → 4,746 |

Both Vizier modes save **1,329 allocations and 45,912 requested bytes per game**
at both deck sizes, about **13.7% of Search allocation calls**. These medians
cover three rounds of 20 warmed games. Compilation overlapped the allocation
runs, so their timings are excluded. This is temporary-work reduction, not a
smaller semantic game state. See the
[allocation measurements](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/step-trigger-allocations/allocation-summary.json).

Paired ordinary-release comparisons favor the change at both sizes. No PGO or
LTO is used. Nine 100-game pairs at 60 cards and seven 60-game pairs at 240 cards
alternate preserved binaries, after two consecutive 100% CPU speed-limit
readings. No owned compiler, test or profiler overlaps timing, and every recorded
speed limit is 100%.

| CPU comparison | 60 cards | 240 cards |
|---|---:|---:|
| Search median CPU ms/game, before → after | 6.698 → 6.540 | 7.228 → 6.912 |
| Median paired Search CPU speedup | 1.055× | 1.046× |
| Search pairs faster | 7/9 | 5/7 |
| Median paired Production CPU speedup | 1.014× | 1.014× |
| Unchanged-source Cantrip paired CPU control | 1.015× | 0.994× |
| Candidate Cantrip median CPU ms/game | 3.033 | 3.790 |
| Candidate Search / Cantrip CPU ratio | **2.16×** | **1.82×** |

The median of paired ratios differs from the ratio of medians. Individual pairs
and the unchanged Cantrip control still vary, so the paired medians are observed
results, not a precise universal gain. Retain this small change: allocations
fall deterministically, validation passes, and Search favors it in both sizes.
**CPU parity remains open.**
[CPU assessment and samples](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/step-trigger-allocations/cpu-assessment.json).

The preserved hardware-cycle capture attributes about 2.49% of execution cycles
to the step-trigger collector, including its callees. The distinct state-trigger
collector accounts for about 0.96% and is unchanged. Allocation-call reduction
alone therefore does not imply a comparable whole-game CPU gain.
[Baseline attribution](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/step-trigger-allocations/baseline-trigger-branches.json).

All **836 state/event fingerprint pairs** match the retained baseline. **40
focused native tests** pass, covering upkeep and granted abilities, trigger
ordering, scoped observations, suspend/rebound and a new regression that two
independent grants produce two upkeep triggers and stack objects. The first
new-test attempt used an unsupported fixture; the corrected fixture passes.
Workspace and all-feature harness Clippy and formatting pass.
The standalone default-feature native-test command also exposes an existing
performance-harness-gated test-helper dependency; the established all-feature
test configuration passes. This is not a complete workspace test run.
[Validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/step-trigger-allocations/validation.json),
[source and binary bindings](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/step-trigger-allocations/metadata.json).

## In-place memo storage trial (rejected)

The corrected-trace baseline `5c579bfae0` remains the runtime. A fresh paired
session measures its Search CPU at **6.500/7.000 ms per game** versus Cantrip at
**2.985/3.719 ms**, or **2.18×/1.88×**, for 60/240-card decks. Both sizes use the
same 152 verified priority boundaries. Every recorded CPU speed limit is 100%.
These are new observations of the retained code, not a speedup over the prior
session. Parity remains open.

The staging breakdown of the preserved optimized cycle capture attributes
about 5.69% of execution cycles to event reduction beneath `EventTransaction::stage`
and 4.03% to its memo-renewal branch. Memo insertion accounts for about 2.58%
beneath inheritance. This suggested avoiding movement of the memo's six cache
tables during epoch insertion. The candidate keeps all 256 epochs in reusable
slots, including the newest, and clears the evicted slot in place. FIFO order,
fork identity, invalidation, table-recycling limits and verification stay intact.
The earlier rejected `cc5572c706` experiment still moved the newest memo and
predated small-table recycling; this candidate removes those moves too.
[Staging branches](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-inplace-trial/baseline-staging-branches.json).

| Candidate versus retained baseline | 60 cards | 240 cards |
|---|---:|---:|
| Median paired Search CPU speedup | 0.976× | 1.007× |
| Search pairs faster | 3/9 | 4/7 |
| Median paired Production CPU speedup | 0.981× | 0.990× |
| Unchanged-source Cantrip CPU control | 0.978× | 0.997× |
| Warmed allocation-call / requested-byte change | 0 / 0 | 0 / 0 |

The runs alternate preserved binaries for nine 100-game pairs at 60 cards and
seven 60-game pairs at 240 cards. Two consecutive 100% CPU speed-limit readings
gate each size. No owned compiler, test or profiler overlaps timing. Substantial
sample variation remains, including in the Cantrip control. Median paired
ratios differ from ratios of medians; neither the favorable candidate absolute
median at 60 cards nor control-normalized ratios establish a reliable gain.

Reject the trial: Search is mixed, both Production paired medians are slower,
and allocations provide no compensating improvement. The two modified source
files are restored byte-for-byte; the entire crates tree matches `5c579bfae0`.
The candidate's 41 focused native tests, 836 fingerprint pairs, full-game and
undo/redo checks, workspace/harness Clippy and formatting passed. No complete
workspace test run is claimed. Its patch, executable bindings, every timing pair
and validation logs remain available in the
[assessment](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-inplace-trial/cpu-assessment.json),
[allocation comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-inplace-trial/allocation-summary.json)
and [restoration proof](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/memo-inplace-trial/disposition.json).
Further work should reduce repeated transition work; memo storage layout has
not established a CPU gain in either slot experiment.

## Combat repair and hot-path follow-up

Main `2c964f26c2` was merged as `fb1632a494` before changing codec numbers.
The new measurements use that integrated runtime and the corrected combat
trace. The older call-stack investigation below remains evidence for its
original runtime and transcript.

The engine now retains `CombatState::had_attackers` when a creature is declared
or enters attacking. Removing the final attacker preserves the flag. A combat
with no such participation skips blockers and combat damage after the attacker
priority window, then takes the ordinary end-of-combat path, including its
priority window and effect expiration. The reducer rejects attempts to erase
the history. Checkpoints, identity mapping and canonical hashing retain it.

Both benchmark transcripts now start at first main. Cantrip executes its four
opening passes during preparation, retaining its original request IDs. An
untimed typed trace check compares all **152 scripted priority-pass boundaries**
by turn, step and player. Vizier uses **208 submissions** and Cantrip **182
answers**, versus the old 243/186. Different payment and declaration APIs still
explain the remaining command-count difference; compare completed games.

The further hot-path changes are deliberately conditional:

- Controller-change watchers skip traversal when no effects exist, and skip
  collection when the prior snapshot contains no watched controller.
- Transaction cursor commit renews its memo epoch once after the write. The
  cursor reducer reads no derived values; staged-event scratch epochs and
  rollback invalidation are preserved.
- A characteristic memo miss can return the normalized base only when there
  are no counters, designations, cast markers, effects, attachments, local
  static abilities or indexed static sources. Checked memo verification
  disables this shortcut and uses the complete evaluator.
- The attachment step-trigger helper borrows shared characteristic results.

The preserved baseline already includes the combat repair, so before/after
performance comparisons isolate these hot-path edits. All **836 state/event
fingerprint pairs** match across both modes and both deck sizes. The release
smoke runs also pass full-game and branch undo/redo checks and the 152-boundary
comparison at both sizes. Neither PGO nor LTO is used.

The warmed allocation runs save approximately **15 allocation calls per game**
in each Vizier mode and deck size. Cantrip stays at 4,746 calls. This is a small
allocation reduction, not evidence that the remaining CPU gap is closed.
Requested-byte and batch-peak changes vary with memo-table reuse; retain the
individual rounds rather than attributing every byte difference to a smaller
state. These allocator builds ran with other owned work active and their times
are excluded. See the [counts](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/post-merge-fixes/allocations-summary.json)
and [binary/source bindings](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/post-merge-fixes/optimized-build.json).

The instrumented follow-up records the same work at 60 and 240 cards: 134 of
183 characteristic derivations use the base shortcut, with 190 boundary
transactions, 524 event stages, 1,384 memo renewals and 6,071 submission memo
lookups. These counters exclude preparation and a warmup game. They demonstrate
that the shortcut is exercised, not its CPU benefit. The
[60-card counters](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/post-merge-fixes/work-counters-60.json) and
[240-card counters](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/post-merge-fixes/work-counters-240.json)
retain per-command and per-site detail.

Fresh hardware-cycle captures sharpen the observer finding: the direct
controller-snapshot and collection helper frames together account for about
0.48% of baseline execution cycles and 0.16% after the shortcuts. The enclosing
staging wrapper still accounts for roughly 14–15%. Most of that wrapper's cost
belongs to the transaction and event work beneath it. One capture per build
under host load is attribution evidence; changes in these percentages are not
whole-game speedups. See the [cycle summary](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/post-merge-fixes/cycles-summary.json).
The first attempts produced empty exports because Instruments attached too
late; they are excluded, and the successful repeats allow more startup time.

Four alternating-process comparisons use 20 warmed games per sample and the
same preserved binaries. The baseline already has the combat repair. Both
revision labels resolve to the merge commit; the distinct executable hashes
and source patches in the build manifests identify the actual before/after
trees. These are ordinary release builds for both engines.

| Run | Cards | Search CPU ms/game, before → after | Median paired CPU speedup | Recorded CPU speed limits |
|---|---:|---:|---:|---:|
| Initial, 7 pairs | 60 | 6.773 → 6.469 | 1.016× | 71–80% |
| Initial, 7 pairs | 240 | 6.992 → 7.122 | 0.981× | 80–93% |
| Repeat, 9 pairs | 60 | 7.210 → 7.076 | 0.983× | 100% |
| Repeat, 9 pairs | 240 | 10.746 → 10.639 | 1.017× | 55–100% |

The median of paired ratios need not equal the ratio of the two medians.
Search results are mixed and do **not** establish a CPU improvement. Even the
60-card repeat with all recorded speed limits at 100% has substantial variation
between samples. Production's paired medians favor the changes by 0.5–7.7%,
but the varying host conditions also prevent treating that range as a reliable
gain. The repeat candidate Search/Cantrip median ratios are 2.32× at 60 cards
and 2.09× at 240 cards; the latter is throttled. Parity remains open.

The retained changes remove independently verified unnecessary work and save
a small number of allocations. They do not replace the older unthrottled
240-card reference with a new speed claim. Raw samples, conditions and a
compact [timing summary](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/post-merge-fixes/timing-summary.json)
are preserved. The next measured target is transaction/event staging; the
direct watcher helpers are too small to explain the remaining gap.

The compatibility tuple advances together:

| Contract | Previous | Current |
|---|---:|---:|
| State codec | 127 | 128 |
| Event codec | 103 | 104 |
| State hash profile | 106 | 107 |
| Public wire schema, including client validation | 115 | 116 |
| Recipient graph native schema | 191 | 192 |
| Recipient graph codec | 51 | 52 |

Old checkpoints require their pinned runtime. There is no inferred migration:
an empty current attacker vector cannot reveal whether a creature attacked
earlier. Complete-game protocol fixtures now omit the skipped steps; existing
historical hash vectors stay pinned to their historical headers.

Validation covers 174 focused native checks on the optimized runtime, including
the complete characteristic reference comparison, rollback and retained combat
history. The earlier broad combat run passed 248 checks and exposed one stale
Beginning-combat fixture, which was corrected and passed in the later run.
All 461 wire checks pass across the full run and corrected-failure reruns;
client protocol/core and protocol suites pass 26/72/36 checks. The final rules-key
regression distinguishes retained attack history while all six no-combat
benchmark board keys remain unchanged. Workspace Clippy in default and all-feature
configurations, harness Clippy, and formatting checks pass. The
[validation manifest](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/post-merge-fixes/validation.json) retains
the initial failures, their repairs and the rerun logs rather than reporting a
single clean full-workspace test run.

## Call-stack comparison

The October 29 investigation finds extra work in Vizier's transition pipeline
and a correctness mismatch in the benchmark's combat trace. Correct the latter
before treating the raw-game ratio as equivalent legal-boundary work.
The engine source is unchanged: retained runtime `d08e8a0028`, Cantrip
`0c86b29bb9`. All additions are diagnostics and evidence. Neither PGO nor LTO
is used. [Source and binary binding](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/stack-comparison/metadata.json).

### An empty combat currently takes extra rules steps

Both engines reach the checked life totals and battlefield positions, but
Vizier runs blockers and combat damage during turns 1–7, when no creatures
attack. Cantrip skips them. Rule 508.8 requires those steps to be skipped when
no creature was declared or entered attacking. See the
[September 25 Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020260925.txt).

Vizier's `after_attack_declaration` unconditionally opens blockers for
`AttackersDeclared`. The same branch exists on local main. Cantrip's
`turn::next_step` selects end of combat when no attacker was declared in this
fixture. This is a current engine correctness issue, not an overhead introduced
by this investigation. A repair must also cover creatures entering attacking
and attackers leaving combat; checking only the current attacker vector would
be insufficient.

The complete native-command count difference is explained:

| Contribution to Vizier minus Cantrip commands | Count |
|---|---:|
| Passes during the seven extra blockers/damage sequences | +28 |
| Explicit empty attacker declarations | +7 |
| Explicit blocker declarations, including the actual combat | +8 |
| Separate target and payment answers | +18 |
| Cantrip's first-turn upkeep/draw passes before first main | −4 |
| Total | **+57: 243 versus 186** |

Seven blocker declarations plus those 28 passes are **35 submissions in steps
that should be absent**. Explicitly answering an otherwise forced declaration
and splitting a cast into decisions are different API choices; they are not
the same correctness defect. The harness starts Vizier at first main and
Cantrip at first upkeep. Align that starting boundary when refreshing the
comparison too.

Terminal equality and same-engine fingerprints did not detect this discrepancy.
Add a cross-engine turn/step/priority trace check, then rerun after a rules repair.
Do not subtract all 35 commands' time and call it a measured speedup: end-of-combat
work must still execute at the correct boundary.
[Command indexes and decomposition](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/stack-comparison/behavioral-difference.json).

Two 200-game command-timing repeats at each deck size attribute **5.54–5.71%**
of Search command CPU time to these 35 submissions at 60 cards, and
**5.53–5.63%** at 240 cards. These are diagnostic fractions: per-command clocks
add overhead, and the machine throttled during these runs. They suggest the
rules bug explains only a minority of the remaining gap, not its entirety.

All final raw and per-command timing attempts recorded CPU speed limits of
42–51%, so their absolute timings and ratios do **not** replace the earlier
100%-limit reference below. No owned build or profiler overlapped these timing
runs, but other host work continued. Thread CPU time excludes descheduling;
it does not correct throttling or cache contention. Keep the attempted runs
and their conditions as evidence, not a new performance baseline.
[Timing summary](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/stack-comparison/timing-summary.json),
[conditions](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/stack-comparison/timing-conditions.json).

### Hardware cycle attribution

Instruments CPU Profiler recorded **314,298 cycle-weighted samples** in eight
captures: two per engine at each deck size. Both engines use the same preserved
ordinary release executable. No owned compiler, test or other profiler overlaps
capture. The recorded thermal observations report 100% CPU speed limits; other
host work is not controlled.

The analysis selects submission and history-trimming stacks for Vizier and
`Game::answer` for Cantrip. These cover approximately 99% and 96% of the native
profiler loop respectively, excluding its initial-state copies and final engine
disposal. The primary raw timer already excludes those operations. Percentages
below average the two recordings equally and are relative to the selected scope.
They are **inclusive and overlap**, not additive savings estimates.

| Observed path | Vizier 60 / 240 | Cantrip 60 / 240 |
|---|---:|---:|
| Whole boundary transaction, including staging and finalization | 47.0% / 47.5% | Different architecture |
| Initial mutation staging | 34.0% / 34.4% | Different architecture |
| General boundary event staging | 28.7% / 29.2% | Different architecture |
| Boundary rules driver after initial staging | 11.5% / 11.6% | Different architecture |
| State-based derivation/check | 6.8% / 6.8% | 3.1% / 4.6% |
| Full legal priority-option enumeration | Outside Vizier raw timer | 55.7% / 50.1% |
| Allocator frames | 16.7% / 16.6% | 18.0% / 17.2% |
| Characteristic memo maintenance/access | 8.2% / 8.0% | Bare-card path avoids this memo |
| Characteristic query path, including its memo lookups | 7.6% / 7.4% | 13.5% / 12.1% |
| Journal revert | Different path | 5.1% / 4.6% |
| SHA-256 | 1.7% / 1.7% | Not observed |
| IR evaluation | 1.1% / 1.1% | Native card functions |

Cantrip's percentage for characteristics is larger but its total execution
time is much smaller. Percentages alone do not establish which implementation
takes longer. The separate disjoint mechanism partition is retained in the
[comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/stack-comparison/comparison.json), with its
classification precedence stated. Included plus excluded weights exactly equal
the original exports; every immediate-child partition also sums exactly.
Vizier still performs internal availability and payment checks inside submission;
only its full projection/action-list preparation is outside the raw timer.

The most useful call paths are:

```text
Vizier submit
  execute / resume payment or targets
    prepare boundary plan
    run_state_based_transaction
      stage_initial_mutations
        stage_boundary_events_with_buffer
          stage_with_controller_change_watch
            EventTransaction::stage
              apply_event_kind
              memo inheritance
          event observers and follow-up staging
      advance_boundary_slice
    accept outcome / discard search history

Cantrip answer
  validate / resume or revert frame
  run agenda
    act / begin step / resolve / settle
      direct journaled state writes
    priority
      priority_options
        options_offered / cost and target queries
```

Source anchors for this comparison:

- Vizier: `game/command.rs:1143` (boundary event loop),
  `game/command_boundary.rs:283,849` (event staging and transaction driver),
  `state/event_journal.rs:354` (event transaction),
  `state/characteristics.rs:311` (shared derivation), and
  `state/characteristics/memo.rs:321,357` (inheritance and lookup),
  all under `crates/vizier-magic/src`.
- Cantrip: `crates/cantrip-rules/src/layers.rs:402,517` (characteristics and bare
  object path), `crates/cantrip-state/src/state.rs:637,858` (undo logging and
  turn writes), and `crates/cantrip-rules/src/turn.rs:86` (empty-combat skip),
  relative to `../cantrip-rs`.

The controller-watch wrapper is **not** 15.5% optional watcher overhead. At 60
cards its largest child is the actual event stage, approximately 11.4% of all
execution cycles, containing reducer and memo work. Similarly, the 47% boundary
transaction is not 47% state-based checking. The underlying derivation is about
6.8%. These distinctions prevent optimizing a wrapper's name instead of its work.

Payment is also broader than its name suggests: `auto_pay` accounts for about
15%, but roughly 11 percentage points are under `finish_paid_subject`, which
commits the cast. The plan-selection child is under 1%. Replacing the payment
search alone would not remove the full 15%.

The command-level diagnostic agrees on the broad workload distribution:
passes account for approximately 48% of Vizier command CPU time, mana
activations 11%, and cast/target/payment submissions together 29%. These are
native API groups, not directly comparable units to Cantrip's combined cast
answers. Their thermal and clock-overhead caveats are the same as above.

### Repeated work and allocation traffic

The new invocation diagnostic repeats identically in fresh processes and
verifies every game. Per game at either deck size it observes:

- 225 initial boundary transactions and 227 state-based derivation-span entries;
- 594 event-stage invocations, versus 580 committed events;
- 560 general event-observer passes;
- 1,784 memo epoch renewals and 6,360 characteristic-memo lookups;
- 183 full characteristic derivations and 76 controller derivations.

The memo lookups cover multiple query tables, so their ratio to full derivations
is not a cache-hit rate. Staged-event counts also include temporary work rather
than only the committed log. [Work counters](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/stack-comparison/work-summary.json).

The retained primary allocation baseline measures **8,825 versus 4,790 calls**
per 60-card game, but **2.11 MB versus 2.28 MB** requested. Vizier makes many
more small allocations, rather than simply requesting more bytes. At 240 cards
the counts remain 8,823 versus 4,790. These are requested-byte traffic, not RSS.

Separate one-game stack traces find 2,084 allocations / 810,394 requested bytes
under Vizier's general boundary event staging. Its characteristic query path
makes 434 allocations and memo work 489, with overlap between those groups.
Cantrip makes no allocation under `chars_before` in this fixture: its
`Object::Bare` branch uses printed characteristics directly when the object has
no applicable modifications. Its legal-priority-option generation makes 2,439
allocations, showing that choice construction is real work included in its raw
engine timer. These traces have a different cache/setup history from the primary
warmed batch and must not be substituted for its allocation totals.
[Vizier trace summary](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/stack-comparison/allocations-search-60.json),
[Cantrip trace summary](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/stack-comparison/allocations-cantrip-60.json).

The shared-adapter counters observe 8,002 iterator constructions per game.
At 60 cards they visit only 3,945 rows; 5,485 invocations across 56 sites visit
zero rows. Many remaining queries therefore pay repeated dispatch/setup costs
even when there are no candidates. At 240 cards visits grow to 8,265, including
an attack-requirement scan that grows from 960 to 3,840 rows. That is a real
remaining scan lead, but the flat Vizier time across deck sizes makes it a less
compelling explanation for the whole gap than transition overhead.

Cantrip's trigger collection grows from 9.0% to 16.4% of its execution cycles as
unused libraries grow. Its broad zone traversal is visible in `settle::collect_batch`.
The smaller ratio at 240 cards partly reflects Cantrip doing more work too.

### Next changes supported by this evidence

1. Repair empty-combat progression and align the initial comparison boundary.
   Preserve required attacker-step priority, entered-attacking history,
   end-of-combat triggers, expiration and replay behavior. Add phase-trace checks.
2. Reduce repeated event construction, buffer ownership transfers and observer
   setup on the transition path. Reuse a transaction's typed context and
   dispatch only relevant observer families, with reference checks for skipped
   queries. Preserve the reducer and required provenance/rollback contracts.
3. Investigate a proved unchanged-card characteristic path and cheaper memo
   versioning for cursor-only changes. Cantrip's printed-card path and selective
   `chars_epoch` updates are concrete references. Keep fork isolation, event
   expiration, rollback and dependency invalidation exact.
4. Measure cast finalization and mana-ability commits as whole operations before
   pursuing more tiny allocation reductions. The previous boxed-plan experiment
   already showed that fewer allocations do not guarantee lower CPU time.

SHA and the effect interpreter are small in this fixture. Even eliminating
their sampled cost would leave most of the gap. This evidence does not justify
compiling the IR as the next parity project.

These are workload-specific findings, not a proof about layer-heavy or
trigger-heavy games. Hardware cycle sampling was available; `perf` and Valgrind
were not installed. No instructions-retired, IPC, branch-miss or cache-miss
measurement is claimed. The captures cannot establish whether the remaining
instructions are limited by the front end or memory stalls.

The two-engine command diagnostic, work-span counts, and cycle/allocation
summarizers pass package Clippy with warnings denied. Package formatting,
Python syntax, profile accounting and repeated work-count checks pass. Every
measured command-timing game checks its final state, but that does not establish
rules-trace equivalence. No engine crate code changed and no runtime fix is
claimed. [Validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/stack-comparison/verification.json).
The retained [analysis script](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/stack-comparison/analyze-cycles.py)
regenerates the execution-filtered profiles and aggregate comparison from the
compressed XML exports; run it with Python from any working directory.

## Kept runtime and remaining gap

The latest reference without recorded throttling for retained runtime `d08e8a0028` comes from
the baseline side of the rejected boxed-plan trial below. All recorded CPU
speed limits are 100%, with no owned build, test or profiler overlapping timing.

| Retained runtime, thread CPU per game | 60 cards | 240 cards |
|---|---:|---:|
| Vizier Search | 6.878 ms | 6.940 ms |
| Cantrip | 2.999 ms | 3.681 ms |
| Search / Cantrip | 2.29× | 1.89× |

These are 9/7 alternating pairs at 60/240 cards, using 100/60 games per sample.
This refreshes the remaining-gap reference; it does not prove a CPU benefit
from memo recycling against its predecessor.
[Reference and source restoration](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-three-validation/restoration.json).

Runtime `d08e8a0028` clears and reuses small characteristic-memo tables
when their epoch is evicted. FIFO eviction, inheritance, invalidation and the
256-epoch limit are unchanged. Tables with capacity above 16 are released on
eviction. Old answers and parent/depth metadata never enter the new epoch.

| Measurement against `74693fcc70` | 60 cards | 240 cards |
|---|---:|---:|
| Search allocation calls/game, before → after | 9,418 → 8,825 | 9,416 → 8,823 |
| Search calls / requested bytes saved per game | 593 / 111,344 | 593 / 111,344 |
| Production calls / requested bytes saved per game | 589 / 110,224 | 589 / 110,224 |
| Search median paired CPU speedup | 1.013× | 1.033× |
| Unchanged-source Cantrip paired CPU speedup | 1.008× | 0.972× |
| Production median paired CPU speedup | 1.025× | 1.000× |
| Reported CPU speed limits | 86–100% | 68–82% |
| Search increase in peak extra live bytes, two-game batch | 204 | 2,348 |
| Production increase in peak extra live bytes, two-game batch | 2,760 | 2,760 |

Both original comparisons against `74693fcc70` throttle. All 32 timing reports
are retained and independently checked; these small paired medians do not
establish a CPU improvement. Their raw Search/Cantrip ratios are 2.24×/1.95×.
No owned build, test or profiler overlaps timing; allocator builds run separately.
[Measurements](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-two-validation/cpu-assessment.json),
[timing verification](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-two-validation/timing-verification.json).

Recycling retains 269,356 additional requested heap bytes per thread (263 KiB)
in the repeated native-game diagnostic. Both modes and deck sizes agree after
256 games, with identical repeats. Extended Search/60-card and
Production/240-card runs retain exactly that delta through 1,024 games; the
delta is stable from game 128 and total live heap from game 256. Across 24 fresh
processes, all 12,288 games reach the expected final state. Keep the allocation
reduction with this measured memory cost, without claiming a CPU gain.

These totals include memory retained before warmed batch-peak measurement.
They count requested heap bytes on the benchmark thread, not RSS or allocator
overhead. The workload result is not a global cache-memory bound. The capacity
cutoff prevents recycling oversized tables, but does not cap populated tables
in live epochs. Both builds use the same diagnostic and fixtures, differing
only in the memo implementation, and their executable paths have equal length
to avoid argument-storage differences. Source/binary hashes, exact repeat
equality and live-byte plateaus are independently checked; diagnostic Clippy
and formatting pass.
[Retained-memory verification](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-two-retained-memory/verification.json).

All 152 focused tests, 976 state/event fingerprint pairs, enabled-feature test
Clippy, workspace/harness Clippy and formatting pass. The new tests check all six
answer tables, release of retained values, stale-answer refusal and oversized
capacity release. Existing checks cover forks, inheritance, fresh-derivation
agreement, expiration and rollback. No new full MTG or wire suite is claimed.
[Validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-two-validation/verification.json).

The same one-game allocation profile as the preceding revision, without a
separate warmup, falls from 9,419 to 9,077 calls and from 2,244,442 to 2,187,274
requested bytes. Memo-inclusive calls fall from 831 to 489. These savings are
smaller than the warmed harness result; report the scopes separately.
[Allocation profile](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-two-allocation-sites/summary.json).

The fresh Search cycle profile has 47,899 samples. Allocator frames account for
17.24% of sampled cycles, characteristic memo work 8.30%, derivation 7.51%,
SHA 1.55% and IR evaluation 0.96%; these inclusive groups overlap. Boundary
staging accounts for 28.53%, including 11.40% under transaction staging through
the controller-watch wrapper. That whole wrapper is not optional observer cost.
Replacement-plan preparation accounts for 3.30%. The separate allocation trace
shows four successive planners each allocating 38 plan boxes of 336 bytes per
game. This led to the boxed-plan ownership trial below, which was rejected
after timing despite its allocation savings.
[Cycle attribution and candidate](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-two-search-cycles/reviewed-leads.json).

## Boxed-plan ownership trial (rejected)

Runtime `c6d4a38481` passed the existing owned boundary plan through draw-selection,
outside-card and skip-draw replacement queries. Four files changed, with all
rule queries, choice ordering, refusals and transaction behavior preserved.

| Measurement against retained `d08e8a0028` | 60 cards | 240 cards |
|---|---:|---:|
| Search median paired CPU speedup | 1.022× | 0.971× |
| Unchanged-source Cantrip paired CPU speedup | 1.029× | 0.995× |
| Production median paired CPU speedup | 0.967× | 0.948× |
| Search pairs faster | 5/9 | 2/7 |
| Allocation calls saved/game, either mode | 114 | 114 |
| Requested bytes saved/game, either mode | 38,304 | 38,304 |
| Change in batch peak extra live heap bytes, either mode | 0 | 0 |

All CPU speed limits are 100%; no owned build, test or profiler overlaps timing.
The 60-card Search result improves less than the Cantrip control. At 240 cards,
Search is slower, and Production is slower in both paired comparisons. This
does not establish a consistent CPU improvement. Revert the trial in
`48601ffba0`, restoring every crate source and raw benchmark input exactly to
the retained runtime. Preserve all 32 timing reports and the rejected patch.

The candidate passed 69 focused tests, 976 state/event fingerprint pairs and
all five lint/format gates. These cover replacement choices, draw ordering,
game isolation and rollback; no new full MTG or wire suite is claimed. After
restoration, exact source-tree equality reuses the retained runtime's existing
validation rather than claiming a fresh broad rerun.
[Measurements](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-three-validation/cpu-assessment.json),
[independent timing checks](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-three-validation/timing-verification.json),
[validation and decision](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-three-validation/verification.json).

## Earlier change: reusable event buffers

Runtime `74693fcc70` reuses owned event buffers across initial command batches
and final priority staging, and appends history markers without a temporary
one-event vector. Event order, parent/cause provenance and ordinary rollback
remain unchanged.

| Measurement against `a72d4c32ff` | 60 cards | 240 cards |
|---|---:|---:|
| Search median thread CPU/game, after | 7.364 ms | 7.515 ms |
| Cantrip median thread CPU/game, after | 3.152 ms | 3.796 ms |
| Search / Cantrip CPU, after | 2.34× | 1.98× |
| Search allocation calls/game, before → after | 9,526 → 9,418 | 9,524 → 9,416 |
| Allocation calls saved/game, either mode | 108 | 108 |
| Requested bytes saved/game, either mode | 126,480 | 126,480 |
| Search median paired CPU speedup | 0.977× | 0.998× |
| Unchanged-source Cantrip paired CPU speedup | 1.006× | 1.021× |

The initial 60-card result is slower. A separate 15-pair repeat is effectively
flat: Search 1.000×, Cantrip 1.006× and Production 1.007×. It does not reproduce
the 2.3% slowdown and establishes no CPU improvement. Retain this change for
the allocation reduction, without claiming a reduced CPU gap. Search peak extra
live heap bytes are unchanged; Production saves 15,968 bytes at both sizes.
All three runs report 100% CPU speed limits. No owned build, test or profiler
overlaps timing. All 62 timing reports are retained; CPU medians, paired ratios
and separate allocation summaries are independently checked.
[Initial measurements](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-one-validation/cpu-assessment.json),
[repeat](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-one-repeat-validation/verification.json).

All 161 focused tests and 976 state/event fingerprint pairs pass. Coverage
includes single-event and 64-event later batches, exact provenance, history,
empty/stale batch refusal, controller-change watchers, boundary mechanics and
rollback. Workspace/harness Clippy, enabled-feature test Clippy and formatting
pass. No new full MTG or wire suite is claimed.
[Validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-one-validation/verification.json).

A fresh post-timing allocation trace records 9,419 calls and 2,244,442 requested
bytes for one game after preparation, without the allocation harness's separate
warmup. Characteristic memo management accounts for 831 inclusive calls; full
caller inspection identifies 498 hash-table allocations across derived and
without-static answers. Small table reuse on epoch eviction is the next
candidate; it must preserve FIFO eviction, answer invalidation and bounded
retention. Allocation counts alone do not prove a CPU benefit.
[Allocation review](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-one-allocation-sites/reviewed-leads.json).

## Earlier change: borrowed rule and transition snapshots

Runtime `a72d4c32ff` reads shared characteristic results in type, keyword,
untap and land-permission queries. Zone transitions borrow the departure object
while retaining the mutable last-known record copy needed for reference
rebinding. Query scope checks, registry/error order and the reducer are unchanged.

| Measurement against `c9dbec7743` | 60 cards | 240 cards |
|---|---:|---:|
| Search allocation calls/game, before → after | 9,622 → 9,526 | 9,620 → 9,524 |
| Allocation calls saved/game, either mode | 96 | 96 |
| Requested bytes saved/game, either mode | 7,432 | 7,432 |
| Peak extra live heap bytes saved, either mode | 0 | 0 |
| Search median paired CPU speedup | 1.007× | 1.093× |
| Unchanged-source Cantrip paired CPU speedup | 0.969× | 1.021× |
| Production median paired CPU speedup | 0.986× | 1.079× |
| Reported CPU speed limits | 53–77% | 57–100% |

Both timing comparisons throttle, so CPU benefit remains unproven. One-minute
load reaches 32.79 and 8.05 respectively. All 32 timing processes are retained;
paired CPU ratios and instrumented allocation summaries are independently
recomputed from the raw reports. No owned build, test or profiler overlaps
timing. The raw after-run Search/Cantrip ratios are 2.26×/1.91×, but they do not
establish a reduced gap. The last complete comparison without reported
throttling remains `f67852ca8f`, at 2.23×/1.97×.

All 116 focused MTG tests and 976 state/event fingerprint pairs pass. Existing
tests exercise land allowances through control, phasing and zone changes,
untap restrictions, stale and foreign references, departure snapshots, rollback,
replay and recipient roots. Workspace/harness Clippy, enabled-feature test
Clippy and formatting pass. No new full MTG or wire suite is claimed.
[Measurements](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-validation/cpu-assessment.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-validation/verification.json).

The next buffer-reuse investigation must account for the first staged batch
already transferring its buffer to the caller. Later batches and nested staging
still allocate temporary event vectors; the earlier trace attributes 359 direct
boundary-staging allocations and 291,648 requested bytes to that frame, including
inlined work. This is a lead, not a predicted removable total.
[Staging review](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-validation/staging-followup.json).

## Earlier change: inline boundary occurrences

Runtime `c9dbec7743` keeps the six possible turn-boundary occurrences
inline, preserving their order and allowing storage to spill if future boundary
shapes need more entries. The shared game saves 296 allocations and 71,040
requested bytes per game in both modes and at both deck sizes. The temporary
stack value grows; this is an allocation reduction, not a total-memory claim.

| Measurement against `f67852ca8f` | 60 cards | 240 cards |
|---|---:|---:|
| Search allocation calls/game, before → after | 9,918 → 9,622 | 9,916 → 9,620 |
| Allocation calls saved/game, either mode | 296 | 296 |
| Requested bytes saved/game, either mode | 71,040 | 71,040 |
| Search peak extra live heap bytes saved | 0 | 240 |
| Search median paired CPU speedup | 1.035× | 1.035× |
| Unchanged-source Cantrip paired CPU speedup | 1.028× | 1.009× |
| Production median paired CPU speedup | 1.000× | 1.030× |
| Reported CPU speed limits | 100% | 60–100% |

CPU benefit remains unproven. The 60-card control moves similarly to Search,
and the 240-card run throttles, with one-minute load reaching 15.49. Search is
faster in seven of nine and five of seven pairs, but individual ratios vary
widely. All 32 timing processes remain in the evidence; their paired CPU ratios
are independently recomputed. No owned build, test or profiler overlaps timing.
Production peak extra live heap bytes are unchanged. The last complete
comparison without reported throttling remains `f67852ca8f`, at 2.23×/1.97×
Cantrip's Search CPU time; no reduced gap is claimed for this revision.

All 138 focused MTG tests and 976 state/event fingerprint pairs pass. Coverage
includes exact boundary order, unchanged positions, repeated cleanup steps,
mana and duration expiration, scheduled triggers, upkeep payment, game scope,
recipient reconstruction and replay. Workspace/harness Clippy, enabled-feature
test Clippy and formatting pass. No new full MTG or wire suite is claimed.
[Measurements](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-nine-validation/cpu-assessment.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-nine-validation/verification.json).

After timing finished, the default Instruments CPU Counters template completed
a Search capture. Its exported inventory contains timing and scheduling tables
but no labeled instruction, branch-miss or cache-miss counter tables or explicit
PMC event selections. This supplies no IPC or cache-miss conclusion; it does not
establish a hardware limitation. The earlier CPU Profiler capture explicitly
selected `CORE_ACTIVE_CYCLE`. Configure an event set before repeating a matched
counter comparison. Raw trace/environment data stay under ignored `target/`.
[Counter probe](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-nine-counter-probe/assessment.json).

## Earlier change: borrowed payment timing choices

Runtime `f67852ca8f` borrows unchanged payment timing choices. It copies
them only when a required paid-flash election is inserted; existing counts,
including invalid ones, remain for ordinary validation. Additional-cost plans
still own their locked choices. Rollback and hashing policies are unchanged.

| Measurement against `678e5ac35e` | 60 cards | 240 cards |
|---|---:|---:|
| Search median thread CPU/game, after | 7.011 ms | 7.513 ms |
| Cantrip median thread CPU/game, after | 3.145 ms | 3.817 ms |
| Search / Cantrip CPU, after | 2.23× | 1.97× |
| Search median paired CPU speedup | 1.015× | 1.017× |
| Unchanged-source Cantrip paired CPU speedup | 0.995× | 0.999× |
| Production median paired CPU speedup | 1.020× | 1.003× |
| Search allocation calls/game, before → after | 10,030 → 9,918 | 10,028 → 9,916 |
| Allocation calls saved/game, either mode | 112 | 112 |
| Requested bytes saved/game, either mode | 2,912 | 2,912 |

Search is faster in seven of nine and five of seven pairs. Individual samples
vary substantially; these small positive paired medians do not establish a
universal speedup. Peak extra live bytes are unchanged. Reported CPU speed
limits stay at 100%, with one-minute loads of 5.18–10.03 and 4.24–5.43.
No owned build, test or profiler overlaps timing. All 32 timing processes are
retained and their paired CPU ratios independently recomputed. Absolute times
from different sessions do not measure an optimization's effect. Parity remains
open.

All 23 focused MTG tests and 976 state/event fingerprint pairs pass. The two
new tests cover ordinary and instant timing, absent priority, unchanged inputs,
required elections and preservation of invalid counts. Existing casting tests
exercise payment cancellation, target retention, paid-flash atomicity and
recipient roots. Workspace/harness Clippy, enabled-feature test Clippy and
formatting pass. No new full MTG or wire suite is claimed.
[Measurements](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-eight-validation/cpu-assessment.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-eight-validation/verification.json).

The preceding allocation trace predicted the exact saving: 96 copies in cost
queries and 16 in payment suspension; another 16 create owned cost plans.
Its cycle profile still attributes substantial work to event staging, allocation
and memo renewal. The watcher includes event application: its full inclusive
cost is not the cost of optional mechanic observers. Read-only characteristic
queries in `turn_queries.rs` and temporary boundary-occurrence vectors remain
concrete allocation leads. Neither is changed by this revision.
[Allocation review](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-eight-allocation-sites/reviewed-leads.json),
[cycle attribution](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-eight-search-cycles/caller-branches.json).

## Earlier change: direct payment matching

Runtime `678e5ac35e` narrows upkeep-history and next-turn phase-in
selection to the existing game-local designation index. Its lower traversal
counts are verified below, but both paired timing runs encountered substantial
CPU throttling. They do not establish a speedup or a reduced Cantrip gap.
Before the current comparison, `252af464e6` was the latest CPU comparison with
reported speed limits at 100% throughout; its results follow.

Runtime `252af464e6` avoids residual-search scratch allocation when a payment
has a direct match, no eligible initial edge, or no remaining capacity. Direct
matches keep the original pool-order choice; other cases retain the original
unbounded BFS. Input validation, exact paid/unpaid output and reassignment order
are unchanged.

| Measurement against `ce70f5f114` | 60 cards | 240 cards |
|---|---:|---:|
| Search median paired CPU speedup | 1.097× | 1.012× |
| Unchanged-source Cantrip paired CPU speedup | 0.976× | 0.972× |
| Production median paired CPU speedup | 1.020× | 1.001× |
| Search / Cantrip CPU, after | 2.30× | 1.92× |
| Search allocation calls/game, before → after | 10,342 → 10,030 | 10,340 → 10,028 |
| Allocation calls saved/game, either mode | 312 | 312 |
| Requested bytes saved/game, either mode | 4,432 | 4,432 |

Search is faster in six of nine and four of seven pairs. Peak extra live bytes
and native layouts are unchanged. The CPU samples vary substantially; these
results support retaining the allocation reduction, not a universal 9.7% gain.
All pairs remain in the evidence. CPU speed limits stay at 100%, with one-minute
loads of 3.19–4.83 and 2.40–3.08. No owned build, test or profiler overlaps timing.
Absolute times across sessions do not measure an optimization's effect. CPU
parity remains open.

All 201 engine library tests and 976 state/event fingerprint pairs pass. New
tests compare exact payment plans against the frozen original matcher for
297,984 small inputs, plus malformed inputs, quantity extremes, duplicate edges
and a 65-unit residual chain. A separate 16-case diagnostic checks allocation
traffic through 1,025 resource units. Workspace/harness all-target Clippy and
formatting pass. No new full MTG or wire suite is claimed.
[Measurements](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-five-validation/cpu-assessment.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-five-validation/verification.json).

## Narrower upkeep and phase-in selection

Runtime `678e5ac35e` uses sorted designation candidates from the selected game.
Upkeep removal allocates replacement designations only when a marker expires.
Checked execution retains independent complete scans and compares the exact
ordered mutations. The existing reducer, rollback and hashing policies remain
unchanged.

| Shared-adapter visits per Search game | 60 cards | 240 cards | 960 cards |
|---|---:|---:|---:|
| Before | 5,865 | 15,945 | 56,265 |
| After | 3,945 | 8,265 | 25,545 |
| Removed by these two queries | 1,920 | 7,680 | 30,720 |

Each query still runs eight times in the same 243-command game. Neither has
marked candidates in that transcript; dedicated counters make this explicit.
All pre-existing rules-work counters are unchanged. A separate test with four
marked objects holds candidate visits constant as unused libraries grow through
0, 32 and 240 cards. Cold index construction and fallback after a lost change
log can still scan the game.

Two complete paired comparisons use the preserved `0a53bed5c8` baseline and
the same nine/seven pairs at 60/240 cards. The first reports Search CPU ratios
of 0.989×/1.024×, and the independent repeat reports 1.018×/1.122×. These are
inconclusive: reported CPU speed limits range from 57–100%/53–100% in the first
run and 71–100%/55–100% in the repeat. The repeat began after two 100% readings
more than a minute apart, but throttling returned. One-minute load peaks reach
25.45 and 17.73 respectively. All samples and power observations are retained;
none is selected out. No owned build, test or profiler overlaps timing.
Allocation calls, requested bytes and peak extra live bytes are identical to
the baseline in both modes and at both sizes.

All 35 focused MTG tests pass, including seven new tests for exact selection,
ordering, restore, forks, rollback, reused IDs, selected-game scope and warm
complexity. Both scan-feature configurations match all 976 baseline state/event
fingerprints. Required workspace and harness Clippy and formatting pass. No
new full MTG or wire suite is claimed. Keep the narrower selection with its CPU
benefit unproven; CPU parity remains open. The attack-requirement query is the
largest remaining repeated scan in this workload. Allocation and event-staging
cost still require profiling rather than assuming scan counts explain the gap.
[Work counts](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-seven-scans/comparison.json),
[first timing](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-seven-validation/cpu-assessment.json),
[repeat timing](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-seven-validation/repeat-cpu-assessment.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-seven-validation/verification.json).

## Scope relative to main

At runtime `678e5ac35e`, the branch contains 86 commits beyond local main
`9305a2dd64`. Its committed Rust diff covers 240 files, including 58 test-named
files, with 6,592 added and 1,131 removed lines. Most changes are in MTG runtime;
shared core/content types and wire adapters also change. Storage, cache and
allocation improvements affect ordinary engine builds, while diagnostics and
the undo experiment have separate features. Saved benchmark evidence accounts
for 3,013 files and about 97% of all added lines.

The last-fetched `origin/main` at `6dd2a67596` has 141 commits absent from this
branch and overlaps 24 Rust paths. A virtual merge reports two text conflicts:
`game/triggers_step.rs` and `game/umbra_armor.rs`. The probe leaves the branch,
index and working tree unchanged. It is not compilation or semantic validation
of the combined changes; new callers of changed storage types and new mutation
paths still need integration checks. No network fetch or main integration was
performed for this assessment.
[Diff scope](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-seven-validation/branch-scope.json),
[virtual merge](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-seven-validation/virtual-merge.json).

## Caller-attributed scan coverage

Diagnostic `dfa6e95f10` attributes shared state traversal to source
locations, collection families, row kinds and game/match scopes. It counts
actual visits through early exits, including macro-generated adapters and
deferred game selection. The default harness excludes the feature. These are
work counts, not CPU measurements. The latest reliable CPU comparison and the
newer throttled attempts are distinguished above.

The same 243-command Search game observes 68 site/scope combinations and 8,018
traversal invocations per game at each size. Visits grow from 5,865 at 60 cards
to 15,945 at 240 and 56,265 at 960. Three repeated scans account for most of the
growth:

| Rows visited per game | 60 cards | 240 cards | 960 cards |
|---|---:|---:|---:|
| Upkeep combat-history cleanup | 960 | 3,840 | 15,360 |
| Intrinsic attack requirements | 960 | 3,840 | 15,360 |
| Next-turn phase-in markers | 960 | 3,840 | 15,360 |

Each executes eight times per game while unused library size grows. The older
rules-work counters reveal only initial static-source scanning as a growing
counter; the new adapters expose these repeated sweeps. Four other growing
sites perform one traversal each: three initial index passes and the
colorless-damage-source query. Existing designation candidates are the next
lead for cleanup and phase-in; permanent membership needs review for attack
requirements. Individual CPU benefit is not yet established.

Three measured games after a warmup pass exact final-state assertions at every
size. All 976 fingerprints match with the feature enabled and disabled. The
focused suite passes 91 tests, including nine new counter tests and storage,
scope, subgame and rollback coverage. Workspace Clippy, enabled-feature MTG test
Clippy, harness all-target Clippy and formatting pass. No new full MTG or wire
suite is claimed. Fifty-six observed sites visit zero rows in this game;
mechanic-specific workloads, direct collection traversal and copies remain
coverage gaps.
[Counts and coverage](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-six-scans/assessment.json),
[reviewed targets](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-six-scans/reviewed-leads.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-six-validation/verification.json).

## Earlier change: inline type lists

Runtime `ce70f5f114` keeps short type lists inline while larger lists retain
unbounded spill and exact-length clone allocations. TypeLine and enclosing
native state/event headers are unchanged. The 976 state/event fingerprint
pairs remain identical to `6ecb9261d8`.

| Measurement against `6ecb9261d8` | 60 cards | 240 cards |
|---|---:|---:|
| Search median paired CPU speedup | 1.003× | 1.027× |
| Unchanged-source Cantrip paired CPU speedup | 0.992× | 0.985× |
| Production median paired CPU speedup | 1.009× | 1.007× |
| Search / Cantrip CPU, after | 2.14× | 2.02× |
| Search allocation calls/game, before → after | 11,523 → 10,342 | 11,521 → 10,340 |
| Search requested bytes saved/game | 4,724 | 4,724 |
| Production allocation calls saved/game | 2,497 | 2,497 |
| Production requested bytes saved/game | 9,988 | 9,988 |

Search is faster in five of nine and four of seven pairs. The CPU changes are
small and mixed; the measured benefit is fewer allocations. Search peak extra
live bytes rise by 68/524; Production peak falls by 1,756 at both sizes. All
samples are retained, speed limits stay at 100%, and no owned build, test or
profiler overlaps timing. Absolute times across sessions are not evidence of
an optimization's effect. CPU parity remains open.

Validation passes 154 content library tests, 67 focused compiler tests, 460
wire library tests (1,440 generated graph round trips), 210 focused MTG tests, formatting,
and workspace/harness all-target Clippy. The allocation diagnostic covers inline
and spilled lists through 1,025 IDs. No new full MTG suite is claimed.
[Measurements](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-three-validation/cpu-assessment.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-three-validation/verification.json).

## Direct type-list copy refinement (rejected)

Candidate `80774e62e5` uses the `Copy` slice constructor instead of collecting
cloned IDs. Search paired CPU results are 0.989×/0.975× at 60/240 cards, against
Cantrip controls of 0.987×/1.022×. Production is 1.055×/1.026×. Allocation calls,
requested bytes and peak extra live bytes are unchanged. The Search result does
not justify retaining the change; `882d4859f6` restores engine and harness
sources exactly to `ce70f5f114`.

All 976 fingerprints, layouts and type-list allocation results match. Three
focused storage/codec tests, workspace/harness Clippy and formatting pass;
broader suites are not rerun for the discarded refinement. All samples remain
in the evidence, with no owned compiler, test or profiler overlapping timing.
[Comparison and restoration](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-four-validation/verification.json).

The separate allocation trace identified payment matching's scratch buffers,
now addressed by `252af464e6`, and an immutable transition snapshot clone that
remains a lead. The trace belongs to the rejected variant and is not CPU timing
evidence.
[Allocation-site review](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-four-allocation-sites/reviewed-leads.json).

## Earlier change: smaller event records

Runtime `6ecb9261d8` boxes the replacement payloads of copy-state, stack-choice,
effect and execution changes. Native event kinds shrink from 560 to 400 bytes;
committed records shrink from 656 to 496 bytes. Both modes and deck sizes still
produce the same 580 committed events. None uses those four variants, so the
shared game gains smaller records without additional box allocations. Other
games that construct or clone those variants pay for their boxes; this benchmark
does not establish their CPU tradeoff.

Compared with the preserved `b5e5d8ca6e` binaries:

| Measurement | 60 cards | 240 cards |
|---|---:|---:|
| Search median thread CPU/game, before → after | 7.886 → 7.738 ms | 8.546 → 7.507 ms |
| Cantrip median thread CPU/game, after | 3.307 ms | 3.931 ms |
| Search / Cantrip, after | 2.34× | 1.91× |
| Search median paired CPU speedup | 1.028× | 1.075× |
| Unchanged-source Cantrip paired CPU speedup | 1.026× | 0.972× |
| Production median paired CPU speedup | 0.995× | 0.992× |
| Search allocation bytes saved/game | 419,680 | 419,680 |
| Production allocation bytes saved/game | 605,280 | 605,280 |
| Production peak extra live bytes saved | 409,600 | 409,600 |

Search is faster in six of nine and five of seven pairs. The 60-card CPU shift
closely tracks the control, so it does not establish a Vizier-specific gain.
The 240-card comparison is more encouraging; Production is slightly slower in
both comparisons. All pairs remain in the evidence. CPU speed limits stay at
100%, with one-minute loads of 7.32–11.92 and 5.75–10.23. All owned builds and
lint checks finish before timing; the test workers start afterwards. No owned
profiler runs during measurement. These under-load results must not be compared
with another session's absolute times as evidence of a change's effect.

Allocation counts are unchanged. Search now requests 2.443/2.610 MB per game,
versus Cantrip's 2.280/2.626 MB, but still makes 11,523/11,521 allocation calls
versus 4,790. The remaining allocation gap is mostly call frequency, and CPU
parity remains open. Search peak extra live bytes fall by 800/1,280.

All 976 state/event fingerprint pairs match the kept baseline. The complete wire
suite passes 460 tests, including 1,440 generated graph round trips; the focused
MTG selection passes 197 tests covering events, copy/stack/effect mutation,
subgames, independent roots and rollback. It includes the affected static-source
fixture with `performance-harness` enabled. This is not a full MTG-suite result.
Formatting, workspace all-target Clippy with the search journal feature, and
harness all-target Clippy pass. Canonical encoding, wire fields and transactional
rollback remain unchanged.
[CPU and allocation assessment](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-two-validation/cpu-assessment.json),
[layout and fingerprint comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-two-validation/semantic-layout-comparison.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-two-validation/verification.json).

## Borrowed effective-ability lookup comparison

Runtime `b5e5d8ca6e` (borrowed effective abilities), compared with `37155e612c`,
has mixed CPU results despite its confirmed allocation savings:

| Measurement | 60 cards | 240 cards |
|---|---:|---:|
| Search median thread CPU/game, before → after | 5.933 → 5.860 ms | 6.235 → 6.179 ms |
| Cantrip median thread CPU/game, after | 2.839 ms | 3.135 ms |
| Search / Cantrip, after | 2.06× | 1.97× |
| Search median paired CPU speedup | 1.005× | 1.029× |
| Unchanged-source Cantrip paired CPU speedup | 0.930× | 1.002× |
| Production median paired CPU speedup | 0.984× | 0.976× |

Search is faster in six of nine and five of seven pairs. Production is faster
in only three of nine and two of seven. The 60-card Cantrip control is slower
in every after-binary sample, a material confound: the changed Search/Cantrip
ratio must not be attributed entirely to Vizier. The 240-card Search result is
modest, and the Production tradeoff remains unresolved. This is an allocation
improvement, not an established broad CPU speedup. CPU parity remains open.

The session alternates preserved binaries for nine 100-game pairs and seven
60-game pairs, with five branch repetitions. All pairs remain in the evidence.
CPU speed limits stay at 100%; one-minute loads range from 2.86–4.81 and
3.08–3.65. The older full-validation worker is suspended during measurement,
retaining memory but consuming no CPU, and resumes afterwards. Its sampled CPU
time remains fixed throughout. No owned compiler or profiler runs concurrently;
ordinary desktop processes remain. Paired ratios and ratios of medians differ,
and absolute times from separate comparison sessions do not measure a change's
effect.

[60-card comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-60-card/summary.json),
[240-card comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-240-card/summary.json),
[CPU assessment](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twenty-refined-validation/cpu-assessment.json),
[validation suspension and resumption](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/paired-timing-session/session.json).

## Indexed characteristic-memo slots (rejected)

Runtime `cc5572c706` stores older memos in a bounded ring and hashes only their
slot indices, retaining the existing newest-entry fast path and FIFO semantics.
Compared with `b5e5d8ca6e`, the median paired CPU results are:

| Measurement | 60 cards | 240 cards |
|---|---:|---:|
| Search CPU speedup | 0.980× | 0.991× |
| Unchanged-source Cantrip raw control | 1.098× | 1.015× |
| Production CPU speedup | 1.010× | 0.985× |
| Search pairs faster | 3/9 | 3/7 |

The 60-card CPU speed limits range from 75–100%, while 240 cards stays at 100%.
All pairs are retained. The focused test worker and its launcher are suspended
throughout measurement with unchanged sampled CPU time, then resumed. No owned
compiler or profiler runs concurrently. The older full validation has completed.
Warmed allocation calls, requested bytes and peak extra live bytes are unchanged
at both sizes. This does not establish a Search improvement, so the experiment is
reverted in `cce74e0253`; that restoration returns the engine sources to
`b5e5d8ca6e` exactly.

All 976 fingerprint pairs match, and the new FIFO regression passes its separate
preflight. The broader 243-test selection is deliberately stopped after 149
completed tests once the CPU trial is rejected. No complete broad pass or
workspace Clippy result is claimed for this discarded candidate. Harness
all-target Clippy and both release builds pass. The source patch, interrupted
log and explicit disposition are preserved.
[CPU assessment](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-one-validation/cpu-assessment.json),
[allocation comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-one-allocation-diagnostic/comparison.json),
[validation scope](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-one-validation/verification.json).

## Incremental static-source maintenance

Runtime `abcc913eaa` refreshes static-source candidates from changed object IDs,
using a full rebuild when the bounded mutation log cannot cover the interval.
Against `392071a261`, the paired Search comparison improves at both deck sizes:

| Measurement | 60 cards | 240 cards |
|---|---:|---:|
| Search median thread CPU/game, before → after | 7.300 → 6.597 ms | 7.466 → 6.951 ms |
| Cantrip median thread CPU/game, after | 2.873 ms | 3.623 ms |
| Search / Cantrip, after | 2.30× | 1.92× |
| Search median paired CPU speedup | 1.068× | 1.113× |
| Unchanged Cantrip paired CPU speedup | 1.018× | 0.975× |
| Production median paired CPU speedup | 1.051× | 1.030× |

Nine 100-game pairs and seven 60-game pairs alternate preserved binaries, with
five branch repetitions. Search improves in seven of nine and six of seven
pairs; individual ratios span 0.910–1.238× and 0.900–1.232×. CPU speed limits
stay at 100%, with one-minute load ranges of 2.60–3.47 and 2.85–3.47. No owned
compiler, test or profiler runs during timing. All samples are retained. These
are medians of paired ratios; they differ from ratios of median CPU times.
Parity remains open.

The counter diagnostic holds the game at 243 commands while increasing unused
library cards. Full index builds fall from 36 to one per game. Full-scan object
visits fall from 4,320 to 120 at 60 cards, 17,280 to 480 at 240, and 69,120 to
1,920 at 960. Each size adds 106 incremental object visits across 61 refreshes;
all other recorded counter families are unchanged. The three games after an
excluded warmup pass their exact terminal-state checks. These instrumented runs
establish work counts, not CPU speed.

Search saves 136 allocation calls and 31,068 requested bytes per game at both
sizes, reaching 12,158 and 12,156 calls. Peak additional live bytes increase by
312 and 24 bytes. Production saves 126 calls and 27,948 requested bytes, with a
336-byte peak increase. These warmed batch deltas exclude allocator overhead
and are not RSS. The unchanged Cantrip control makes 4,790 calls per game.

All 976 state/event-chain fingerprint pairs match, 460 wire tests pass, and the
established nine compliance fixture tests pass.
Formatting and workspace/harness Clippy pass. The initial focused run passes
128 tests; its new scaling fixture exceeds the authored puzzle's card bound.
The corrected fixture passes, giving 129 distinct focused checks. The preserved
full MTG binary passes 2,087 tests, with one ignored and the known baseline key
failure filtered. This includes the 1,025-token quantity test. The result covers
runtime `abcc913eaa` with the corrected fixture at `7500f2ea79`, not later
runtime changes. Its duration includes concurrent load and the recorded timing
suspension; it is not throughput evidence.

Evidence: [60-card comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eighteen-60-card/summary.json),
[240-card comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eighteen-240-card/summary.json),
[CPU assessment](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eighteen-validation/cpu-assessment.json),
[allocation comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eighteen-validation/allocation-comparison.json),
[scan counts](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eighteen-scans/comparison.json),
[validation scope](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eighteen-validation/verification.json).

The fresh Search cycle profile contains 59,153 samples. Full static-source
rebuilding accounts for 0.097% of sampled cycles, allocator frames for 19.677%,
initial event staging for 33.317%, and boundary staging for 28.019%. These
inclusive categories overlap. SHA-256 accounts for 1.557% and effect evaluation
for 1.050%. This capture overlaps the full MTG validation and is attribution
evidence, not a throughput comparison. The profile includes initial cloning and
disposal, unlike the raw-game timer.
[Cycle profile](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eighteen-search-cycles/summary.json),
[conditions](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eighteen-search-cycles/conditions.json).

The next [reviewed scan leads](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eighteen-scans/reviewed-leads.json)
include event-deadline traversal, controller-watcher snapshot searches, Ascend
and Storied permanent scans, phasing and known-ID effect lookup. Their individual
costs remain unmeasured. The shared game does not cover all these mechanics;
the [coverage matrix](README.md#finding-scan-candidates) describes the next
workload dimensions.

The subsequent allocation trace at `37155e612c` records 635 allocations and
10,160 requested bytes in effective-ability ordinal discovery for one complete
Search game. Several callers only need one ability or a filtered subset. Base
characteristic construction, payment allocation and characteristic cloning
account for another 916, 658 and 582 calls respectively. This is a cold first-game
trace under test load; use the warmed comparison for allocation deltas.
[Allocation sites](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-nineteen-allocation-sites/summary.json),
[scope](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-nineteen-allocation-sites/scope.json).

A separate CPU Counters capture reached its 20-second recording limit but
failed to finalize within 60 seconds. Export of the incomplete trace failed.
It provides no accepted instruction or cache/branch-miss measurements.
[Attempt and conditions](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eighteen-hardware-counters/capture.json).

A five-second retry on the preserved `b5e5d8ca6e` profile binary completes both
recording and TOC export. Its table inventory contains time-profile/time-sample
data but no separately named hardware-counter table. No IPC or cache/branch-miss
result is accepted; successful finalization alone does not prove counter
coverage. The sanitized TOC omits the process environment, and the raw trace
remains outside version control.
[Short capture](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-hardware-counters/capture.json).

## Borrowed ability iteration

Runtime `b5e5d8ca6e` borrows short printed ability lists and lets single-ability
lookups stop without building a temporary vector. Raw Search and Production
each save 635 allocation calls and 10,160 requested bytes per game at both deck
sizes, without changing peak additional live bytes. Search calls fall from
12,158 to 11,523 at 60 cards and from 12,156 to 11,521 at 240 cards: about 5.2%
fewer calls. The latest paired CPU comparison above is mixed; these allocation
savings do not establish a broad CPU improvement.

The broader ability-count diagnostic caught a regression in the initial
candidate: Search projection added 36 allocations with 12 intrinsic abilities
and 96 with 24 because the iterator wrapper prevented owned-vector reuse.
The final implementation preserves that reuse. Counts, requested bytes and
peak additional live bytes now match the baseline for those larger cases.
Warmed hit and miss lookups with 1, 4 and 8 printed abilities allocate nothing;
Search projection also improves for those sizes. Zero-ability queries remain
unchanged. General ordinal assignment still handles grants and collisions.

The final candidate passes 51 focused tests, all 976 state/event fingerprint
pairs, formatting, and workspace/harness Clippy. The initial candidate separately
passed 78 tests including broader simulation cases; these are not claimed as a
fresh final-candidate full-suite run. Initial and final binaries remain separate,
and the final build's source hashes are verified against the runtime commit.

[Final raw allocations](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twenty-refined-allocation-diagnostic/comparison.json),
[final ability-count comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twenty-refined-ability-allocations/comparison.json),
[final validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twenty-refined-validation/verification.json),
[initial regression evidence](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twenty-ability-allocations/comparison.json).

The refreshed cycle capture for this runtime contains 59,415 samples. Allocator
frames account for 19.54% of sampled cycles, characteristic memo work for 8.51%,
initial event staging for 33.99% and boundary staging for 28.37%. These inclusive
categories overlap. SHA accounts for 1.48%, effect evaluation for 0.98%, and full
static-source index rebuilding for 0.10%. The capture overlaps the older full
MTG validation and includes initial cloning/disposal; it is attribution evidence,
not a before/after CPU-speed measurement.
[Current cycle profile](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-search-cycles/summary.json),
[conditions](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-search-cycles/conditions.json).

An offline branch breakdown narrows those inclusive categories. Initial staging
contains 20.48% of all sampled cycles beneath its boundary-staging child; its
33.99% and boundary staging's 28.37% must not be added together. The
controller-watch wrapper accounts for 15.38%, but its watcher snapshot child
accounts for only 0.30%; event transaction staging accounts for 11.29% beneath
the same wrapper. Within that transaction, event application and memo renewal
account for 5.77% and 4.26% respectively. These are attribution clues, not
standalone costs or proof that the other scans are cheap in different games.

Memo insertion accounts for 2.77% across contexts: memo destruction is 1.69%
and the named `memmove` child is 0.29%. Some copying may be inlined into self
time. The observed destruction cost is a stronger lead than assuming the outer
hash table's payload movement dominates. Boundary rule derivation, event and
zone-transition construction, and allocation lifetimes warrant the next
measurements. Each caller's branches reconcile with its total; caller groups
overlap and inlining or symbol deduplication can obscure labels. No new trace
or throughput measurement is used here.
[Branch breakdown](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-search-cycles/stage-breakdown.json),
[reproduction and scope](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-search-cycles/stage-breakdown-metadata.json).

An isolated payment-matcher prototype is the next allocation lead. Keeping a
direct match inline avoids allocating breadth-first-search scratch lists and a
one-edge path. Across 30,368 cases, its full paid/unpaid allocation matches the
current matcher; the existing five tests also pass, including the independent
4,096-matrix feasibility check. Direct-one and split-direct fixtures fall from
9 to 5 and 13 to 5 allocation calls. A reassignment fixture falls from 15 to 11;
insufficient-resource and covered-cost cases are unchanged. These are warmed
standalone allocation measurements under build/test load, not an engine runtime
improvement. The prototype has not been integrated.
[Prototype evidence and reproduction](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/payment-path-prototype/source.json).

## Narrow flow rollback captures

Runtime `37155e612c` captures only the flow fields written by each event. Turn
knowledge expiration, trigger allocation cursors and last-known resolving
references retain their existing rollback behavior. Production saves **868
allocation calls and 207,892 requested bytes per game** at both deck sizes.
Peak additional live bytes fall by 1,728 bytes. Fresh make/unmake and cached
redo/undo each save approximately 3.53 calls and 845 requested bytes per edge.
Raw Search allocation metrics are unchanged; its disposable transactions skip
most inverse preparation. The allocation runs overlap validation; CPU is
measured separately using preserved binaries.

Against `abcc913eaa`, median paired CPU speedups at 60/240 cards are
1.049×/1.105× for fresh make/unmake and 1.136×/1.100× for cached redo/undo.
Cached redo/undo improves in eight of nine and six of seven pairs. The unchanged
Cantrip controls for those operations are 0.999×/0.991× and 1.001×/1.013×.
Raw Search stays effectively unchanged at 1.007×/1.001×. Raw Production is
1.004×/0.965×, against raw Cantrip controls of 1.046×/0.927×: no raw-game
improvement is established. All pairs are retained, with CPU speed limits at
100%. The same validation suspension described above applies.

All 172 focused tests and 976 state/event-chain fingerprint pairs pass. Harness
and workspace Clippy pass after a test-only spelling correction. The older
round18 full MTG suite separately passes 2,087 tests (one ignored and the known
baseline key failure filtered); that is not a full-suite result for this change.
[Allocation evidence](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-nineteen-allocation-diagnostic/comparison.json),
[CPU assessment](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-nineteen-validation/cpu-assessment.json),
[validation scope](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-nineteen-validation/verification.json).

## Runtime selection reuse and Role candidates

Runtime `392071a261` retains the selected runtime in flow queries and checks
tokens plus attachment sources for Role state-based actions. The independent
full scan remains in Checked and MemoVerification. Its comparison against
`6a6c9e5b48` gives Search paired CPU speedups of 0.985× at 60 cards and 1.067× at
240, against unchanged Cantrip controls of 0.972× and 1.016×. There is no clear
Search gain at 60 cards; 240-card Search improves in six of seven pairs.
Allocation calls, requested bytes and warmed peak additional live bytes are
unchanged. Absolute times from this session must not be compared directly with
the following session to assign a change's effect.

All 110 focused and 2,083 full MTG tests pass, with one ignored and the known
baseline key failure filtered. All 976 fingerprint pairs match; formatting and
workspace/harness Clippy pass. Wire and compliance validation belong to the
following incremental-index build.
[CPU evidence](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-seventeen-validation/cpu-assessment.json),
[allocation evidence](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-seventeen-validation/allocation-comparison.json),
[validation scope](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-seventeen-validation/verification.json).

## Event-deadline repair

Runtime `6a6c9e5b48` invalidates cached rules inputs and requires state-based
actions when an event clock expires a relevant timed record. The paired
comparison against `9ae0338a43` establishes no Search speed gain or allocation
change; the correctness repair remains.

| Measurement | 60 cards | 240 cards |
|---|---:|---:|
| Search median thread CPU/game | 6.278 ms | 7.302 ms |
| Cantrip median thread CPU/game | 2.513 ms | 3.252 ms |
| Search / Cantrip | 2.50× | 2.25× |
| Search median paired CPU speedup | 1.011× | 1.006× |
| Unchanged Cantrip paired CPU speedup | 1.019× | 1.002× |

Nine 100-game pairs and seven 60-game pairs alternate preserved binaries.
CPU speed limits stay at 100%; no owned compiler, test or profiler runs during
timing. All samples are retained. All 976 state/event-chain fingerprint pairs
match. Formatting and both lint checks pass. Ninety-five distinct focused tests
pass across the initial run and a corrected designation fixture; the initial
fixture failed before its expiration assertion. The subsequent query
optimization includes the correction and passes 2,083 MTG tests, with one
ignored and the known baseline key failure filtered. Its paired timing is
reported above; [validation scope](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-seventeen-validation/verification.json).

Evidence: [60-card comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-sixteen-60-card/summary.json),
[240-card comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-sixteen-240-card/summary.json),
[CPU assessment](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-sixteen-validation/cpu-assessment.json),
[allocations](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-sixteen-validation/allocation-comparison.json),
[validation and fixture history](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-sixteen-validation/verification.json).

The [scan inventory](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/scan-audit/summary.json) identifies 342
entity, region and game traversal candidates, including 26 syntactically nested
sites. These include required reference checks and unmeasured paths. See the
[diagnostic commands and coverage limits](README.md#finding-scan-candidates).

The expanded census also records possible copy, collection, ordering, bulk,
membership and unresolved iterator-consumer operations. Across 2,560 files it
finds 10,249 non-test-labelled call sites in those additional categories, with
no parse errors. These include cheap shared-pointer clones, indexed lookups,
and multiple operations on the same iterator; they are not a count of wasted
scans. Four census tests and standalone all-target Clippy pass. No engine
runtime changes are part of this diagnostic extension.
[Expanded coverage and validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/scan-audit-expanded/summary.json).
The broader `crates` invocation parses all 7,461 discovered Rust files without
errors and records 39,556 non-test-labelled call sites. This includes cold
compiler and frontend code; it expands coverage beyond the default engine audit
roots without assigning performance priority.
[Workspace coverage](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/scan-audit-expanded/workspace-summary.json).

At `3e9c9da822`, the existing work counters identify **36 static-source index
rebuilds per game**. They visit 4,320 object rows with 60-card decks, 17,280 with
240-card decks and 69,120 with 960-card decks. Each run repeats the same 243
commands, and every other recorded work counter stays unchanged. Fourteen
rebuilds occur during land plays, 13 during priority passes, five during mana
activations and four during attacker declarations. Three complete games after
an excluded warmup pass exact terminal-state checks at each size. Counters
reconcile by submission and command kind.

This isolates a scan whose work grows with unused libraries. The incremental
candidate maintenance and separate CPU comparison above follow this lead.
These initial counts alone do not establish a speedup or explain the whole gap.
These instrumented runs overlap validation/build work and make
no timing claim; the counters cover selected families, not every inventory site.
[Counts and assessment](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/scan-audit/work-assessment.json),
[complete counter summary](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/scan-audit/work-summary.json),
[source and binary binding](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/scan-audit/work-metadata.json).

## Priority and player-order allocation removal

Runtime `9ae0338a43` counts and filters the borrowed participant ring, walks
APNAP order without an intermediate list, and copies pass history only when
handing priority over. Compared with the restored baseline `d22167111e`, it
saves **916 allocation calls and 10,064 requested bytes per game** in both
Search and Production at both deck sizes. Search falls from 13,210 to 12,294
calls at 60 cards and from 13,208 to 12,292 at 240. Measured peak additional
live bytes do not increase; these are warmed batch deltas, not process RSS.

| Median paired thread CPU speedup | 60 cards | 240 cards |
|---|---:|---:|
| Vizier Search | 1.005× | 1.000× |
| Unchanged Cantrip control | 1.018× | 0.953× |
| Vizier Production | 1.003× | 1.014× |

Search takes **6.408 ms versus Cantrip's 2.478 ms** at 60 cards, and **7.318 ms
versus 3.114 ms** at 240, still **2.59× and 2.35× slower**. This does not
establish a Search CPU gain. The allocation removal remains because it avoids
discarded temporary lists without adding cache state or skipping rule checks.
Nine 100-game pairs and seven 60-game pairs alternate preserved binaries, with
five branch repetitions. All samples are retained, including substantial
variation in the unchanged Cantrip control. No owned compiler, test or profiler
runs during timing.

All 196 shared-engine tests and 92 targeted MTG tests pass,
as do formatting and workspace/harness Clippy. All 976 state/event-chain
fingerprint pairs match. Both deck-size runs verify complete games, replay
hashes and traversal restoration.

Evidence: [60-card comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-fifteen-60-card/summary.json),
[240-card comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-fifteen-240-card/summary.json),
[CPU conditions and assessment](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-fifteen-validation/cpu-assessment.json),
[allocation comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-fifteen-validation/allocation-comparison.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-fifteen-validation/verification.json).

## Direct-table lookup experiment and cache decision

Runtime `1da9c39b09` tries the directly held memo first when the object and board
epochs differ. Its paired comparison against `7eb06516c7` still shows no
consistent improvement across deck sizes:

| Median paired thread CPU speedup | 60 cards | 240 cards |
|---|---:|---:|
| Vizier Search | 1.031× | 0.974× |
| Unchanged Cantrip control | 1.018× | 1.005× |
| Vizier Production | 0.992× | 1.014× |

After-change Search takes **7.586 ms versus Cantrip's 3.112 ms** at 60 cards,
and **8.892 ms versus 3.767 ms** at 240, still **2.4×**. Search's individual
paired CPU ratios range from 0.962–1.111× and 0.939–1.131×. Allocation counts,
requested bytes and peak additional live bytes are unchanged from the previous
cache revision. These runs use nine 100-game pairs and seven 60-game pairs,
with five branch repetitions. CPU speed limits stay at 100% throughout; the
one-minute load ranges are 3.51–4.85 and 3.64–5.56. No owned compiler, test or
profiler runs during timing. All samples are retained.

The split object/board epoch and lookup-order experiments are removed. The
earlier allocation reduction did not establish a consistent CPU benefit and
increased peak additional live bytes in the warmed Search diagnostic. The
previous single derived epoch, with lazy
inheritance, remains the basis for further work. Compact object payloads and
shared turn histories remain. The following sections retain the rejected
experiments' evidence.

The independent correctness fix in `987e155cad` remains: an isolated failed-draw
event preserves card characteristics but must run the empty-library loss check.
A reduced transaction regression failed before the fix and passes afterward,
including exact rollback. This is not evidence that an existing public draw
command hit that shortcut. Forty-four targeted tests pass at `1da9c39b09`, as do
workspace/harness Clippy and formatting; all 976 state/event-chain fingerprint
pairs match. The restored-cache combination at `d22167111e` also passes all
42 retained focused tests, workspace/harness Clippy, formatting and 976
fingerprint pairs. Full-game, hash and make/unmake smoke checks pass at both
60 and 240 cards; these smoke timings are not performance measurements.
[Restored-baseline validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-fourteen-validation/verification.json).

Evidence: [60-card comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-thirteen-60-card/summary.json),
[240-card comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-thirteen-240-card/summary.json),
[conditions and CPU assessment](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-thirteen-validation/cpu-assessment.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-thirteen-validation/verification.json),
[fingerprints](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-thirteen-fingerprints/comparison.json).

## Separate object and board cache lifetimes

Runtime `7eb06516c7` preserves isolated characteristic memos across environment
changes while expiring board-dependent answers. Object changes retain only
unaffected isolated entries; unrestricted changes and rollback still invalidate
both. The journal captures both epochs before applying an event under a scratch
epoch. Full-state hashes and payment ranges retain their existing dependencies.

| 60-card allocation traffic | Before (`ff9e069e89`) | After |
|---|---:|---:|
| Search calls/game | 13,210 | 12,637 |
| Production calls/game | 23,328 | 22,755 |
| Search requested bytes/game | 2,913,730 | 2,821,010 |
| Production requested bytes/game | 6,909,166 | 6,816,446 |

Both deck sizes save **573 allocations and 92,720 requested bytes per game**
in either mode. The first-game allocation trace separately reports cache-related
calls falling from 831 to 264; inheritance calls fall from 336 to 27 and lookup
copy-up calls from 384 to 124. These groups overlap. First-game trace totals
differ from warmed benchmark counts and should not be substituted for them.

The two-game Search allocation diagnostic's peak additional live bytes rise
from 37,140 to 181,740 at 60 cards, and from 72,908 to 245,836 at 240. These are
increases relative to each batch's warm starting footprint, including caches,
not whole-state memory or RSS. Isolated position memory grows 16 bytes because
the extra epoch changes the state header's layout; object rows remain 312 bytes.

All 976 state/event-chain fingerprint pairs match. The full test run passes
2,079 MTG tests, 460 wire tests and nine compliance fixture tests. One MTG test
is ignored and the previously reproduced baseline key failure is filtered.
The 11 cache regressions, workspace and harness all-target Clippy, formatting,
and release game/hash/make-unmake checks also pass.

| Median paired thread CPU speedup | 60 cards | 240 cards |
|---|---:|---:|
| Vizier Search | 1.037× | 0.978× |
| Unchanged Cantrip control | 1.006× | 1.021× |
| Vizier Production | 1.048× | 0.962× |

The allocation reduction does not establish a consistent CPU gain. After-change
Search takes **6.468 ms versus Cantrip's 2.741 ms** at 60 cards, and **7.525 ms
versus 3.246 ms** at 240: **2.3–2.4× slower**. Search's individual paired ratios
range from 0.963–1.225× and 0.899–1.146×. The runs use nine 100-game pairs and
seven 60-game pairs, respectively. CPU speed limits range from 73–100% at 60
cards and stay at 100% at 240; one-minute load ranges are 3.04–3.70 and 2.57–3.23.
No owned compiler, test or profiler runs during timing. All samples are retained.

The hardware sample under concurrent validation and diagnostic load assigns
30.2% to initial event staging, 25.0% to boundary event staging, 17.8% to allocation,
6.4% to characteristic memos and 8.1% to state-based rule derivation. Categories
overlap, and this sample is attribution rather than throughput evidence.

Evidence: [validation status](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twelve-validation/verification.json),
[allocation stacks](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twelve-diagnostics/all-allocations.json),
[previous allocation callers](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twelve-diagnostics/before-allocation-sites.json),
[Search cycles](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twelve-search-cycles/summary.json),
[fingerprints](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twelve-fingerprints/comparison.json),
[60-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twelve-60-card/summary.json),
[240-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twelve-240-card/summary.json).

## Matched thin-LTO experiment

Both engines are built from the same sources as above, with only
`CARGO_PROFILE_RELEASE_LTO=thin` added to the alternative build. Optimization
level 3, 16 codegen units, debug level 0 and disabled incremental compilation
remain unchanged. Cantrip also receives LTO; it is not an unchanged control.

| Median paired thread CPU speedup | 60 cards | 240 cards |
|---|---:|---:|
| Vizier Search | 1.091× | 1.011× |
| Cantrip | 0.981× | 1.034× |
| Vizier Production | 1.005× | 0.964× |

These runs do not establish a consistent improvement in the relative gap.
After-change medians are **7.126 ms versus 2.994 ms** at 60 cards and **9.064 ms
versus 3.833 ms** at 240, still about **2.4×**. Search pairs range from
0.895–1.122× and 0.673–1.303×. The 240-card run is particularly variable:
Cantrip pairs range from 0.590–1.423×, CPU speed limits from 57–100%, and
one-minute load from 3.26–7.64. At 60 cards, limits are 97–100% and load is
2.81–4.10. Batch sizes and pair counts match the cache comparison, and no owned
compiler, test or profiler runs during timing. Every release game/hash/traversal
check passes. The repository's release profile remains unchanged.

Evidence: [build settings and fingerprints](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twelve-thin-build/metadata.json),
[60-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twelve-thin-60-card/summary.json),
[240-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twelve-thin-240-card/summary.json),
[CPU and conditions assessment](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twelve-validation/cpu-assessment.json).

## Shared turn histories

Runtime `ff9e069e89` shares the per-player turn and upkeep timestamp maps across
snapshots and event records. Actual turn/upkeep entry copies the map it updates.
The full allocation trace confirms that timestamp-map clone allocations fall
from **931 to 20** per game; their callers are turn advancement and upkeep entry.

| 60-card allocation traffic | Before (`920c394322`) | After | Reduction |
|---|---:|---:|---:|
| Search calls/game | 14,099 | 13,210 | 6.3% |
| Production calls/game | 26,327 | 23,328 | 11.4% |
| Search requested bytes/game | 3,044,322 | 2,913,730 | 4.3% |
| Production requested bytes/game | 7,364,670 | 6,909,166 | 6.2% |

The 240-card game saves the same 889 Search calls and 2,999 Production calls;
requested bytes fall 4.1% and 5.0%, respectively. Isolated state memory grows
72 bytes for the shared-map allocations, while an additional fork retains
192 fewer heap bytes at the opening and 480 fewer at the terminal position.

| Median paired thread CPU speedup | 60 cards | 240 cards |
|---|---:|---:|
| Vizier Search | 1.026× | 0.981× |
| Unchanged Cantrip control | 0.980× | 0.976× |
| Vizier Production | 1.018× | 0.981× |

The small CPU effect is not consistent across deck sizes. Search's after-change
median is **6.997 ms versus Cantrip's 2.958 ms** at 60 cards, and **8.210 ms
versus 3.538 ms** at 240: **2.3–2.4× slower**. Search's individual paired ratios
range from 0.819–1.104× and 0.922–1.115×. Longer batches use nine 100-game pairs
at 60 cards and seven 60-game pairs at 240, alternating process order. No owned
compiler, test or profiler ran during timing. CPU speed limits were 100%
throughout; one-minute load ranged from 2.85–5.22 and 2.78–3.54, respectively.

The new under-load hardware cycle sample attributes 32.5% to initial event
staging, 27.7% to boundary event staging, 19.6% to allocation, 9.7% to
characteristic derivation and 9.2% to characteristic memos. Categories overlap;
these percentages cannot be added. Effect evaluation is 1.1% and SHA is 1.6%.
The cache and event pipeline remain stronger targets than compiling effect IR.
This sample ran with workspace Clippy active and supplies attribution only.

All 976 before/after state and event-chain fingerprints match. The 217 focused
MTG tests (turn, echo, editor and activation timing), all 460 wire tests, nine
compliance fixture tests, workspace/harness all-target Clippy, formatting and
both release game/hash/traversal checks pass. The prior full MTG suite remains
evidence for `920c394322`; it was not rerun for this change.

Evidence: [60-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eleven-60-card/summary.json),
[240-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eleven-240-card/summary.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eleven-validation/verification.json),
[Search cycles under load](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eleven-search-cycles/summary.json),
[timestamp-map allocation callers](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eleven-diagnostics/turn-map-clones.json),
[complete allocation trace](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eleven-diagnostics/all-allocations.json).

## Compact object payloads

The [state-memory comparison](STATE-MEMORY.md) identified 792-byte Vizier object
rows versus Cantrip's 480 bytes. Runtime `920c394322` reduces our rows to 312 bytes
by moving stack-only payloads into boxes. Measured position memory is now
slightly below Cantrip's at both deck sizes, and Search requests about 21% fewer
allocation bytes per 60-card game. All 976 before/after state and event-chain
fingerprints match.

| Median paired thread CPU speedup | 60 cards | 240 cards |
|---|---:|---:|
| Vizier Search | 1.047× | 0.967× |
| Unchanged Cantrip control | 1.039× | 0.970× |
| Vizier Production | 1.022× | 1.011× |

There is no established consistent CPU gain. Search and the control move in
similar directions, while individual Search pairs range from 0.996–1.124× at
60 cards and 0.846–1.041× at 240. Search's after-change median CPU time is
**8.112 ms versus Cantrip's 3.148 ms** at 60 cards, and **9.354 ms versus
3.843 ms** at 240: **2.4–2.6× slower**. Production takes 30.385 ms and 58.705 ms.
No owned compiler, test or profiler ran during the paired measurements. CPU
speed limits were 80–82% at 60 cards and 88–100% at 240; one-minute load ranges
were 5.56–6.87 and 4.46–5.97. All samples are retained.

The MTG suite passes 2,050 tests, with one ignored and the previously reproduced
baseline key failure filtered. All 460 wire tests pass. Workspace and harness
all-target Clippy, formatting and both release game/hash/traversal checks pass.

The under-load cycle sample's 45.8% state-based transaction category includes
initial event staging and finalization. Actual state-based rule derivation is
8.2%; initial event staging is 32.0%, boundary event staging 26.8%, allocation
19.3%, characteristic derivation 9.6% and memos 8.3%. These categories overlap.
The full allocation trace identifies 931 turn-history map copies and repeated
event-buffer growth. These are stronger remaining targets than effect-program
compilation, which accounts for about 1.3% of sampled cycles.

Evidence: [60-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-ten-60-card/summary.json),
[240-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-ten-240-card/summary.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-ten-validation/verification.json),
[Search cycles](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-ten-search-cycles/summary.json),
[command attribution](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-ten-diagnostics/command-profile.json).

## Indexed boundary expiration

Runtime `ed16e1074f` checks designation-expiration candidates from the existing
index plus earlier planned changes. Checked execution compares complete output
with the full scan. The shared helper avoids allocating an unchanged result.
Search saves 28 allocation calls and 6,720 requested bytes per complete game
at either deck size. This is a small reduction: 13,983 calls remain at 60 cards,
versus Cantrip's 4,790.

| Median paired thread CPU speedup | 60 cards | 240 cards |
|---|---:|---:|
| Vizier Search | 1.020× | 0.933× |
| Unchanged Cantrip control | 1.022× | 0.921× |
| Vizier Production | 1.023× | 1.025× |

There is no established CPU improvement. The 60-card Search and control move
together; the 240-card pairs vary widely and again move with the control.
After-change median CPU times are 8.546 ms versus Cantrip's 3.169 ms at 60 cards,
and 11.385 ms versus 4.624 ms at 240: **Search remains about 2.5–2.7× slower**.
CPU speed limits were 100% throughout the 60-card run and 97–100% at 240 cards;
observed one-minute load ranged from 5.54 to 8.11. All samples are retained.

The 196-test shared-engine suite, 53 targeted MTG tests, workspace all-target
Clippy, formatting and both release game/hash/traversal comparisons pass.
Evidence: [60-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-nine-60-card/summary.json),
[240-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-nine-240-card/summary.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-nine-validation/verification.json).

## Borrowed ability discovery

Runtime `2dbe29fe89` borrows plain printed ability IDs for static-source and
casting-permission discovery, shares validation with full copiable values, and
removes temporary CardPack and step-trigger vectors. Copies, face-down objects,
tokens and mutated objects keep the full derivation path. Checked execution
compares borrowed results and errors against owned derivation.

Search allocations fall from **16,322 to 14,011 calls per 60-card game** (14.2%),
and from 16,320 to 14,009 at 240 cards. Production saves the same 2,311 calls.
Requested bytes fall only 23,888 per game: these were many small allocations.

| Median paired thread CPU speedup | 60 cards | 240 cards |
|---|---:|---:|
| Vizier Search | 1.063× | 1.062× |
| Unchanged Cantrip control | 1.061× | 1.033× |
| Vizier Production | 0.947× | 0.981× |

The control drift and pair variation do not establish a consistent runtime
improvement. At 60 cards Search ratios range from 0.780× to 1.209×; at 240 they
range from 0.873× to 1.206×. Recorded CPU speed limits range from 46–73% across
these runs. After-change median thread CPU times are 12.027 ms versus Cantrip's
4.827 ms at 60 cards, and 11.909 ms versus 4.161 ms at 240: **parity is not met**.

Workspace all-target Clippy, formatting, 43 targeted tests and both release
harness runs pass. The full 2,046-test run immediately precedes this change;
it is evidence for `6f2e2516e2`, not a full-suite result for this revision.

Evidence: [60-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eight-60-card/summary.json),
[240-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eight-240-card/summary.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eight-validation/verification.json),
[Search cycles](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eight-search-cycles/summary.json),
[Cantrip cycles](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eight-cantrip-cycles/summary.json).
The updated Search sample attributes 19.5% to allocation, 8.2% to characteristic
memos, 10.0% to derivation, 3.7% to static-source index construction and 1.3% to
SHA. Inclusive categories overlap. Cantrip's diagnostic loop includes initial
forking and disposal, so neither loop's games/second is the raw-game benchmark.

## Zone-change reference candidates

Runtime `6f2e2516e2` avoids taking mutable access to ordinary objects that have
no designation or information reference to update. Candidate indexes preserve
canonical order and are checked against full scans. Checked execution also
applies the reference reducer to excluded objects and asserts they stay unchanged.
Entry-counter lookup borrows ability IDs instead of allocating temporary lists.

| 60-card allocation traffic | Before (`04332d0f56`) | After | Reduction |
|---|---:|---:|---:|
| Production requested bytes/game | 12,554,398 | 9,539,686 | 24.0% |
| Search requested bytes/game | 3,940,146 | 3,873,146 | 1.7% |
| Search allocation calls/game | 16,355 | 16,322 | 0.2% |
| Clone/make/drop requested bytes/edge | 59,961 | 47,928 | 20.1% |
| Make/unmake requested bytes/edge | 51,828 | 39,423 | 23.9% |

The raw Search game already owns most object chunks. Production receipts and
branch parents retain shared state, so avoiding unnecessary chunk copies saves
more there. At 240 cards, Production requested bytes fall from 24,667,710 to
11,445,198 per game (53.6%); Search falls from 4,407,042 to 4,044,722 (8.2%).

Timing remains inconclusive. Search's paired CPU ratios are 1.352× at 60 cards
and 0.745× at 240, while unchanged Cantrip moves 1.277× and 0.724×. Recorded CPU
speed limits range from 42–57%, and the 240-card run reaches a one-minute load
average of 45.2. No owned compiler or test job ran during these measurements.
These allocation savings do not establish a runtime gain or regression.

The full MTG suite passes **2,046 tests**, with one ignored and the previously
reproduced baseline key failure filtered. Three focused index tests, workspace
all-target Clippy, formatting, and the 60-card release harness checks pass.
An under-load hardware cycle sample attributes 19.4% to allocator stacks and
1.24% to SHA. These inclusive categories overlap and do not establish isolated
throughput. Allocation stacks identified unnecessary full-characteristic copies
in static-source discovery, which the next pass targets.

Evidence: [validation and allocation sample](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-seven-validation/verification.json),
[hardware cycles](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-seven-vizier-cycles/summary.json),
[allocation stacks](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-seven-diagnostic/all-allocations.json),
[per-command diagnostics](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-seven-diagnostic/command-profile.json),
[60-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-seven-60-card/summary.json),
[240-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-seven-240-card/summary.json).

## Disposable transaction storage and event buffers

Runtime `04332d0f56` replaces Search's empty inverse entries with bounded mutation
counting and reuses the first staged event buffer. Production and experimental
make/unmake retain their recoverable journal. Rule execution and budgets remain
shared.

Compared with `39dafc292f`, Search allocations fall from **17,196 to 16,355 calls**
and **4,660,370 to 3,940,146 requested bytes** per 60-card game: 4.9% fewer calls
and 15.5% fewer bytes. Production saves 193 calls and 663,936 requested bytes.

The timing evidence is inconclusive. At 60 cards the median paired Search CPU
speedup is 1.020×, but individual pairs range from 0.88× to 1.23×; unchanged
Cantrip pairs range from 0.67× to 2.01×. A power observation after the run reports
a CPU speed limit of 77%. At 240 cards Search's paired ratio is 0.991× and
Cantrip's is 1.019×. Neither a consistent runtime gain nor parity is established.
No compiler or test job ran during these measurements; active GUI processes and
changing CPU frequency remain confounders even with thread CPU timing.

The core suite passes 33 tests, the targeted MTG suite passes 44, and the
interrupted child-game recovery test passes separately. Workspace all-target
Clippy and formatting pass. Both release runs pass the complete-game, full-hash
and traversal checks. Evidence: [60-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-six-60-card/summary.json),
[240-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-six-240-card/summary.json),
[cycle samples](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-six-vizier-cycles/summary.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-six-validation/verification.json).

## Shared query results and incremental marker updates

Runtime `39dafc292f` shares immutable characteristic answers with more readers,
keeps the newest memo outside the epoch map, and updates marker indexes from a
bounded object-change log. Preserved binaries compare this with the preceding
runtime (`dd3101fe1f`, whose runtime matches `2185308514`).

| Thread CPU per game | 60 cards: before → after | Paired speedup | 240 cards: before → after | Paired speedup |
|---|---:|---:|---:|---:|
| Vizier Search | 9.013 → 8.423 ms | 1.067× | 11.145 → 10.528 ms | 1.068× |
| Cantrip control | 3.090 → 3.044 ms | 1.012× | 3.668 → 3.508 ms | 1.098× |
| Vizier Production | 31.320 → 30.147 ms | 1.036× | 61.481 → 60.297 ms | 1.020× |

Seven alternating pairs use 20 games at 60 cards; five use 15 games at 240.
Thread CPU time excludes scheduler waits, but still reflects shared-cache and
frequency effects. At 240 cards the unchanged Cantrip control improves more
than Vizier, so that run does not establish a narrower relative gap. Search
remains about 2.8–3.0× slower. No compiler or test job ran during timing.

Search allocations fall from 20,528 to 17,196 calls per 60-card game; requested
bytes fall from 4,752,214 to 4,660,370. Cycle samples attribute 21.31% to allocator
stacks, 8.55% to memo machinery and 1.07% to effect evaluation. Search still
hashes suspended-action records (1.11% of sampled cycles), despite omitting
canonical state and event-chain hashes. These inclusive categories overlap.

Evidence: [60-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-five-60-card/summary.json),
[240-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-five-240-card/summary.json),
[cycle attribution](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-five-vizier-cycles/summary.json),
[allocation stacks](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-five-allocations/all-allocations.json).
Both release runs passed complete-game, hash, nested undo, rejection and redo
checks. MTG Clippy passed. The targeted run passed 135 tests; a new eviction
test incorrectly expected an evicted ancestor to remain available. Its
expectation was corrected and the corrected test passed in the next targeted
run. Release binaries contain the same runtime code and predate only this test
correction. [Validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-five-validation/verification.json).

## Query reuse and shared payload chunks

Implementation through `2185308514`, compared with `7c59cdc866` using preserved
release binaries. This pass reuses query metadata and turn previews, removes
duplicate state-based derivation, retains the empty Search receipt allocation,
and shares entity payload chunks across forks. The scenario and Cantrip revision
are unchanged. Parity remains an active goal.

| Whole game | 60 cards: before → after | Paired speedup | 240 cards: before → after | Paired speedup |
|---|---:|---:|---:|---:|
| Vizier Search | 14.049 → 10.816 ms | 1.32× | 26.265 → 15.168 ms | 1.70× |
| Cantrip control | 3.831 → 3.574 ms | 1.02× | 4.491 → 4.532 ms | 0.99× |
| Vizier Production | 41.665 → 37.125 ms | 1.12× | 92.599 → 75.197 ms | 1.15× |

These are medians and median paired ratios, which need not equal the ratio of
medians. Nine alternating pairs use 30 games at 60 cards; seven use 15 games at
240. No compiler or test job ran during timing. Other system load remains a
source of noise: 60-card Search ranges are 13.18–23.81 ms before and 10.08–13.07
after; 240-card ranges are 22.49–37.64 and 12.94–21.51 ms. Raw Search remains
approximately 3.0–3.3× slower than Cantrip. Production includes integrity hashes
and recoverable transactions and must be assessed separately.

Fresh clone-and-execute traversal improves 1.54× at 60 cards and 2.21× at 240.
Search allocations fall from 47,246 to 20,528 calls per 60-card game (7.31 to
4.53 MiB requested), and from 100,526 to 20,572 at 240 (10.78 to 4.98 MiB).
Cantrip makes 4,790 calls per game. The measured extra live-byte peak increases
with copy-on-write because initial clones are untimed and payload copying moves
into execution; this is not a measurement of total process memory.

Cycle-triggered stack samples under load attribute 19.15% of Vizier Search
cycles to allocator stacks, 8.30% to characteristic memo work and 1.20% to effect
evaluation. Cantrip attributes 17.19% to allocator stacks and 49.27% to
`options_offered`: its answer API enumerates choices internally. Vizier's timed
submission API excludes external action enumeration. Inclusive categories
overlap. Different sampled cycle totals reflect different windows and CPU
availability, so they are not comparable per-game cycle counts.

Evidence: [60-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-four-60-card/summary.json),
[240-card pairs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-four-240-card/summary.json),
[Vizier cycles](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-four-vizier-cycles/summary.json),
[Cantrip cycles](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-four-cantrip-cycles/summary.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-four-validation/verification.json).
Sibling files retain raw measurements, fingerprints and sanitized stack exports.
The first pass passed 2,037 MTG tests; subsequent targeted runs cover the final
boundary, turn-preview and payload changes. The known baseline search-key
failure remains excluded. Workspace Clippy, formatting and both complete-game
release checks passed.

## Follow-up search cache reuse

Implementation: `d1099c7622`, compared with the immediately preceding
`3d92c279ee` using preserved release binaries in the same session. Cursor-only
events share the derived-answer epoch; full-state identity and mana results
with event provenance still advance on every mutation.

The same nine-turn game uses 9 before/after pairs of 30 games at 60 cards and
7 pairs of 15 games at 240 cards. Process order alternates each pair. Each
process warms up and checks the complete game and traversal before measuring.
No compiler or test process ran during timing. Allocation builds run separately.
Both timing metadata records identify a clean `d1099c7622` working tree and
record fingerprints of both revisions' preserved binaries. Cantrip is unchanged.

| Cards/player | Engine | Before median ms/game | After median ms/game | Median paired throughput ratio |
| ---: | --- | ---: | ---: | ---: |
| 60 | Vizier search | 12.683 | 12.073 | **1.045×** |
| 60 | Vizier production | 34.945 | 34.969 | 1.015× |
| 60 | Cantrip control | 3.100 | 3.057 | 0.996× |
| 240 | Vizier search | 21.451 | 21.711 | 1.013× |
| 240 | Vizier production | 76.545 | 77.736 | 0.971× |
| 240 | Cantrip control | 3.855 | 3.863 | 0.992× |

The paired ratio is the median of `before / after` within each pair, which need
not equal the ratio of the two column medians. The 60-card search case improves
in 8 of 9 pairs, a modest 4.5% paired throughput gain. The 240-card search result
is inconclusive: its paired ratio and raw medians point in opposite directions.
All samples, including a slower large-deck pair, are retained. No production
speedup is established by this change.

Fresh branch traversal also shows no consistent gain: paired clone/make/drop
ratios are 0.976× and 0.999× at 60 and 240 cards; fresh make/unmake ratios are
0.977× and 1.021×. This is a forward-execution cache improvement, not evidence
of a faster complete bot or a reason to switch search traversal strategies.

Each Vizier mode allocates 1,155 fewer times and requests 0.184 MiB less per
game at either size. Search allocation calls fall from 48,401 to 47,246 at 60
cards and 101,681 to 100,526 at 240. Search allocated bytes fall 2.5% and 1.7%,
respectively. Cantrip's allocation counts and bytes are unchanged.

The new 60-card profile attributes 8.26% of search samples to characteristic
memo stacks, down from 10.63% before this change. Effect evaluator creation and
resumption remain below 1% (0.85% before, 0.84% after), while allocation,
characteristic derivation and static-source index construction remain much
larger costs. These inclusive categories overlap and are not timing ablations.
Native compilation of card IR would not address the measured bottlenecks in
this scenario. An effect-heavy workload would need its own profile.

Hashing and durable replay can be optional around the shared rule execution.
Current search already skips commit, chain and state-fence hashes, but also
skips rollback inverses and leaves history trimming to its caller. A bot match
that aborts and discards its engine on a failed command may also skip rollback.
A runner that must recover and continue needs rollback; match lifetime is not
the deciding factor. Both retain ordinary continuation ownership. The [boundary discussion](../../design/engine-performance.md#optional-hashing-and-replay-recording)
describes this separation; no external recorder or stable unrecorded-match
host API was introduced in this patch.

Evidence: [60-card results](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/search-cache-60-card/summary.json),
[240-card results](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/search-cache-240-card/summary.json),
[before profile](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/search-cache-profile-before/summary.json),
[after profile](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/search-cache-profile-after/summary.json).
Each directory retains raw reports and provenance.
[Validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/search-cache-validation/verification.json): 27
distinct targeted tests pass across the first run and a corrected-fixture rerun;
workspace all-target Clippy and formatting pass; both release scenarios pass
full-state hash, game, undo, redo and rejection checks. The full MTG test suite
was not rerun for this follow-up.

## Optimized live engine

Implementation: `e52f1018f9` on `codex/engine-performance-20261028`.
[Design and validation](../../design/engine-performance.md).

Production now reuses unchanged Merkle sections between committed commands.
Suspend/Bestow queries use an object-store index, characteristic memos avoid
empty allocations, and combat borrows the engine until a reveal needs a copy.
The canonical hash profile, event-chain hashing and full continuation fences
are unchanged. Undo/redo remains an opt-in experiment.

Same nine-turn scenario, release profile and machine as the baseline, with
setup/projection/decision selection excluded. No compiler or test process was
running during timing. The 60-card run uses 9 measured rounds of 30 games and
20 branch sets; the 240-card run uses 7 rounds of 15 games and 10 branch sets.
Both record a discarded warmup. Allocation counting is a separate build/run.
Both optimized metadata records identify a clean `e52f1018f9` source tree.

| Cards/player | Engine | Baseline ms/game | Optimized ms/game | Time change |
| ---: | --- | ---: | ---: | ---: |
| 60 | Vizier production | 67.291 | **39.644** | **−41.1% (1.70× throughput)** |
| 60 | Vizier search | 12.831 | 14.078 | +9.7% |
| 60 | Cantrip control | 3.219 | 3.496 | +8.6% |
| 240 | Vizier production | 157.431 | **76.105** | **−51.7% (2.07× throughput)** |
| 240 | Vizier search | 24.125 | 22.045 | −8.6% (1.09× throughput) |
| 240 | Cantrip control | 3.662 | 3.883 | +6.0% |

The production improvement is substantial at both sizes. Search timing is
mixed: the 60-card run is slower, while the larger game improves. The unchanged
Cantrip control is also 6–9% slower than its earlier baseline, so these separate
runs do not establish a 60-card search regression or improvement attributable
to the code. No general search-speedup claim is warranted. These changes also
do not close the forward-execution gap with Cantrip.

| Cards/player | Vizier mode | Baseline MiB allocated/game | Optimized MiB | Reduction |
| ---: | --- | ---: | ---: | ---: |
| 60 | Production | 21.711 | 14.913 | 31.3% |
| 60 | Search | 8.328 | 7.497 | 10.0% |
| 240 | Production | 38.850 | 29.723 | 23.5% |
| 240 | Search | 14.121 | 10.960 | 22.4% |

These are cumulative allocation requests, not peak RSS. Production allocation
calls fall from 70,355 to 59,488 at 60 cards and 123,635 to 112,768 at 240.
Search calls fall by only 170 per game at either size; its remaining allocation
frequency and transition work still deserve attention.

After these changes, fresh Vizier make/unmake is 1.14× faster than clone/make
at 60 cards and 1.37× at 240. Cached redo/undo is 1.84× and 2.87× faster than
cloning the cached child. This still supports keeping the undo path experimental.

Optimized evidence:
[60-card summary](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/optimized-60-card/summary.json),
[60-card metadata](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/optimized-60-card/metadata.json),
[240-card summary](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/optimized-240-card/summary.json),
[240-card metadata](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/optimized-240-card/metadata.json).
Each directory also retains the raw timing and allocation samples.
[Validation record](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/validation/verification.json) documents
2,033 passing MTG tests across the full run and corrected-fixture rerun, one
ignored test, clean lint/format checks, and one search-key failure reproduced
unchanged on baseline.

## Baseline experiment

The measurements and profile below describe Vizier before these optimizations.
Source revisions and binary fingerprints are retained with each run.

Undo/redo helps this workload, but the size of the gain depends on the state
and the action. Reusing Vizier's existing rollback records improves fresh
branch throughput by **1.12×** with 60-card decks and **1.27×** with 240-card
decks. Revisited branches show a larger gain. This is evidence for developing
the approach, not for replacing the default search path yet.

The experiment is implemented behind the non-default
`search-journal-experiment` feature. Ordinary search still forks and discards.
Cantrip is unchanged.

## Follow-up: where the time goes

A native sampling profile of the same 60-card game confirms that **full-state
hash construction is the largest production cost**. The profile loop ran each
engine for 13 seconds; macOS `sample` observed 10 seconds at a requested 1 ms
interval. A second capture reproduced the initial result. The retained capture
contains 7,666 production samples, 7,770 search samples, and 7,996 Cantrip samples.

| Sampled work | Production | Search |
| --- | ---: | ---: |
| Full-state Merkle hash construction | **63.6%** | 0% observed |
| SHA-256 compression and its descendants | 54.2% | 1.1% |
| State-based transaction processing | 19.1% | **55.4%** |
| System allocator and its descendants | 10.6% | **28.3%** |
| Characteristic derivation | 3.5% | **16.0%** |

These are **overlapping inclusive stack categories**, not pieces that add to
100%. SHA-256 is mostly inside full-state hashing; allocation and derivation
also occur inside transaction processing. Sampling gives attribution, not a
controlled hash-off timing or a guaranteed optimization speedup.

The production hash is expensive for a specific reason:

- [`canonical_hash`](../../crates/vizier-magic/src/state/hash.rs) constructs a new
  `IncrementalStateHash::from_state` on every call.
- [`from_state`](../../crates/vizier-magic/src/state/merkle_hash.rs) hashes all 17
  authoritative sections, including the complete object set, and builds the
  tree. It does not retain the previous tree for the next call.
- [`accept_events`](../../crates/vizier-magic/src/game/command_accept.rs) calls it
  for each committed receipt. Creating and checking pending-command fences
  also calls it; search skips these state hashes.
- Incremental refresh already exists and is used by
  [`production_replay`](../../crates/vizier-magic/src/game/command.rs). The live
  commit path still performs a fresh construction.

The production/search difference also includes per-event chain hashing,
rollback inverses, copied receipt events, and retained deduplication/history.
For example, combat calculation currently clones the whole engine—including
that growing metadata—even when no combat participant needs revealing.
Whole-engine cloning is about 3% of production samples in this game, so it is a
secondary issue, not an explanation for the whole gap.

The remaining search-versus-Cantrip gap is mostly in the ordinary transition
machinery. Vizier's state-based transaction path contains 55% of search
samples; characteristic derivation contains 16%; the system allocator contains
28%. The earlier allocation measurement found 48,571 calls per Vizier search
game versus Cantrip's 4,790. Cantrip still allocates and derives characteristics,
but its transition path performs substantially less work on this scenario.

There are concrete unnecessary scans to investigate:

- [`suspend_control::snapshot`](../../crates/vizier-magic/src/game/suspend_control.rs)
  scans **all objects** for a Suspend marker. The
  [event staging wrapper](../../crates/vizier-magic/src/game/command_boundary.rs)
  calls it while staging events even in this game with no Suspend cards.
- [`bestow::end_mutations`](../../crates/vizier-magic/src/game/bestow.rs) scans the
  active game's objects, including library cards, despite no bestowed object
  existing here.
- Together those two functions account for about 4.3% of search samples. They
  are examples of avoidable work and scaling with irrelevant cards, not a
  complete explanation for the 4× gap.

The next optimization order should be: retain/update canonical hash sections
with complete mutation invalidation; narrow rule checks to maintained candidate
sets; reduce allocation and repeated characteristic work in the transition
path. Hash caching must cover staged mutations as well as committed revisions.
Undo/redo helps search branching but does not remove these forward-play costs.

[Profile summary and provenance](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/profiles/summary.json)
and the adjacent compressed, demangled sample reports preserve the evidence.
About 95–99% of samples were inside the engine submission API; this diagnostic
loop includes initial cloning and final disposal, unlike the raw timing loop.
Its elapsed times are therefore not substituted into the benchmark tables.

## Raw engine execution

Both engines play the same deterministic nine-turn game: Mountains, Forests,
eight Lightning Bolts, two Grizzly Bears, one creature killed, one unblocked
attack, and a terminal win for player 1 at life totals **18 / -1**. The decks
are freeform scenario decks, not constructed-format legal. The larger run
adds unused basic lands; all plays and draws remain the same.

Median milliseconds per completed game, with minimum–maximum round means in
parentheses:

| Engine path | 60 cards per player | 240 cards per player |
| --- | ---: | ---: |
| Cantrip | **3.22** (2.84–3.46) | **3.66** (3.27–4.17) |
| Vizier search execution | **12.83** (12.23–13.80) | **24.12** (22.40–28.16) |
| Vizier production execution | **67.29** (65.67–70.51) | **157.43** (151.79–163.16) |

Cantrip is about **4.0× faster than Vizier search execution** and **20.9× faster
than production execution** on the 60-card scenario. The differences widen to
6.6× and 43.0× in the large-library stress case. This does not establish the
same ratios for other cards, decks, boards, or browser/WASM execution.

The raw timer excludes content loading, scenario parsing, initial engine
cloning, projections, decision selection, and assertions. It includes ordinary
engine submission and its internal work. Vizier uses 243 submissions; Cantrip
uses 186 answers. Both explicitly activate land mana abilities before casting;
Vizier then uses its normal payment continuation to spend the floating mana.
Each engine exposes and validates decisions differently, so per-command times
are not comparable across engines.

**The forward-play gap is not a search-fork cost:** no search forks or tree
navigation occur in the raw-game timed loop. Making search use undo/redo will
not, by itself, close that gap. The production/search gap also combines several
differences—hashes, rollback recording, receipts and history retention—and
does not isolate the cost of hashing alone.

Requested heap bytes allocated per game, measured in a separate build:

| Engine path | 60 cards: MiB / allocation calls | 240 cards: MiB / allocation calls |
| --- | ---: | ---: |
| Cantrip | 2.17 / 4,790 | 2.50 / 4,790 |
| Vizier search | 8.33 / 48,571 | 14.12 / 101,851 |
| Vizier production | 21.71 / 70,355 | 38.85 / 123,635 |

These are allocation traffic figures, not resident memory or retained tree
size. The raw evidence also records peak extra live requested bytes per batch;
prepared inputs and allocator overhead are outside that figure.

## Fresh and cached branches

The baseline clones an owned engine, executes one recorded command, and drops
the child. The undo arm executes on a working engine, then restores its parent.
Cantrip's fresh arm also disposes of the explored edge and replaces the tree
root inside the timer, preventing a repeated answer from becoming cached redo.
Both arms reuse a bounded set of parent positions. See the [method](README.md).

Median microseconds per branch, aggregated over every command boundary in the
game. Speedup is baseline median divided by undo/redo median:

| Engine / operation | 60-card clone | 60-card undo/redo | Speedup | 240-card clone | 240-card undo/redo | Speedup |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vizier, fresh execute and restore | 95.35 | 85.27 | **1.12×** | 194.86 | 153.23 | **1.27×** |
| Vizier, cached child visit | 25.21 | 14.35 | **1.76×** | 82.62 | 28.61 | **2.89×** |
| Cantrip, fresh execute and restore | 34.99 | 24.67 | **1.42×** | 60.72 | 33.69 | **1.80×** |
| Cantrip, cached child visit | 12.77 | 5.65 | **2.26×** | 29.79 | 5.61 | **5.31×** |

These rows compare strategies *within* each engine; the different command
granularities prevent interpreting them as matched cross-engine actions.
Cached rows exclude initial exploration in both arms. Vizier redo reapplies
committed events through its reducer and rebuilds inverses. Cantrip redo
restores lower-level writes, avoiding that reducer work.

For Vizier's fresh branches, allocated bytes fall from **151.43 to 65.28 KiB**
per branch at 60 cards (57% less), and **477.46 to 137.46 KiB** at 240 cards
(71% less). At 60 cards, allocation calls actually increase from 233.4 to 250.5
per branch: smaller allocations do not mean fewer allocations.

The 60-card fresh-branch improvement is modest: paired round speedups range
from 0.99× to 1.15×, with median 1.12×. At 240 cards, all seven paired rounds
favor undo, ranging from 1.22× to 1.38×, with median 1.33×. A ratio of medians
and a median of paired ratios are different statistics; the table uses the
former consistently.

Vizier's 60-card result also depends strongly on the operation:

| Command group | Boundaries | Clone μs | Make/unmake μs |
| --- | ---: | ---: | ---: |
| Pass, empty stack | 160 | 70.98 | **52.07** |
| Pass, occupied stack | 20 | **129.60** | 132.93 |
| Mana activation | 12 | **113.67** | 133.31 |
| Land play | 7 | **138.46** | 146.44 |
| Cast announcement | 10 | 50.28 | **27.79** |
| Target/payment choice | 18 | **172.07** | 185.75 |
| Combat declaration | 16 | 68.69 | **56.43** |

The aggregate is dominated by passes. These are command boundaries, not
complete bot decisions; a cast announcement can merely suspend for a choice.

## What to adopt

1. **Keep developing make/unmake for serial search.** Clone once to obtain an
   independently owned search root, then navigate it with reversible changes.
   Preserve forks for parallel workers and independent hypotheses. This
   experiment measures the engine component of `HypotheticalPosition::fork`,
   not its wrapper metadata or the complete search algorithm.
2. **Improve the journal before enabling it broadly.** Vizier already has
   [rollback inverses](../../crates/vizier-magic/src/state/event_journal.rs), but
   `zone_undo` clones affected game runtimes and directories. Its inverses are
   boxed closures. A compact typed journal recording only changed rows and
   fields is the useful idea in Cantrip's implementation. The land-play and
   payment results show why simply retaining today's inverses is insufficient.
3. **Treat cached revisits separately from new expansion.** Cantrip's
   [`goto`](../../../cantrip-rs/crates/cantrip-rules/src/lib.rs) moves through
   recorded writes; repeated `answer` calls can reuse an existing child.
   That benefit is real, but the benchmark does not measure how often our
   search revisits edges or the memory needed to retain them.
4. **Profile forward execution separately.** The raw-game gap remains after
   removing search copies from the timer. The large increase in Vizier
   allocation calls when only unused libraries grow is a concrete profiling
   lead. This experiment does not attribute that increase to a specific hot
   function.

Before integration, add correctness and performance cases for layers,
replacement effects, triggers, random outcomes, cancellation, work yields, and
subgames, plus an end-to-end search benchmark. The present feature assumes
the matching engine lineage and is not a production checkpoint API.

## Evidence and reproduction

Machine: Intel i7-9750H, 16 GiB RAM, macOS x86_64. Rust 1.98.0; both engines
linked into one release binary at opt-level 3, 16 codegen units, no debug info
or incremental compilation. This was a local machine, not an isolated runner.
Variant order alternates by round. Timing and allocation builds are separate.

Vizier base: `9305a2dd64360ef5cb624e8dac43e61f44e8680e`, plus this uncommitted
experiment. Cantrip: `0c86b29bb9eb3144401481198b0e7acd6a11af48`, clean.
Each evidence directory contains source and binary fingerprints, raw samples,
allocation counts, and a summary:

- [60-card evidence](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/60-card/summary.json): nine measured
  rounds, 30 games and 20 repetitions of each branch set per round.
- [240-card evidence](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/240-card/summary.json): seven measured
  rounds, 15 games and 10 repetitions of each branch set per round.
- Each run discards one warmup round. Allocation runs use two games and two
  branch-set repetitions, separately from the reported times.

```sh
python3 tools/engine-comparison/run.py --games 30 --rounds 9 --branches 20
python3 tools/engine-comparison/run.py --deck-size 240 --games 15 --rounds 7 \
  --branches 10 --output target/engine-comparison/results-240
```

Verification completed:

- Shared intermediate life/battlefield checks and final winner/life checks.
- Full typed replay equivalence for both engines after every timed game.
- Vizier full serialization, outcome and canonical-hash restoration at every
  boundary; redo equivalence; two nested full-game reversals; rejected-command
  restoration. Capture is scoped to the engine state, excluding preview states.
- Cantrip fork/forward/undo/redo state equivalence at every boundary.
- Three `vizier-core` transaction tests, including retained inverse ownership.
- Workspace all-target Clippy with the experiment feature, and standalone
  harness all-target Clippy with allocation instrumentation, both with warnings
  denied.
