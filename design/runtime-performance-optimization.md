# Runtime Performance Profiling and Optimization

Status: implemented

Updated: 2026-09-03

## Objective

Measure the production runtime after the middle-tier alignment and optimize the
paths whose wall time, allocation behavior, or growth curves threaten the
section 12 performance budgets in [the architecture](spec.md). The result must
remain fast as the catalog approaches 10,000 cards and game state approaches a
four-player Commander-sized board; a small current cardpack is not sufficient
evidence.

This work precedes milestone 4 of the early-expansions plan. In particular, the
linked-continuous and untap cards must not build on an unmeasured
characteristic cache or an effect-arena scan on every tap-state proposal.

Use these rules:

1. Establish an immutable, interleaved baseline before changing an algorithm.
2. Use structural counters and allocation measurements to explain wall time;
   do not infer a bottleneck from source shape alone.
3. Keep an optimization only when production timings improve, checked mode
   agrees with the complete reference calculation, and state, events,
   projections, hashes, and replay remain byte-for-byte equivalent.

## Scope and boundaries

This plan owns reducer and query latency, game-core resident dispatch, replay
throughput, allocation volume, peak and retained heap, and the scaling terms
behind those measurements. It includes native and release WASM measurements
where the browser ABI is part of the cost.

Separate work owns card behavior, the rules compiler, test-suite build time,
and semantic work prices for untrusted programs. The parked incremental
state-hash design remains parked unless these profiles identify complete state
hashing as a dominant term in a representative workload. Changes to a
persisted codec, canonical hash, public schema, or WASM ABI require the normal
version and migration boundary.

CI is currently unavailable, so every phase records reproducible local
evidence with the source revision, release artifact hashes, toolchain, machine,
and operating-system load. A future pinned-runner execution may confirm those
numbers, but it is not allowed to be the only acceptance proof.

## Current evidence and open questions

The Phase 5 transition probe is a useful smoke workload, not a representative
performance suite. It executes 101 commands in a small two-player Bolt/Bears
game. Its development-machine results reported reducer p95 of 0.552 ms, p99 of
0.760 ms, ordinary-query p95 below the 10 ms budget, and replay at 12,702
events/second. It also reported 15,032 characteristic lookups and 14 index
builds, but the fixture had no applicable continuous-effect candidates. It
does not cover a capacity cardpack, a large checkpoint, a mass untap, a
layer-dependent board, many mana sources, or heap use.

The release WASM parity fixture reported a 0.206 ms resident p50 and 0.229 ms
p95 against a 0.918 ms restore p50. The resident key SHA-256 hashes the complete
cardpack and checkpoint on every call. With the current 238 KiB cardpack, this
cost may account for most of the resident median; at the
8 MiB/10,000-definition capacity boundary it is linear catalog work on every
command. The timing breakdown and host-to-WASM copy cost have not yet been
measured, so those are hypotheses rather than baseline facts.

The first capacity-cardpack resident baseline confirmed that hypothesis. A
7,055,582-byte cardpack and 5,830-byte retained checkpoint took 58.7 ms
resident-core p50 over 100 samples, while host input copy took 1.35 ms p50. The
measured process retired 47,064,121,766 instructions. ABI 10 now sends only the
42-byte command on a generation-checked hit, makes resident latency independent
of cardpack size, and reduces the amplified process instruction count by 83.3
percent. The exact before/after evidence is in the Phase 2 report, which moved
with the game kernel to the hosted service.

The current characteristic index reduces the effects scanned per lookup, but
derivation still rebuilds the complete typed characteristics on each lookup.
The index is discarded on broad effect, relation, and zone event classes and
rebuilt lazily by evaluating affected-set policy across the state. There is no
cache of derived characteristics. Checked state validation now compares the
retained candidate map with a fresh complete effects scan after every checked
transaction; the L200/T500 profiles still need to determine whether index
rebuild or repeated derivation owns the next material cost.

