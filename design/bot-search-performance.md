# Independent bot search performance

Status: active

The [latest root-budget reservation](#first-horizon-root-budget-reservation)
completes the previously failing shuffled duel. Earlier candidate measurements
below remain historical; browser latency is still a separate gate.

Owned-continuation native parity and paired profiling pass. All 24 V8 fixtures
pass native/WASM/TypeScript host parity under prototype policies v5 and v6.
Policy v6 completes the previous payment-stall duel; that
harness used unshuffled starting decks and cannot establish tactical quality.
Its shuffled replacement exposed a scored cast/pay/cancel loop. Shared
reversible planning passes the reduced regression and native gates, then reaches
a different unscored-budget stop at decision 428. The checkpoint below records
this unresolved full-duel result. Decision latency remains open.

The [minimax prototype](bot-minimax.md) needs useful decision latency while
running the complete production rules for each admitted hypothesis. This
record separates measured costs from proposed optimizations. It does not
change the search's semantic work limits or claim stronger play.

## Reproducible public-input profiler

The hosted service's `simulation_profile` game-kernel example reads a frozen fixture's
cardpack, permitted observation and search request. It samples and materializes
independent worlds through the same native APIs as `SimulationKernel`. A
diagnostic wrapper measures the nine `SearchPosition` methods without changing
their arguments, ordering, actions, keys, transitions or budgets.

After each search it compares the complete encoded report with `expected.pb`.
Expected results are not inputs to search. The profiler never reads the
fixture's trusted host checkpoint or dispatch-state files. Wall-clock timers
exist only in the example; rules and policy still use deterministic budgets.

Build and run it in the hosted service against the vizier commit that
produced the fixture schema:

```sh
CARGO_BUILD_JOBS=2 cargo build --locked --release -p vizier-game-core --example simulation_profile
target/release/examples/simulation_profile 5 FIXTURE_DIRECTORY
```

## V7 baseline, September 9, 2026

Source: `845bd7d23`, with only the profiling example added. Rust release build,
Intel Core i7-9750H at 2.60 GHz, macOS 26.3. Five repetitions per fixture, two
sampled worlds. No agent compilation ran during these measurements. The first
repetition is included. These are desktop native measurements, not browser or
mobile promises.

| Public fixture | Median materialization ms | Median search ms | Nodes | Rules work | Completed depth |
| --- | ---: | ---: | ---: | ---: | ---: |
| payment | 2.424 | 300.342 | 414 | 5,120 | 1 |
| mixed-payment | 5.130 | 483.179 | 196 | 10,400 | 1 |
| ability-ready | 2.360 | 313.258 | 469 | 3,760 | 1 |
| ability-target | 2.554 | 278.755 | 404 | 3,240 | 1 |
| cleanup | 2.443 | 710.961 | 612 | 16,992 | 2 |

All 25 complete reports matched the frozen native reference bytes, including
scores, selected actions, incomplete-action indicators and work statistics.
`fork_after`, including its forced continuations, took about 81–97% of search
time. The next largest cost in the ability fixtures was legal-action generation
at roughly 11–12%. Key construction and leaf evaluation were smaller costs.

A separate ten-second native stack sample of repeated mixed-payment searches
found production execution, full canonical hashing and allocation in the hot
path. About one third of sampled leaf stacks were SHA-256 compression; this
does not identify a safely removable hash. The full sample and original runs
are retained locally at `/tmp/vizier-v7-profile-sample.txt` and
`/tmp/vizier-v7-profile-baseline.log`. The immutable profiling executable is
`/tmp/vizier-simulation-profile-v7`.

## Owned forced continuations

`advance_forced` already owns its current hypothetical child, but previously
forked and discarded that engine again for every forced singleton action. The
optimization consumes that owned child through the same production
command/work implementation. The first search branch still forks, preserving
its parent. It adds no transition cache, retained world inventory or new rules
model.

A small typed snapshot retains only the pre-transition facts used to classify
reversible planning: certification, private state hash, actor, semantic-pending
status and planning-completion status. Its predicate must remain exactly the
same. Tests compare full hypothetical engine records, legal actions, keys,
horizon classification and work-limit boundaries, including payment and stack
progression. Frozen native reports provide an independent before/after check.

Two focused native tests pass across settled, pending-payment, selected-payment
and stack states, including zero work budgets and rejected actors. Fifty paired
searches (five per executable per fixture, alternating execution order) reproduce
the exact frozen V7 report bytes. The source change is integrated into the V8
worktree; the combined 1,106-test native library gate passes and WASM parity
remains pending. The separate V8 removal
of non-portable AutoPay changes the action tree, so these paired V7 speedups do
not predict V8 end-to-end decision latency.

| Fixture | Paired original median ms | Owned continuation median ms | Reduction |
| --- | ---: | ---: | ---: |
| payment | 616.489 | 592.297 | 3.9% |
| mixed-payment | 1,046.542 | 911.495 | 12.9% |
| ability-ready | 709.328 | 668.311 | 5.8% |
| ability-target | 554.746 | 561.216 | -1.2% |
| cleanup | 1,550.186 | 1,277.126 | 17.6% |

Absolute timings drifted from the earlier baseline, so compare the alternating
pair within this table, not absolute values across the two runs. The target
fixture's roughly 1% difference is not a demonstrated improvement. Forced-action
heavy cases show the largest benefit, consistent with the removed copies.
Logs: `/tmp/vizier-v7-profile-paired-before.log`,
`/tmp/vizier-v7-profile-paired-owned.log`, and `/tmp/vizier-v7-owned-tests.log`.
The retained candidate is `/tmp/vizier-simulation-profile-v7-owned`.

Broader hash-cache or projection-cache changes require their own invalidation
proof; these measurements do not authorize skipping those semantics.

## V8 explicit-payment baseline

The current V8 policy orders payment commitment first and excludes certified
pending-planning cycles. Five release runs per fixture reproduce all 20 frozen
native reports exactly. No compilation ran during measurement. Each request
allows 256 nodes and 10,000 work units per world, with two requested samples.
An unscored first candidate can exhaust the first world's budget before the
other sample is evaluated.

| Fixture | Median materialization ms | Median search ms | Nodes | Rules work | Completed depth |
| --- | ---: | ---: | ---: | ---: | ---: |
| spell-ready | 5.575 | 406.280 | 259 | 3,696 | 1 |
| spell-target | 4.626 | 380.926 | 256 | 3,984 | 0 |
| counter-payment | 10.336 | 382.602 | 256 | 4,016 | 0 |
| spell-target-removed | 13.905 | 256.013 | 256 | 2,456 | 0 |

These failures exhaust nodes rather than rules-work limits. The latter three
rows have no completed root candidate and cannot be dispatched by the tightened
V8 host. Increasing time alone would not establish useful play. The next
experiment groups repeated choices of the same basic-land definition within
the prototype policy, preserving distinct colors and the ordered payment
prefix. The full production action API remains the comparison owner.

Baseline binary: `/tmp/vizier-simulation-profile-v8-before-source-groups`.
Log: `/tmp/vizier-v8-profile-before-source-groups.log`. The complete immutable
24-fixture archive and its executables are at
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-v8-policy3-baseline-_r5ugd5z`.
The fixture generator
accepts an explicit optional node budget, recording the resulting limits in
the request and its numeric sidecar; no production default changes with it.

An explicit budget ladder confirms that `spell-target` and `counter-payment`
remain unscored at both 1,024 and 4,096 nodes. The latter takes about six seconds
including fixture setup and search. The departed-target case completes depth
one at 1,024 nodes and depth two at 4,096. These are diagnostics, not proposed
shipping defaults. Logs are `/tmp/vizier-v8-budget-MODE-NODES.log`.

## V8 ordering and payment-policy experiments

`simulation_ordering` is a native diagnostic that reads only the same public
fixture inputs. Unlike the exact-report profiler, it deliberately changes
policy ordering or omissions and prints the resulting candidate coverage and
node/work counts. It does not write expected reports or dispatch to a live host.
No experiment becomes the production prototype policy merely by appearing here.

The grouped policy still leaves `spell-target` and `counter-payment` unscored
at 1,024 and 4,096 nodes. Grouping does let `spell-target-removed` finish depth
two at 1,024 nodes (1,249 total nodes / 11,768 work across two worlds). Trying
pass-first ordering on pending stacks completes a scored departed-target
candidate at 256 nodes per world, but does not rescue the other two cases at
1,024. Skipping further sources once commitment is available still leaves the
counter-payment case unscored at 4,096. These results do not justify declaring
the portable spell-policy gate complete.

The next diagnostic uses production-typed remaining requirements and the
fixed-basic-source output owner to avoid staging unusable colors. The native
metadata API preserves all legal choices, singleton groups, exact source
identity and ordered prefixes. Policy omissions remain separate and explicit.
Logs: `/tmp/vizier-v8-ordering-experiment.log` and
`/tmp/vizier-v8-no-overpay-experiment.log`. Their node/work counts are useful;
wall times during concurrent development are not paired release measurements.


The combined `opponent-targets` diagnostic (basic-source grouping, relevant
mana, same-definition cast pruning and opponent-directed target preference,
with pending-stack passes ordered first) produces scored results in all three
hard cases at 1,024 nodes per world. `spell-target` completes depth one with
1,266 total nodes / 10,344 work, `counter-payment` depth two with 1,984 / 17,136,
and `spell-target-removed` depth two with 212 / 1,856. At 256 per world the
spell target scores one candidate and the departed target completes depth two;
the counter-payment case still has no scored result. These are debug node/work
measurements, not release or browser timing claims. Log:
`/tmp/vizier-v8-opponent-targets-experiment.log`.

The prototype integration is policy v5, with full native legal actions retained
for other consumers. Same-definition cast copies and opponent-directed targets
are heuristic selections; their knowledge/history or value equivalence is not
asserted. When no opponent-directed target exists the original target list
remains available. Cancellation remains available throughout. The first V8
portable spell fixture budget is explicitly 1,024 nodes / 40,960 work per world;
retained fixtures keep their existing budgets. No kernel ceiling, browser
worker deadline or shipping default changes with this fixture choice. Native
policy regressions pass; portable/full-duel validation remains required.

## Policy v5 release gate and payment failure

The optimized native build passed after 1,121 combined library tests and
workspace Clippy. Frozen binaries, source hashes and 24 fixture logs are in
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-v8-policy5-3r3mci5z`.
`build-manifest.json` pins the exact source and executables. This archive must
remain unchanged when correcting the failure below.

Twenty-three native fixtures produce scored actions with validated live
dispatches. `spell-payment` fails at depth zero after only 158 nodes and 1,320
rules-work units, below its 1,024 / 40,960 per-world budget. The host rejects
that unscored report. The other nine spell fixtures pass, including recursive
departed targets. These are useful partial results, not a completed V8 gate.

The fresh-root full duel (`bot_match 3000 3 2 targeted-spells 1024`) then stops
at decision 178, turn seven, postcombat main. Its pending payment has no scored
action after nine nodes / 80 work. Prior decisions performed two spell casts,
two activated abilities and ordinary mulligan/turn handling; one earlier
payment committed from a scored depth-one prefix. There was no fallback.
The log and counters are `bot-match.log` in the archive above.

No Cargo build ran concurrently with this duel. Diagnostic search times were
p50 23.214 ms, p95 265.871 ms and maximum 834.477 ms; import p50 4.381 ms,
p95 8.052 ms, maximum 9.516 ms. These describe the incomplete 178-decision run,
not a repeated benchmark or browser latency promise. Its 11,246 total nodes,
201,256 work and 1,808 cycle exclusions motivate investigating the interaction
between deliberate policy omissions and exhausted planning continuations.
Increasing node budgets is not supported by these failures.

A reduced generic regression reproduces the control-flow error at three nodes
and two work units: an exhausted policy subset containing only a certified
ancestor cancellation returns `Interrupted`, aborting a separate real progress
alternative. The before-fix trace is
`/tmp/vizier-v8-policy-coverage-before.log`. The correction separates exhausted
enumeration within the selected policy from full legal-action coverage. It
must keep unknown bounded prefixes indeterminate, omissions visible in reports,
and native forced continuations restricted to a full legal singleton. A native
pending-Bolt regression with one Mountain, four Islands and duplicate counters
reproduces the same dead-end trace at 427 nodes / 3,928 work, also below its
1,024 / 40,960 budget (`/tmp/vizier-v8-targeted-payment-before.log`).

The correction passes all 17 planning tests, including maximizing/minimizing
policy subsets, genuine bounded prefixes, cache on/off comparisons and the
full-coverage invariant. The native payment regression now completes depth one
at 755 nodes / 6,872 work with both payment and cancellation scored, under the
same budget. After traces were removed, the complete library gate passes 1,126
tests (843 MTG, 249 wire, 34 GameCore), and workspace Clippy passes. Logs are
`/tmp/vizier-v8-policy-coverage-after.log`,
`/tmp/vizier-v8-targeted-payment-after.log`,
`/tmp/vizier-v8-coverage-combined.log` and
`/tmp/vizier-v8-coverage-clippy.log`. The original release fixture and full-duel
rerun still require the corrected optimized binaries; reduced regressions do
not substitute for those gates.

The corrected optimized matrix now passes all 24 native fixtures. Its frozen
binaries and source hashes are in
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-v8-coverage-j4jg_y58`;
`fixtures/native-matrix.json` records a complete passing sweep, all input/output
hashes, 16 declared priors and both mixed-payment commit triples. The original
`spell-payment` case now scores depth one at 1,204 total nodes / 9,800 work
across two worlds; deeper interruption is reported. `counter-payment` completes
depth two at 1,978 / 17,088. Budgets are unchanged.

The corrected full duel passes the original turn-seven failure, then stops at
decision 222, turn nine, precombat main. This time the pending payment genuinely
uses the 1,024-node per-world ceiling (35,144 work) without scoring its first
candidate. The preceding payment choice scored depth two. This is a different
remaining search-budget problem, not recurrence of the low-node cycle error.
The archive's `bot-match.log` retains both decisions. The run performed three
casts, three activations and two committed payments, with no fallback.

No Cargo build ran during that duel. Its incomplete-run search times were
p50 19.227 ms, p95 499.781 ms and maximum 3,331.170 ms; import p50 4.642 ms,
p95 8.565 ms and maximum 10.539 ms. It used 21,027 nodes, 426,352 work and
4,762 cycle exclusions across 222 attempted decisions. These are diagnostics,
not a repeated benchmark or complete-game performance result. Further payment
search profiling is required. Current V8 WASM builds/validation proceed against
the frozen engine and passing 24-fixture matrix; full-duel success remains open.

`simulation_fixture` now retains public inputs and a diagnostic
`search-report.pb` before host preparation, while writing positive
`expected.pb` only after the host accepts a scored action. Use a fresh output
directory for every candidate; both the example and matrix runner reject reused
directories. A diagnostic report is never a passing fixture.
The trusted comparator's checkpoint stays outside bot inputs. The search
correction and native fixture matrix pass. Complete-duel success remains pending.

## Corrected V8 portable boundary

The corrected archive above now also contains the dedicated simulation module,
the authoritative Game module, and `wasm-manifest.json`. Both optimized builds
completed from the frozen corrected sources. All 24 cases pass each of
`check-simulation-search-wire.mjs`, `check-simulation-wasm.mjs` and
`check-simulation-host.mjs`; `portable-matrix.json` records the complete passing
72-check sweep and per-case logs. This includes exact report, translated action,
result and full post-dispatch checkpoint parity, with mixed-color commitment
checks, separate memories, stale roots and the simulation memory/export bounds.

| Artifact | Raw bytes | gzip level 9 bytes | SHA-256 |
| --- | ---: | ---: | --- |
| Dedicated simulation | 6,793,350 | 1,934,548 | `f5f6dcaf3be03c5f9214406d238ca7342cdf0f4462abbd9ce8b87988fe8f170a` |
| Authoritative Game | 11,387,774 | 2,803,290 | `28920fe36ef9b607a92b2a308a9b0ef452dbf9ec7d99e583b872c528bbb239e2` |

The V3–V7 simulation modules reject the new contract while their Game ABI 10
hosts still initialize. Retained V2 analysis and Game ABI smoke checks pass.
The worker/session sweep passes at the default 1,500 ms deadline for declared,
ability-target, departed ability source and recursive departed spell target
fixtures. Both worker and session checks time out for spell-target,
spell-payment and counter-payment. `worker-boundary-matrix.json` retains those
failures. Exact synchronous parity does not establish usable browser latency.

The lifecycle scripts now accept an explicit optional diagnostic deadline from
1 to 10,000 ms and print it with their result. Their default is unchanged and
the worker test still requires its deliberate 1 ms job to time out. A separate
longer-deadline sweep tests lifecycle correctness; it cannot turn the failed
default-deadline sweep into a performance pass.

That separate sweep passes both worker and session checks for spell-target,
spell-payment and counter-payment with an explicit 10,000 ms limit per job.
The unchanged default path also passes the declared fixture after the script
change. `worker-diagnostic-matrix.json` records these results separately. Every
job still compares exact report/action bytes and tests reuse, supersession,
cancellation, timeout, stale results and recovery.

The actual unscored-payment recovery test also passes. Its first execution
exposed a fixture issue: restoring the native checkpoint canonicalizes its byte
encoding (47,488 to 47,515 bytes), so supplying the original bytes again caused
a restore rather than a resident hit. The test now adopts the first restore's
returned checkpoint and forbids all later restores on that host. It verifies a
real worker's rejected unscored report, unchanged public facts, normal-budget
recovery and exact live response/checkpoint parity through a resident dispatch.
No production restore, worker deadline or fallback policy changed for this test.

## Corrected V8 native decision costs

Five optimized repetitions per fixture, two worlds, no concurrent Cargo work.
All 40 complete encoded reports match their frozen references. The executable
is the corrected archive's original `bin/simulation_profile`; input budgets
come from each archived request. The later duel-capture wrapper is not involved.

| Fixture | Median materialization ms | Median search ms | Nodes | Rules work | Completed depth |
| --- | ---: | ---: | ---: | ---: | ---: |
| payment | 2.324 | 224.863 | 362 | 3,664 | 2 |
| mixed-payment | 5.136 | 143.973 | 126 | 2,176 | 2 |
| ability-target | 2.947 | 244.932 | 308 | 2,464 | 2 |
| cleanup | 2.735 | 699.816 | 612 | 16,992 | 2 |
| spell-target | 4.651 | 1,683.793 | 1,266 | 10,344 | 1 |
| spell-payment | 5.476 | 1,593.545 | 1,204 | 9,800 | 1 |
| counter-payment | 10.283 | 2,369.518 | 1,978 | 17,088 | 2 |
| recursive departed spell target | 17.205 | 78.635 | 62 | 912 | 2 |

Production branching/transitions still account for approximately 76–96% of
search time. Larger spell cases already exceed 1.5 seconds in this native
measurement, consistent with their worker deadline failures. These are current
costs, not a paired speedup against a prior policy with different choices and
budgets. `profile-corrected.log` and `profile-corrected-summary.json` retain all
repetitions, exact-report assertions and method counters in the corrected
archive. Browser rollout and full-duel performance remain unproven.

## Capturing an unscored duel decision

The native `bot_match` example accepts an opt-in `VIZIER_BOT_CAPTURE_DIR`.
The directory must be absent and its parent must already exist. It records
decision 221 and any unscored root, preserving the compiled public pack,
declared inventories, viewer-permitted observation, ordered payment prefix,
known mana order, typed remaining requirements/source groups, full and policy
action prefixes, sampled hypotheses and preceding accepted action. Hypotheses
are labeled assumptions; the previous action belongs to its previous root's
handle namespace. No live engine or checkpoint enters the capture helper.

```sh
VIZIER_BOT_CAPTURE_DIR=/tmp/vizier-new-payment-capture \
  target/release/examples/bot_match 222 3 2 targeted-spells 1024
```

An example-only `SearchPosition` wrapper attributes fork attempts, returned
work and completion kinds to each root action and sampled world. It forwards
the original methods, keys, limits and returned children and runs search only
once. Each world has at most 8,192 detailed counter buckets, with overflow
counted separately; each output file is capped at 32 MiB. These counters do
not expose individual forced steps inside a returned production transition or
the generic runner's internal node/path stop reason. Capture timings include
instrumentation and are not interchangeable with the uninstrumented profiler.

Three focused example tests pass: output-directory/parent protection, record
bounds/selection, and exact plain-versus-traced report/statistics parity.
Workspace Clippy passes after the diagnostic additions. The default example
path retains direct, uninstrumented `belief_minimax` execution.

## Avoiding repeated payment cancellation in prototype policy v6

The diagnostic duel reproduces decision 222 and the original aggregate search
statistics exactly. Its immutable runner, manifest and capture are at
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-v8-payment-capture-nkxj89l3`.
The permitted root is Ironroot Treefolk with one Mountain already selected,
three Islands and one Forest remaining. Paying its remaining `{3}{G}` requires
all four sources. The other player has no permanents; the acting player's
other hand cards are basic lands.

All 1,025 attempted forks occur in the first sampled world under its first
root PaySource candidate: 436 further source selections, 432 cancellations,
140 commitments, nine casts and eight passes. The commitments account for
28,000 of 35,144 rules-work units, including forced resolution. There are no
optional response, target or ability branches in this trace. The search has
431 cycle exclusions, no cache hits and no scored common candidate; the second
world is not reached. Payment-order and cancel/re-announcement paths, rather
than response tactics, cause this particular failure.

Prototype policy v6 adds a path-context flag. After the search itself takes a
successful, certified fixed-basic PaySource with zero committed horizon cost,
it omits CancelPayment from that payment's child choices. Every actual/freshly
imported root retains cancellation, as do newly announced payments. Commit,
cancellation and other transitions reset the flag. Native source validation,
ordered payments, full legal actions and forced-continuation rules are unchanged.
The policy queries the original parent's typed source metadata once after a
successful reversible source transition; this extra cost needs measurement.

The omission remains explicitly incomplete, and a bounded prefix is retained
if filtering would empty it. Both the policy transposition identity and planning
cycle identity include the flag; identical native states with different policy
choices cannot share those entries. The viewer's information key is unchanged.
This is a measured policy experiment, not a new rules-level payment equivalence
or a reason to normalize source order. Simulation ABI 6/schema 8 are unchanged.

The reduced five-mana payment fails before the change at 1,024 nodes / 10,456
work with 423 cycle exclusions. It passes afterward at the same limits. Three
additional native regressions pass for fresh-root cancellation and distinct
policy keys, context reset after commit/new announcement, and bounded nonempty
prefixes. Each tested policy transition compares complete native records and
work/horizon accounting with the unwrapped production adapter. Logs are
`/tmp/vizier-v8-payment-policy-before.log` and
`/tmp/vizier-v8-payment-policy-after.log`. Prior v5 artifacts remain preserved
and are not relabeled as v6 evidence.

## Policy v6 native results and duel setup correction

The combined library gate passes 1,130 tests (847 MTG, 249 wire, 34 GameCore),
the three diagnostic tests pass, and workspace Clippy, Rust formatting and
architecture checks pass. Frozen optimized binaries, source overrides and the
passing 24-case native matrix are retained in
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-v8-policy6-fz1dt_r2`.
The archive's `build-manifest.json` pins HEAD and every override/binary hash.

The unchanged duel command completes at decision 396 by Player 1 reducing
Player 2's life to zero. It uses 41,299 nodes / 819,896 rules-work units, with
10 interrupted searches, 389 reports with intentional action omissions and
zero unscored decisions. It accepts four casts, four payment commitments and
six activations. Import p50/p95/max is 7.072/14.513/23.682 ms; native search is
57.050/1090.745/4564.900 ms. No build or other bot measurement ran concurrently.

This run proves progress through the previous five-mana payment failure, but
inspection found a setup defect: `new_complete_match` preserves supplied deck
order. `targeted_deck` groups its twenty lands before its twenty nonlands, and
the engine draws from the vector's end. Player 2 kept and therefore saw only
nonlands throughout this duel. Player 1 mulliganed, invoking the production
shuffle. The passive Player 2 board is explained by that fixture construction;
it is not evidence of a routing or evaluator-perspective defect. Replace the
duel setup with `new_shuffled_complete_match` using the same explicit seed and
retain a regression for reproducible mixed opening hands. A shuffled duel and
tactical comparison remain required before making playing-strength claims.

Five repetitions on each of eight frozen v6 fixtures pass complete report-byte
equality, recorded in `profile-native.log` and `profile-native-summary.json`:

| Fixture | Materialize median ms | Search median ms | Nodes | Rules work | Depth |
|---|---:|---:|---:|---:|---:|
| payment | 3.280 | 84.088 | 82 | 912 | 2 |
| mixed-payment | 7.532 | 169.218 | 98 | 1,952 | 2 |
| ability-target | 3.629 | 289.952 | 308 | 2,464 | 2 |
| cleanup | 3.254 | 882.790 | 612 | 16,992 | 2 |
| spell-target | 6.301 | 2,756.863 | 1,166 | 9,496 | 1 |
| spell-payment | 7.426 | 2,603.811 | 1,126 | 9,128 | 1 |
| counter-payment | 17.158 | 1,472.947 | 668 | 5,872 | 2 |
| spell-recursive-target-removed | 31.977 | 141.470 | 56 | 864 | 2 |

These are current native costs, not a paired speedup comparison. Policy v6
intentionally changes descendant choices and therefore search reports/work;
the earlier v5 timings were measured separately. The reduced payment and
counter-payment node counts corroborate less cancellation work, but larger
spell fixtures remain too expensive. Portable v6 results are recorded below.

The corrected shuffled harness now passes all six example tests: three retained
capture/trace checks and three new setup regressions. Both fixed-seed opening
hands contain lands and nonlands, the full per-player inventories and physical
components are conserved, opposing hands remain hidden in each viewer's
projection, and repeated initialization gives identical state and batches.
Workspace Clippy and the optimized harness build pass. Its new source overrides
and binary are frozen in the archive's `shuffled/` directory; the original
unshuffled binary remains intact. The normal shuffled full duel is pending.

Both v6 WASM builds pass, and all 85 recorded production source overrides still
match the native candidate. `wasm-manifest.json` records the artifacts:

| Module | SHA-256 | Raw bytes | gzip-9 bytes |
|---|---|---:|---:|
| Dedicated simulation | `7c2c55a72c43428afd8e1bf6df52ecf02f3bfb36f07917d10743f25b75ff3937` | 6,788,643 | 1,934,213 |
| Full Game | `bc12c085551d0476d15aef440cf9facdfc0efa1d088ab1d461f0658fc04f65d7` | 11,384,944 | 2,803,981 |

Strict TypeScript compilation also passes into the archive's `compiled-host/`.
The frozen-fixture portable sweep passes all 72 checks: 24 wire reports, 24
dedicated-WASM comparisons and 24 TypeScript host comparisons. It preserves
complete search-report bytes and host dispatch/checkpoint parity, independent
instances, stale roots, bounded imports and mixed-payment commitments. The
runner verifies every fixture file against the frozen native manifest before
using it. Results and exact commands are in `portable-matrix.json`. No Cargo
work runs alongside these checks.

## Shuffled duel and uninformed replanning

The v6 worker/session sweep passes at the default 1,500 ms deadline for declared,
ability-target, ability-source-removed, recursive departed spell targets and
counter-payment. Spell-target and spell-payment each fail both default checks
with the actual deadline error. All four pass separately at the explicit
10,000 ms diagnostic deadline. Actual unscored-payment rejection/recovery,
retained V3–V7 compatibility, V2 analysis and ordinary Game ABI 10 smoke checks
pass. `worker-boundary-matrix.json` is complete, with `defaultPassed=false` and
`diagnosticsPassed=true`. The counter-payment result is one passing sweep, not
a percentile latency guarantee or a changed production deadline.

The corrected shuffled duel stops at decision 117, turn five, because the same
permitted root has been visited five times. Both players develop lands and one
Bolt resolves. All 116 searches complete depth three without interruption or an
unscored result. There are 6,492 nodes, 86,128 rules-work units and 787 planning
cycle exclusions. The repeated actual actions are Cast, PaySource, CancelPayment.
The run is a failure of fresh-root progress, not a completed duel or node limit.

The repeated candidate reports are:

| Decision | Candidate | Sum across two worlds | Range |
|---|---|---:|---|
| 108 | Cast Prodigal Sorcerer | 197 | 50..147 |
| 108 | Pass | 116 | 58..58 |
| 109 | Select a blue source | 197 | 50..147 |
| 109 | Cancel | 116 | 58..58 |
| 110 | Select the next blue source | 197 | 50..147 |
| 110 | Cancel | 205 | 58..147 |

The bot has three Islands, one newly played and selected for the pending
Sorcerer. Its hand contains that Sorcerer, two Bolts, two Forests and a Treefolk;
the opponent has two Mountains, one tapped, and a Bolt in the graveyard. Both
hands contain six cards and both libraries 31. No private live state is needed
to reproduce this input.

The optional capture now includes each root's second visit as well as the
original decision-221 and unscored selection. It retains bounded records and
labels previous actions as belonging to the previous handle namespace. Six
example tests and workspace Clippy pass. A frozen diagnostic rerun at
`shuffled/repeat-capture/` reproduces the same reports, aggregate nodes/work and
decision-117 failure. Its three captured roots are 108, 109 and 110. Comparing
both sampled worlds' zone definitions, owners and order across all three roots
gives exact equality (`hypothesis-comparison.json`); sample churn is excluded.

The score signature exposes strategy fusion inside one reversible transaction:
after cancelling, independent per-world searches can select Pass in one world
and recast in the other, crediting 58 + 147 despite no new information. Fresh
root policy context also differs from the planned descendant. Root-action
aggregation alone does not couple those later target/payment/cancel choices.

The correction under implementation couples zero-horizon continuations across
the worlds: common actor, permitted information and action mapping, one shared
continuation chosen by aggregate value, then ordinary per-world search after
committed progress. Individual-world TT scores cannot represent a coupled
frontier. Retain node/work/path bounds, cancellation for legitimate external
payment correction, and explicit mismatch/cycle/interruption results. This does
not claim an equilibrium solution for later hidden-information decisions.
The new generic two-world regression and typed real-payment regression must
pass before replacing any frozen v6 evidence with results from that correction.

The real-payment regression is now reduced in
`simulation_replanning_tests.rs`. It authors only the captured semantic
observation and public inventories, then samples its two worlds normally with
the original bot-owned seed. Running it against frozen v6 reproduces exactly
PaySource 197 (50..147) and Cancel 205 (58..147), at completed depth three with
the original 1,024-node / 40,960-work per-world limits. The assertion fails for
the intended tactical reason, as recorded in `shuffled/replanning-baseline.log`.
The test also requires root cancellation to remain offered and the original
hypothetical roots to remain unchanged. No authoritative match or checkpoint
is an input to this regression.


## Shared reversible planning checkpoint

The `joint-reversible-v1` ensemble keeps one common target/payment/cancel
continuation across sampled worlds until committed progress. The captured real
payment regression passes at depth three with the original per-world limits,
keeps cancellation offered, chooses PaySource, and leaves both parent worlds
unchanged. All 46 generic search tests pass, including useful cancellation,
common-action cycle exclusion, incompatible frontier rejection, partial-budget
handling and the 128-frame path bound. A read-only review found no blocking
unwinding, accounting or cache-fence defect. Coupled frontiers deliberately do
not reuse per-world transposition values. Exclusion can mean no *common*
noncyclic continuation, even when individual worlds have different progressing
plans.

The complete native gate passes 1,138 library tests (855 MTG, 249 wire and
34 GameCore), six example tests and workspace Clippy. Release builds, all 24
fresh native fixtures, Rust formatting, architecture, dependency-policy,
packaged-source checks and strict TypeScript compilation pass. The candidate
archive is
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-v8-joint-v1-et7hsgwp`.
Its source overrides and executable hashes are frozen separately from prior
v6 evidence. Simulation ABI 6/schema 8, Game ABI 10 and prototype policy v6
remain unchanged; the ensemble planning revision is a separate artifact label.

The production-shuffled duel uses the same seed and limits as the failed
117-decision run: 3,000-decision cap, depth three, two worlds and 1,024 nodes /
40,960 rules-work units per world. With opt-in diagnostic capture, it passes
both earlier payment failures and reaches decision 428, turn 16 precombat main,
Player 2 priority. Life totals last reported are 15 and 4. Search then completes
no common scored root candidate. The host/harness rejects the diagnostic Cast
fallback, so **the duel fails rather than silently submitting an unscored move**.
This is not another observed repeat loop: the failing root is on its first
visit, and no second-visit captures occur during the run.

Across 428 searches the run consumes 85,149 nodes and 1,532,192 rules-work units;
24 searches are interrupted, 427 report policy omissions, and one is unscored.
It accepts nine casts and payments, three activations, thirteen land plays and
four nonempty attack declarations. The final unscored report consumes 1,367
nodes / 10,952 work across both worlds. The frozen permitted input and sampled
hypotheses are in `duel-capture/decision-000428.txt`; the earlier decision-221
capture and compiled cardpack are alongside it. No authoritative checkpoint is
an input to those diagnostics. The native harness reconstructs each decision
from permitted facts.

Diagnostic import p50/p95/max is 6.137/12.742/16.214 ms; search is
59.848/3618.810/13884.264 ms. The instrumented process takes 232.42 seconds with
25,452,544 bytes maximum resident set size reported by macOS `time -l`. This is
one whole native harness process, including authoritative match, search and
trace bookkeeping; it is not a dedicated-WASM peak or a paired memory/performance
comparison. No other bot benchmark or Cargo build ran concurrently. Keep these
numbers separate from uninstrumented profiler measurements.

The remaining budget stop is parked as a reproducible search-efficiency case.
Do not increase a shipping deadline, dispatch unscored fallbacks, drop cards or
claim a terminal result to turn this run green. The [checkpoint handoff](bot-checkpoint.md)
owns final portable verification, durable archive location and resume order.


Both checkpoint WASM builds pass and match all 88 runtime overrides frozen
with the native candidate. All 72 portable checks pass: 24 wire reports,
24 dedicated-WASM comparisons and 24 TypeScript host comparisons. Default
1,500 ms worker/session checks pass for five scenarios (ten checks); spell-target
and spell-payment each fail both checks with the actual deadline error. All
four pass at the separate 10,000 ms diagnostic deadline. Actual unscored
rejection/recovery, session lifecycle, retained V3–V7 compatibility, V2 analysis
and ordinary Game ABI 10 pass. The complete worker matrix deliberately records
`defaultPassed=false`, `diagnosticsPassed=true`.

The candidate, prior v6 archive and retained compatibility inputs are copied
and hash-verified outside temporary storage at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-09-v8-joint-v1`.
The checkpoint handoff records module hashes, local source tag and reproduction
paths. The only Rust edit after artifact freeze is the reviewed one-line
`excluded_actions` documentation correction, recorded with before/after hashes
in `post-build-documentation.json`; no executable code changed. No backend main
merge, remote push, deployment or browser policy switch accompanies this pause.


## First-horizon root budget reservation

The resumed frozen runner reproduces the decision-428 diagnostic byte-for-byte
(SHA-256 `c5212bd8a1100e2aad8c366af2a9bc46c6b67abdb0c443043ad29d0d1bc688dd`).
The initial ordered root domain is Cast then Pass. The cast expands many shared
payment plans and downstream counterspell responses, exhausts one world's
1,024-node budget, and prevents Pass from being scored. No transition reports
a rules-work limit. The combined final report has 1,367 nodes / 10,952 work.

The candidate reserves an equal share of each world's remaining node/work
budget for unvisited roots on the first horizon only. Unspent shares remain
available to later candidates. Interruption discards that candidate's score,
continues the sweep, and marks the report interrupted/truncated. A reported
candidate must still finish the same horizon in all worlds; deeper interruption
retains the previous complete comparison. No shipping budget, deadline, card
admission rule, Game ABI or hidden-information input changes.

The exact captured observation and seeded materialization regression returns
scored Pass at depth one using 686 nodes / 5,496 work, with interruption reported.
These counts describe a different incomplete comparison, not a paired speedup
or proof that passing is optimal. Equal reservation can also prevent an
expensive candidate from finishing where a serial search would have scored it.
No scheduling policy guarantees a useful result under every finite budget.
Tests retain useful cancellation, coupled choices, all-world scoring, parent
immutability, path/work/node bounds and unchanged ample-budget optima.

The combined gate passes 1,140 library tests and six example tests. All 24
fresh native fixtures and 72 native/WASM/TypeScript comparisons pass. The
dedicated 128 MiB simulation module is rebuilt; its authoritative host is the
retained V8 Game ABI 10 module, deliberately checking compatibility without
rebuilding or deploying hosted game code. Workspace Clippy, formatting and
architecture pass. A medium-reasoning read-only review found no correctness
blocker and noted the reservation/order tradeoff above.

The same production-shuffled fixture completes after 458 decisions with a
Player 1 life-total win. There are zero unscored decisions, 25 interruptions,
457 reports with policy omissions, 87,554 nodes and 1,552,008 rules-work units.
It submits nine casts/commitments, three activations and six nonempty attack
declarations. No repeated-root capture occurs. This is a completion regression,
not a strength benchmark. Native fixture generation and WASM compilation ran
concurrently with part of this duel; its logged wall times are not a comparative
performance measurement.

Default 1,500 ms worker/session gates remain 10/14 passing. Spell-target and
spell-payment each fail both wrappers with the deadline error; all four pass
separate 10,000 ms diagnostic retries. The shipping deadline is unchanged.
Unscored rejection/recovery, session lifecycle checks within the session
harness, retained V3–V7 compatibility, V2 analysis and Game ABI 10 pass. Browser
latency remains a blocker.

Immutable binaries, source diff and untracked-source copies, build/hash manifest,
fixture manifests, baseline reproduction, complete duel and portable/worker
logs are retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-09-root-share-v1`.
The preceding V8 archive remains frozen.


## Immutable actor projection cache

The root-share baseline spends approximately 2.2–2.3 seconds per native
spell-target/payment search. Instrumentation attributes roughly 72% to
transitions and 21% to legal actions. Action enumeration, source policy facts,
and command translation repeatedly construct the same production projection.

Each hypothetical position now lazily retains one immutable actor Context,
including its viewer projection and semantic handle maps. Identical forks share
that allocation. Both transition entry points discard the cache before any
production engine mutation; non-actor viewers always construct separate views.
Failures are not cached. No authoritative engine cache, schema, evaluation,
search policy, deadline, node limit or rules-work accounting changes.

The cache lifetime depends on the hypothetical engine and root bindings being
immutable between transitions. Internal additions that mutate either must
invalidate it. The cache is bounded to one actor projection per retained
position; its memory is released with the position/forks. Tests compare cached
views with fresh production projections across payment, cancellation, actor
changes and unchanged siblings. A medium-reasoning review found no current
production mutation bypass.

Validation and paired measurements are recorded in
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-09-context-cache-v1`.
The baseline archive remains unchanged. Exact frozen reports are the acceptance
criterion for this representation-only optimization.

Three interleaved native baseline/candidate runs, without concurrent builds or
benchmarks, preserve byte-identical reports. Median search time falls from
2,278.369 to 1,394.314 ms for spell-target (38.8%) and from 2,161.321 to
1,282.073 ms for spell-payment (40.7%). Counts remain respectively 1,524/1,445
nodes and 12,416/11,720 work. Legal-action instrumentation falls from roughly
470 ms to 10–12 ms; transitions also avoid repeated parent projections.

The fresh dedicated WASM module passes all 14 worker/session checks under the
unchanged 1,500 ms default, including both previously failing scenarios in both
wrappers. No extended-deadline retry is needed. Unscored recovery, session
lifecycle, retained V3–V7 compatibility, V2 analysis and retained Game ABI 10
pass. This demonstrates these local fixture deadlines, not general latency or
full monster-deck coverage.

All 24 native frozen-report comparisons and 72 wire/WASM/TypeScript checks pass.
The combined library suite passes 1,141 tests. No full duel is rerun for this
representation-only change; the prior completed duel remains baseline evidence.

Workspace Clippy, architecture and all 48 formatting roots pass. A separate
native two-fixture process measurement reports maximum resident size of
18,722,816 bytes baseline and 21,626,880 bytes candidate (about 2.8 MiB extra).
This is a bounded-fixture allocation tradeoff, not a whole-game or WASM peak
measurement. Portable checks pass under the unchanged 128 MiB WASM ceiling.

## Worker deadline cost profile

The 9 September follow-up separates worker initialization, observation loading
and search using the retained `2026-09-09-semantic-setup-v1` module and compiled
client. This profiles an existing artifact, not a fresh build of the subsequent
native semantic-choice additions. Evidence, runnable diagnostic scripts, raw
worker CPU profiles and SHA-256 inventory are retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-09-deadline-profile-v1`.

Three rounds each create a fresh worker for spell-target, spell-payment and
declared fixtures, then issue two sequential decisions per worker. All 18
responses match the retained expected bytes under the unchanged default
1,500 ms per-decision deadline. Module compilation occurs before the timer,
as in the existing worker gate. The logged overall elapsed time spans both
decisions and must not be mistaken for one decision's deadline cost.

| Stage | Observed duration |
|---|---|
| Worker creation through ready | 36–70 ms |
| Load request through loaded | Usually 0.2–0.8 ms; first load 7.6 ms |
| Spell-target search | 956–1,281 ms |
| Spell-payment search | 892–1,020 ms |
| Declared search | 27–38 ms |

A separate one-round spell-target CPU profile uses a 10,000 ms diagnostic
deadline to avoid truncating the profile. It is not deadline acceptance. Of
1,714 worker samples, 602 (35%) include full `IncrementalStateHash::from_state`
construction in their call chain; SHA-256 compression accounts for 480 (28%)
self samples. These percentages overlap. This points to repeated state hashing
as an optimization candidate, not evidence that all of that work is removable.

Search dominates these cases. Moving the timer past initialization would not
address that cost. Preserve production fence validation, canonical hashes and
exact search reports when evaluating any optimization. In particular, an
in-flight cursor's expected base hash is not independent proof of the current
state hash. Reuse requires an audited mutation/invalidation invariant, including
suspended choices and cancellation; no such optimization is introduced here.

The 18 passing decisions do not replace the broader worker/session matrix or
resolve the previously observed deadline failures. Repeat exact native/portable
parity and the full default-deadline gates against any rebuilt candidate.