The first L200 baseline found a separate quadratic term before either of those
choices: every target derivation derived all 200 permanents while searching for
static-contribution sources. A conservative source index reduces the L200
process from 11.85 billion to 183 million retired instructions and O2 from 5.54
billion to 3.73 billion. L200 peaks at 272,542 match-owned bytes and returns all
of them at teardown. Dependency-complete L200 exposes 723,200 repeated static
source derivations per 100 sweeps. T500 proves 1,000 invalidations coalesce into
one rebuild, then removes a separate quadratic undo-journal term: 108.88
billion to 4.44 billion retired instructions and 1.37 seconds to 11.3 ms p50
per 2,002-event turn. Its 1,004-object match-owned peak is 1,894,244 bytes with
zero residue. C4 then found repeated static cost and mana-permission source
discovery, not general characteristic recomputation, dominating an otherwise
bounded payment search. Query-local candidate reuse brings C4 payment from
902.561 ms to 3.397 ms p95 and reduces the 25-sample harness from 109.23
billion to 3.33 billion retired instructions. Its match-owned peak is 394,476
bytes with zero residue. A retained derived cache is rejected because the
integrated command meets budget and the complete-board diagnostic sweep does
not represent an ordinary command. See
[the Phase 4 wave report](runtime-performance-optimization.md#measurement-contract).

The proposal baseline scanned the complete effects arena for every proposal
kind. Tap and untap are proposal families, so mass untap and mana payment
multiplied that scan by the number of permanents. The consumed-effect set is
still cloned once per proposed event.

The proposal-index wave now replaces that production scan with a lazy,
incrementally maintained proposal-kind index. U100 shows a 100-fold reduction
in effects examined and a 25.0 percent whole-process retired-instruction
reduction. Its 200-effect match-owned peak is 314,860 bytes with zero teardown
residue. The X row checks 100 active replacement and prevention effects with a
populated consumed set in 1.527 ms p95 per 100 proposals and peaks at 64,141
match-owned bytes. The payment-tap row plans and commits three indexed taps in
2.894 ms p95 with a 228,628-byte match-owned peak. Phase 3 keeps the consumed
`BTreeSet` and is complete; see
[the Phase 3 report](runtime-performance-optimization.md#measurement-contract).

The first P32 baseline showed that automatic payment materialized 496 plans for
a 32-source `{2}` payment and returned no plan for payable `{3}` after the
4,096-node cap. The interchangeable-source waves bring uniform and flexible
rows below 10 ms, repair false unpayable results, and reduce the expanded P32
workload by 27.8 percent retired instructions. P32 now measures costed,
protected, sacrifice, preselected-source, and allocation rows. The current
production engine has no mana producer with riders or restrictions, so those
rows remain unsupported until such a producer lands. The integrated C4 row is
2.856/3.397/3.700 ms p50/p95/p99 with no visit-cap exhaustion, so Phase 5 is
complete. See
[the Phase 5 wave report](runtime-performance-optimization.md#measurement-contract).

Program verification is no longer an open implementation item. `CardPack`
verifies programs once at construction, stores each `VerificationReport` by
`ProgramId`, and production resolution calls `evaluate_verified`. Verification
failure rejects cardpack load or direct test evaluation instead of granting an
unlimited work budget. This plan adds a regression measurement proving zero
dispatch-time verifications; it must not implement a second cache.

O2 match-owned heap is now measured after shared immutable cardpack load. Ten
complete 101-command create/play/destroy lifecycles perform 2,209,860
allocations and allocate 112,567,970 bytes cumulatively, while preserving a
1,153,122-byte peak, 679,135 retained bytes, and zero teardown residue. Every
native workload row releases all match-owned memory, C4 peaks at 394,476 bytes,
and resident WASM reports seeded and post-command linear memory separately.
See [the allocation baseline](runtime-performance-optimization.md#measurement-contract) and
[the integrated closeout](runtime-performance-optimization.md#measurement-contract).

P32 now measures each payment variant in a separate match-owned allocation
window after shared pack load. The largest peak is 192,292 bytes, retained
state tops out at 160,660 bytes, and every row returns to zero after teardown.
Birds has the largest cumulative churn at 30,686 allocations and 1,057,040
bytes. See [the Phase 5 wave report](runtime-performance-optimization.md#measurement-contract).

## Measurement contract

### Harness

Replace the environment-controlled logic embedded in one combat unit test with
a dedicated performance harness. The harness owns deterministic fixture
construction, warmup, sample ordering, timing, and a versioned JSON report.
Fixture generation, cardpack compilation, checkpoint construction, state
cloning, and WASM instantiation are outside the operation timer unless a row
explicitly measures that lifecycle event.

Run timing and structural diagnosis as companion modes:

- The timing mode uses the ordinary uninstrumented release artifacts.
- The counter runner wraps the immutable artifact with Darwin
  `/usr/bin/time -lp`. It reports retired instructions, cycles, instructions
  per cycle, maximum resident set size, peak memory footprint, faults, and
  context switches. Host metadata collection and executable hashing happen
  after the measured child exits. Retired instructions provide the primary
  before/after signal; p95 and p99 wall time remain product budgets.
- The diagnostic mode executes the exact same fixture with counters enabled.
  Counters are owned by a profiling session or engine, not process-global test
  atomics, so concurrent engines cannot contaminate one another. They are not
  authoritative state and never enter checkpoints, events, hashes, or
  projections.
- The allocation mode uses a tracking allocator in the profiling executable.
  It establishes a baseline after shared cardpack load, then reports allocation
  count, allocated bytes, peak live bytes, retained live bytes, and teardown
  residue for the match-owned interval.

Every comparison uses one immutable binary and immutable input artifacts,
rotates baseline and candidate order, warms each path, and reports median,
p50, p95, p99, maximum, sample count, dispersion, retired instructions, cycles,
and process-memory counters. Use enough iterations to make sub-millisecond
operations measurable as a batch without moving setup inside the timer. A
phase report includes raw JSON paths under disposable
`target/performance`, a checked-in summary, and an explicit statement when a
suspected optimization was rejected.

### Workload matrix

| ID | Fixture | Timed boundary and purpose |
|---|---|---|
| O2 | Ordinary two-player Bolt/Bears transcript | Preserve current reducer, query, projection, replay, and resident smoke measurements. |
| R10K-S | Deterministic 10,000-definition cardpack with a small match | Separate cardpack copy, cardpack identity, checkpoint identity, restore, dispatch, serialization, and host round-trip costs. |
| R10K-L | The same cardpack with a large live checkpoint | Expose checkpoint copy/compare, state hash, validation, and resident retention costs. |
| U100 | 100 permanents untapping with 0, 40, and 200 mostly irrelevant effects | Measure proposal lookups, effect candidates, consumed-set work, and event/reducer latency. |
| L200 | 200 live objects with locked, attachment, static, count-based, and layer-dependent effects | Measure characteristic index builds, affected-set evaluation, derivation phases, invalidation, and cache behavior. |
| L200-conditions | 200 permanents, four guarded global modifiers, absent and late matching witnesses | Measure permanent-set queries, candidate scans, earlier-layer reads, and allocation costs. |
| T500 | Mass token creation and a trigger-heavy turn | Exercise repeated mutation, index invalidation, live-object growth, and transaction p95/p99. |
| P32 | 30 and 32 mana sources with mono-color, five-color, flexible, costed, sacrifice, rider, and protected-source variants | Measure legal-action and auto-payment search growth and worst-case plan selection. |
| C4 | Four-player Commander-shaped state combining 30+ sources, many permanents, attachments, and continuous effects | Measure the integrated query/reducer budgets and the 12 MiB heap target. |
| X | Replacement/prevention chains and custom IR at verified limits | Preserve the spec's adversarial semantic and work-budget coverage. |
| Replay | Long ordinary and large-state batch logs | Enforce at least 10,000 replayed events/second/core and identify hashing or validation dominance. |

`R10K-S` and `R10K-L` reuse the checked-in capacity policy: 10,000 definitions
and an artifact no larger than 8 MiB. The small and large checkpoints are both
measured with current and capacity artifacts so the slope with respect to pack
bytes and state bytes is visible. `L200`, `T500`, and `C4` record live players,
objects, effects, relations, stack items, decisions, triggers, and continuation
frames alongside timing and memory.

### Required counters

Retain the existing canonical-hash, full-validation, characteristic-index,
lookup, scan, and candidate counts, then add:

- resident input bytes copied; cardpack and checkpoint identity operations;
  resident hits, misses, restores, dispatches, encodes, and output bytes;
- proposal-family queries; total effects examined; indexed candidates examined;
  applicable interceptions; consumed IDs copied or examined; and per-kind
  counts including tap and untap;
- characteristic derivations; candidates; per-layer applications and ordering
  passes; affected-set policy evaluations; index rebuilds and dirty reasons;
  derived-cache hits, misses, bypasses, evictions, and invalidated objects;
- payment searches; source and activation-option counts; nodes visited; branches
  pruned; candidates materialized; maximum depth; plan-limit exhaustion; and
  characteristic lookups caused by preference ranking;
- programs verified at cardpack load and programs verified during dispatch;
- allocation count and bytes, peak and retained bytes, plus live arena counts.

The retained-characteristics cache was rejected, so cache hit, miss, bypass,
eviction, and invalidated-object counters are not applicable to the final
runtime. The report retains the rejection evidence rather than emitting zeros
that imply a dormant production cache. Resident fixture reports include
response, checkpoint, committed-batch, open-decision, continuation, and full
projection snapshot byte sizes. Projected command-delta bytes and durable
storage acknowledgment latency remain host-boundary measurements, not native
reducer counters.

Counters must establish an asymptotic claim. For example, a resident hit must
show no cardpack-byte walk, a proposal lookup must examine the selected kind's
candidates rather than every effect, and an unaffected-object update must not
invalidate every derived characteristic.

## Optimization plan

### Phase 0: Freeze the baseline and cost model

Status: complete. Clean timing, diagnostic, allocation, and release-WASM
artifacts cover the full matrix. The reports include artifact hashes, retired
instructions, match-owned heap, WASM linear memory, and ABI input/output bytes.
The custom-IR row executes at the verifier's bounded-collection limit and
proves that oversized input fails closed without per-evaluation verification.
See [the closeout](runtime-performance-optimization.md#measurement-contract).

1. Add the workload builders and machine-readable harness without changing a
   runtime algorithm.
2. Capture native release timing for all rows and release WASM timing for the
   resident rows. Break the resident result into host copy, identity check,
   restore or hit, command dispatch, checkpoint/output encoding, and host copy
   out.
3. Capture allocation baselines for O2 and C4 after shared immutable packs are
   loaded. Measure native match-owned memory and WASM linear-memory growth and
   retained buffer capacities separately; do not substitute whole-process RSS
   for either number.
4. Record the percentage of wall time and growth slope owned by each candidate
   path. Rank work by measured contribution and by violation of a required
   scaling property, not by current-source complexity.
5. Confirm and lock the evaluator result: one verification per program during
   pack load, zero during command, query, replay, and projection loops, and a
   fail-closed invalid-program case.

Acceptance:

- The harness reproduces the existing O2 semantic result and emits complete,
  versioned JSON from one command.
- Repeated runs use an immutable binary and inputs, interleave sample order,
  and stay within a documented noise band.
- All section 12 workload classes and memory fields have a baseline or an
  explicit unsupported reason.
- No optimization phase begins without its relevant baseline and counter
  evidence.

### Phase 1: Add checked reference paths before caches

Status: complete. Proposal and characteristic complete-scan validation, the
supported P32 exhaustive oracle, and checked/production preflights for each
matrix row are implemented.

1. In checked mode, recompute characteristic candidates from a complete effects
   scan and compare the complete ordered `(EffectId, part)` result with the
   index result. Exercise every affected-set policy, attachment changes,
   effect creation/change/removal, zone changes, and snapshot restore.
2. Provide the same complete-scan comparison for the proposal index before the
   production path starts using it. Comparison includes filtering, kind,
   priority, effect identity, proposal family, and deterministic order.
3. Add small generated differential fixtures for characteristic derivation and
   payment search. The payment reference exhausts small source sets without the
   production visit cap and compares the complete chosen plan and payment
   record.
4. Compare checked and production execution over every matrix transcript:
   outcome, complete event batches, final state, canonical hash, projection,
   decision, continuation, and replay result.

Acceptance:

- Deliberately omitting an index dirty event makes a checked test fail.
- Deliberately dropping or reordering a candidate makes a checked test fail.
- Reference work is confined to checked/test profiling modes and does not
  appear in production timing artifacts.

### Phase 2: Remove catalog-sized work from resident hits

Status: complete. See the Phase 2 report in the hosted service. The large-state profile
also identifies full checkpoint/output encoding as a remaining state-sized
cost; later matrix and replay work own that result rather than reintroducing
catalog bytes to the command ABI.

1. Use Phase 0 evidence to decide whether hashing or host-to-WASM copying owns
   the capacity-pack slope. Do not merely cache a digest while continuing to
   copy and scan the complete pack under a different name.
2. Split the resident contract into a full seed/restore path and a compact
   resident-advance path. Seed verifies the complete cardpack once and retains
   its digest, kernel, last exact checkpoint bytes or identity, and an opaque
   resident generation. Advance proves it refers to that resident generation
   and submits only per-command input. A missing resident, generation mismatch,
   worker restart, artifact change, or checkpoint mismatch takes the existing
   full restore path.
3. If the current single-call ABI is retained as an intermediate step, compare
   checkpoint bytes with the retained prior output rather than SHA-256 hashing
   them. Cardpack digest reuse is valid only when the seed/advance contract
   proves the caller did not replace the bytes; pointer, length, or an
   unverified caller-supplied hash is not sufficient.
4. Update the shared TypeScript and Wasmtime hosts together. Version the ABI if
   its exports or input contract changes, while retaining parity tests for the
   restore fallback.
5. Run resident hit/miss, duplicate command, idempotency, resume-work,
   reconnect, worker restart, old-artifact rejection, and forced-restore
   transcripts byte-for-byte in both paths.

Acceptance:

- The diagnostic counter reports zero cardpack bytes hashed or compared on a
  resident hit. If compact advance lands, it also reports zero cardpack and
  checkpoint input bytes copied on that hit.
- Resident-hit latency is effectively independent of cardpack size: the
  current-pack and capacity-pack distributions differ by no more than the
  larger of 10 percent or the measured noise band after state size is held
  constant.
- The capacity fixture improves materially without regressing O2 resident p95
  by more than 5 percent outside noise.
- Every miss restores from exact bytes, and outputs, checkpoints, state hashes,
  and hit diagnostics match the defined contract.

### Phase 3: Index proposal interception by proposal kind

Status: complete. Candidate lookup, checked validation, and deterministic
snapshot-load population are implemented. See
[the Phase 3 report](runtime-performance-optimization.md#measurement-contract).

1. Use U100, X, and payment-tap profiles to establish the current
   `events × proposal families × effects` term and the allocation share of the
   consumed-set clone.
2. Add a non-authoritative `ProposalKind -> ordered candidate EffectId` index.
   Populate it at snapshot load and maintain it on effect create, change, and
   removal. Duration and event-specific applicability remain candidate-time
   checks. Preserve the existing `(priority, effect, proposal)` ordering.
3. Validate every lookup against the Phase 1 complete scan in checked mode.
   Index storage is omitted from records, checkpoints, equality, and canonical
   hashing and is rebuilt deterministically after restore.
4. Optimize the consumed-effect overlay only if allocation evidence shows it
   is material. Prefer membership over a borrowed base set plus damage
   prevention IDs; do not add a bespoke container without a measured win.

Acceptance:

- With 200 irrelevant effects, tap/untap examines only candidates registered
  for that proposal kind; the full-scan counter remains zero in production.
- Adding, changing, removing, expiring, consuming, and restoring replacement
  and prevention effects preserves the complete ordered result.
- U100 reducer p95/p99 and allocations improve materially, O2 stays within 5
  percent outside noise, and checked/production transcripts remain identical.

### Phase 4: Bound characteristic recomputation

Status: complete. L200 covers dependency ordering, T500 covers mass mutation
and lazy rebuild behavior, and C4 covers integrated static/global pressure,
allocation, and the derived-cache rejection. See
[the Phase 4 wave report](runtime-performance-optimization.md#measurement-contract).

This phase has separate measured decision points. Do not introduce a derived
cache merely because lookups are numerous.

1. Profile L200, T500, and C4 by derivation stage. Separate index rebuild and
   affected-set evaluation from base characteristics, counters, designation
   effects, layer ordering/application, static contributions, and dynamic
   object-count queries.
2. If rebuilds dominate, make the candidate index incrementally maintainable
   for locked, per-part, and attachment-scoped effects. Dirty only the affected
   effect/object/relation entries. Dynamic policies without an exact dependency
   description continue through a correct fallback rather than receiving an
   incomplete cache entry.
3. If repeated derivation dominates, first publish a typed dependency table for
   every characteristic contributor. Add a per-object derived-characteristic
   cache keyed by the smallest sufficient revision set: object/base-zone
   facts, counters and designations, controller and relations, applicable
   continuous effects, turn/phase facts, and any declared global count or
   static-contribution dependencies. Unclassified or data-dependent policies
   bypass the cache.
4. Maintain reverse dependencies so local changes invalidate affected objects
   rather than clearing the entire cache. Batch invalidations through one
   committed event transaction to prevent a mass-token sequence from
   rebuilding the same unaffected entries repeatedly.
5. In checked mode, recompute every cache hit from the complete derivation and
   compare the full typed `ObjectCharacteristics`, not a subset of fields. Also
   compare index candidates with the Phase 1 full scan after every dirty event.
6. Account for candidate and derived-cache retained bytes in O2 and C4. Compact
   or reject the cache if its latency benefit does not justify its heap cost.

Acceptance:

- L200 demonstrates correct dependency ordering, T500 demonstrates bounded
  invalidation under mass mutation, and C4 covers static/global dependencies.
- An object-local change does not rebuild or invalidate unrelated object
  entries. Global dependencies invalidate exactly the objects subscribed to
  them, and unclassified dependencies take the reference fallback.
- Cache hit, miss, bypass, rebuild, invalidated-object, and affected-policy
  counters explain the measured latency change.
- Reducer p95 is at most 5 ms, reducer p99 at most 20 ms, and ordinary legal
  query p95 at most 10 ms on the representative fixtures. O2 does not regress
  outside 5 percent/noise and memory remains within the section 12 targets.

### Phase 5: Bound automatic payment search

Status: complete. The supported P32 capability matrix and general-search
evidence are complete, and C4 closes the integrated large-board row. See
[the Phase 5 wave report](runtime-performance-optimization.md#measurement-contract).

1. Profile P32 and C4 with the payment counters. Distinguish source discovery,
   mana-ability characteristic queries, combination search, `spend_mana`,
   candidate materialization, rider-equivalence checks, and preference ranking.
2. Preserve the current semantic contract: minimum source count first,
   deterministic preference ordering, source-use restrictions, activation
   costs, riders, protected sources, and `None` when no unique safe automatic
   plan exists.
3. Choose the algorithm from evidence. Candidate techniques include feasibility
   lower bounds, grouping equivalent activation options, branch ordering,
   branch-and-bound against the best preference tuple, and memoization or
   dynamic programming by remaining requirements, normalized mana pool,
   already-used sources, and rider state. Do not memoize a state that omits an
   order-sensitive activation cost or semantic rider.
4. Avoid cloning the complete option/source vectors for every attempted source
   count. Materialize only the winning plan and the payment records needed to
   prove rider equivalence.
5. Differentially compare generated small searches with the exhaustive Phase 1
   reference. Keep explicit behavior and a counter for the 32-source and
   4,096-visit policies; a cap must not silently turn a legally payable cost
   into a false engine-level illegality.

Acceptance:

- P32 legal-action query p95 is at most 10 ms and no matrix fixture exhausts
  the visit cap without an explicit, tested fallback.
- Nodes and materialized candidates grow according to the chosen bounded state
  space rather than raw source combinations on the adversarial fixtures.
- All exhaustive small cases choose the same plan and payment record, and O2
  legal-action timing does not regress outside 5 percent/noise.

### Phase 6: Heap and integrated closeout

Status: complete. The final clean matrix records native and WASM memory,
repeated lifecycle teardown, ABI input/output bytes, and every supported
latency budget. State-hash profile 23 publishes the canonical Merkle root and
uses an ephemeral incremental tree during replay. The final 10,000-batch rows
reach 38,304 events/second for O2 and 29,558 for C4. Checked and test replay
compare each incremental update with a full reconstruction. See
[the closeout](runtime-performance-optimization.md#measurement-contract) and
[completion audit](runtime-performance-optimization.md#measurement-contract).

1. Repeat allocation measurements after every retained index or cache lands.
   Report cardpack bytes separately from match-owned state, derived indexes,
   resident kernel, ABI input/output buffers, transient peak, and bytes retained
   after match teardown.
2. Run the complete matrix from immutable release artifacts in timing,
   diagnostic, allocation, checked, production, native, and applicable WASM
   modes. Include at least one long replay and one repeated create/destroy loop
   to expose unintended retention.
3. Require ordinary two-player match-owned heap at or below 4 MiB and the
   Commander-shaped fixture at or below 12 MiB, excluding shared immutable
   packs. Record allocations, peak, retained bytes, and live arena counts as
   required by the spec.
4. Refresh the lightweight reference-performance gate to select a small stable
   subset of the matrix without making routine verification depend on all
   profiling workloads. Keep full capacity, allocation, and adversarial runs as
   an explicit local release/performance command.
5. Publish a closeout report with before/after distributions, growth curves,
   counters, heap results, rejected experiments, and remaining parked work.
   Resume early-expansions milestone 4 only after the closeout is reviewed.
6. Re-read and update the normative card-addition process so future card and
   mechanic work selects the affected runtime workload, checked reference,
   structural counters, behavior-hash review, compliance transport, and
   test-only budget boundary without profiling ordinary data-only cards.

Acceptance:

- All section 12 reducer, query, replay, and heap targets pass on the recorded
  machine, with no checked/production semantic difference.
- A resident command performs no catalog-sized work; proposal lookup is
  candidate-indexed; characteristic recomputation/invalidation is bounded by
  declared dependencies; payment search meets the 32-source query target; and
  dispatch performs zero program verification.
- Every optimization has both a wall-time result and a structural explanation.
  Rejected hypotheses remain recorded so they are not repeatedly rediscovered.
- The normative card-addition process carries the runtime and compliance
  verification rules established by this plan.
- The worktree is clean after the final verified commit and push.

## Decision and rollback rules

- A scaling violation can justify work even when today's small fixture is
  fast. The phase must still demonstrate the predicted slope change.
- For a constant-factor optimization, require at least a 5 percent change
  in retired instructions on a representative workload. Wall-time results
  must agree in direction or remain inside their recorded noise band. Prefer a
  20 percent instruction reduction before accepting a cache with meaningful
  complexity or retained memory.
- If two approaches are statistically indistinguishable, retain the simpler
  current implementation and record the rejected experiment.
- Any mismatch in checked reference output, replay, event bytes, state hash,
  projection, or decision rolls back the optimization before further tuning.
- Any heap-budget failure blocks adding another retained cache. Reduce entry
  size, narrow lifetime, or use a bypass policy before proceeding.
- Benchmark thresholds are not tuned by shrinking fixtures or excluding slow
  valid samples. Fixture or threshold changes require a separate explanatory
  commit.

## Verification, commits, and pushes

Use these boundaries for every phase:

1. Land the harness, counter, or reference oracle separately from the algorithm
   it will measure. Run its focused unit/differential tests and one short
   profiling fixture.
2. Land one algorithmic change at a time. Run focused tests, its baseline and
   candidate benchmark interleaved from one release artifact, and the relevant
   checked/production equivalence cases.
3. Run `scripts/verify.sh --fast` at each coherent non-public implementation
   boundary. Run the production `scripts/verify.sh` for any ABI, codec, hash,
   shared-state, publication, or phase boundary.
4. Commit and push each green phase immediately; do not wait for CI before
   starting independent work. Record the source commit in the phase report.
5. Run the full performance matrix at Phases 0 and 6 and the affected rows at
   every intervening phase. Never put fixture construction or Rust compilation
   inside the 120-second test-execution budget measurement.

Commit messages follow [the repository convention](commit-messages.md) and
name the runtime boundary being changed rather than the motivating card.
