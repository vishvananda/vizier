# Vizier / Cantrip engine experiment

Status: experimental diagnostics; CPU parity remains open

[Measured results and recommendations](RESULTS.md) from 28–29 October 2026.
The raw result files those pages cite (about 120 MB) stay on the `codex/engine-performance-20261028`
branch, so the links point at that branch's commit.

Runs both local engines in one release binary with the same compiler and release
profile. Requires `cantrip-rs` beside the Vizier checkout. Neither repository is
fetched or updated by the runner. This is an isolated Cargo workspace: the
comparison dependencies do not enter Vizier's application build.

For cross-running the original scenario and compliance corpora, use the
[cross-engine compliance adapters](../cross-engine-compliance/README.md).

```sh
python3 tools/engine-comparison/run.py
```

When building the generated Cantrip card crate on Linux, use a 32 MiB
compiler thread stack:

```sh
RUST_MIN_STACK=33554432 python3 tools/engine-comparison/run.py
```

## Search comparisons

The default comparison uses the vertical slice. To measure the same
game with the full supported catalog, build both revisions with
`--features supported-pack` and save the executables separately. The
scenario name gains a `-supported` suffix so the paired runner rejects a
mixed comparison. Pack loading stays outside the timed loop. Include
60, 240 and 960 cards per player to expose observers whose work grows
with the number of unused cards in libraries.

Use Cantrip's native release profile for both engines. Its benchmark profile
inherits release. Build from a clean environment with the same Rust toolchain,
Cantrip revision and system allocator for both Vizier revisions. Leave CPU,
linker and allocator overrides unset. Exclude profile-guided builds and
post-link rewriting from these measurements. `run.py` compares the two
release profiles before building. Both runners reject common environment
overrides. When comparing preserved binaries, check their build settings
when you create them. Their hashes identify the executables but cannot
verify which flags were used to build them.

`--search-only` retains transcript preparation and priority checks. It times
equal numbers of complete Search and Cantrip games, reversing engine order
each round and checking final states outside the timer. Round zero warms
both engines. The default mode also times Production and branch traversal.

```sh
RUST_MIN_STACK=33554432 cargo build --release --locked \
  --manifest-path tools/engine-comparison/Cargo.toml --bin engine-comparison \
  --target-dir target/engine-comparison
target/engine-comparison/release/engine-comparison --search-only \
  --games 24 --rounds 5 --deck-size 60
```

For a paired comparison, preserve the executable from each checkout with
the same harness. Stop competing builds and keep the process on one idle
physical core. On Linux, prefix the command with `taskset -c` and an
available logical CPU number.

```sh
python3 tools/engine-comparison/compare-search.py \
  --baseline /path/to/before --candidate /path/to/after \
  --output target/performance/search --games 24 --rounds 5 --pairs 4 \
  --deck-sizes 60 240
```

The runner reverses process order each pair. In the new output directory,
`summary.json` records both binary hashes, the games, and the median thread
CPU per game for both engines. Each ratio divides Search by Cantrip from the
same executable. Keep all rounds and review the per-process load records
alongside the ratios.

For throughput across independent games, add `--group-width 4` to the
Search command, the paired runner or the hardware counter runner. Both
engines advance one command per game in turn until that group finishes.
The last group can be shorter. Width one measures the scheduling overhead.
Omit the option to measure ordinary sequential play. Keep widths separate
when comparing binaries. The scripts check the reported width.

The benchmark uses identical transcripts within a group. This measures
reuse when games take similar paths. For an adaptive policy, pass a slice
of independent Search engines to `MagicEngine::run_search_group`. Supply
the next command for each position and use the original slice index to
associate outcomes with positions. A policy may finish a line by returning
`None`. The caller chooses the width by chunking its positions. This API
discards completed history, so use disposable forks.

### Search hardware counters on Linux

Use the same default release executable for both engines. The runner
uses Linux `perf` control pipes to enable events after warmup and game
setup, then disable them before final-state comparisons and disposal.
Each process plays both engines and counts only one. The order reverses
between groups and between pairs. Each counter group must run without
multiplexing. The commands below use Broadwell events. Check `perf list`
on other CPUs and choose equivalent groups supported by that PMU.

```sh
binary=target/engine-comparison/release/engine-comparison
python3 tools/engine-comparison/perf-search.py --binary "$binary" \
  --output target/performance/counts-60 --cpu "$cpu" \
  --games 16 --rounds 3 --pairs 3 --deck-size 60 \
  --group cycles,instructions,icache.misses,icache.ifdata_stall,itlb_misses.walk_duration \
  --group cycles,instructions,branches,branch-misses,int_misc.recovery_cycles \
  --group cycles,instructions,cycle_activity.stalls_mem_any,cycle_activity.stalls_l1d_miss,cycle_activity.stalls_l2_miss \
  --group cycles,instructions,idq_uops_not_delivered.core,uops_retired.retire_slots,uops_issued.any \
  --group cycles,instructions,l2_rqsts.code_rd_hit,l2_rqsts.code_rd_miss,itlb_misses.walk_completed \
  --group cycles,instructions,mem_load_uops_retired.l1_miss,mem_load_uops_retired.l2_miss,mem_load_uops_retired.l3_miss \
  --group cycles,instructions,idq.dsb_uops,idq.mite_uops,dsb2mite_switches.penalty_cycles \
  --group cycles,instructions,cycle_activity.stalls_total,resource_stalls.sb,dtlb_load_misses.walk_completed \
  --group cycles,instructions,br_misp_retired.conditional,br_misp_retired.ret,idq_uops_not_delivered.cycles_0_uops_deliv.core
```

Set `cpu` to an idle logical CPU with an idle sibling. Repeat with
`--deck-size 240` and a fresh output directory. The CSV files preserve
each group. The summary takes the median per game across captures of each
event. Inspect the counters together. A cycle can appear in multiple
stall events, and counter diagnostics have their own overhead. Use the
separate paired timing run for performance claims.

For the [code footprint investigation](../../design/engine-performance.md#search-cache-misses-and-stalls),
record samples in separate runs. These raw event selectors are specific
to the Broadwell PMU. The first run samples cycles, instruction fetch
stalls and mispredicted branches. The second captures short hardware
call stacks for fetch stalls and load misses in L2.

```sh
python3 tools/engine-comparison/perf-search.py --binary "$binary" \
  --output target/performance/locations --cpu "$cpu" --games 40 --rounds 18 \
  --record 'cycles/period=350029/u,cpu/event=0x80,umask=0x4,period=100019/u,cpu/event=0xc5,umask=0x4,period=1801/upp'
python3 tools/engine-comparison/perf-search.py --binary "$binary" \
  --output target/performance/stacks --cpu "$cpu" --games 32 --rounds 8 \
  --record 'cpu/event=0x80,umask=0x4,period=146969/u,cpu/event=0xd1,umask=0x10,period=2153/upp' \
  --call-graph
perf script --no-inline -F event,ip,sym,dso -i target/performance/stacks/0-0-raw_game_search.data
```

For each engine and event, group sampled instruction addresses into
4 KiB pages and rank pages by sample count. Count the smallest set
covering 90% of samples. Repeat with symbol names in place of pages.
Keep processes separate because their addresses can differ. For call
stacks count a function once per sample regardless of recursion.

For independent captures without call stacks, use the same sample count
for each event and engine. This reduces the bias from sampling one engine
more often. The command reports the median over 15 reproducible draws
without replacement. It ranks 64-byte, 256-byte and 4 KiB address regions
and symbols separately. Use a sample count no larger than the smallest
event count in any file.

```sh
python3 tools/engine-comparison/search-footprint.py --samples 10000 \
  target/performance/locations/0-0-raw_game*.data
```

## Instruction counts under load

On supported macOS hosts, count process instructions and cycles around the same
measured closures with the optional `instruction-counts` feature:

```sh
python3 tools/engine-comparison/run.py --instruction-counts \
  --games 100 --rounds 7 --branches 1 --deck-size 60
```

For a preserved executable, build `engine-comparison` with
`--features instruction-counts` and run its usual arguments. Both engines use
the same instrumentation and release settings. The feature adds no engine
instrumentation. It reads macOS `proc_pid_rusage` V4 counters before and after
the measured closure, outside the elapsed-time interval. Raw games exclude
preparation, initial engine/command clones and final-state verification.

`process_instructions` and `process_cycles` are process-wide totals for each
sample; divide by `units` for counts per game or traversal. They include work
charged to the process and counter/clock overhead, so use batches and compare
repeatability. All process threads contribute; the harness runs game execution
serially. Unsupported or non-increasing readings are `null`, never zero-cost
samples; `run.py --instruction-counts` refuses missing counters. Counter values
are null when the feature is disabled, and allocator builds remain separate.

Instructions per game let us test reductions in executed work without waiting
for thermal recovery. They do not measure instruction latency, cache stalls or
contention. Cycles and elapsed time retain those sensitivities. Keep instruction
reductions separate from speedup claims and verify final CPU parity with clean
timings. `compare-revisions.py` reports paired instruction reductions whenever
both preserved timing executables provide the counters.

## Finding scan candidates

The separate AST census inventories iterator starts, `for` inputs, and possible
bulk work without building either engine. It records source locations, enclosing
functions, syntactic loop/callback nesting, and heuristic test/reference labels.
Run it from the repository root; optional positional arguments replace the
default source roots.

```sh
mkdir -p target/scan-audit
cargo run --locked --manifest-path tools/scan-census/Cargo.toml \
  --target-dir target/scan-census > target/scan-audit/census.json
```

The default roots cover MTG game/state code and the engine/core crates. For all
Rust files under `crates`, including the rules evaluator, content model, cold
compilers and frontends, pass that root explicitly:

```sh
cargo run --locked --manifest-path tools/scan-census/Cargo.toml \
  --target-dir target/scan-census -- crates > target/scan-audit/workspace-census.json
```

The [workspace inventory](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/scan-audit-expanded/workspace-summary.json)
parses all 7,461 discovered files without errors. Keep module ownership and
execution conditions in the review: a compiler scan is not live engine work.

These are candidates, not diagnosed inefficiencies. Separate categories flag
copies (`clone`, `to_vec`, and related operations), collection construction,
sorting, bulk mutation (`retain`, `extend`, and others), membership checks, and
iterator consumers with unresolved inputs. Recognized repeated callbacks such
as `retain` predicates and sort keys contribute to the nesting depth. Qualified
calls such as `Arc::clone` and `Vec::from_iter` are included too.

The census does not resolve receiver types, expand macros, or follow a call
graph. An `Arc` clone can be constant-time, a membership check can be indexed,
and `collect` can belong to an already-recorded iterator. Count these as source
call sites, not unique traversals. Custom helpers and unrecognized library
operations still hide work. An `objects()` adapter may cover one game or the
whole match. Full reference scans and required validation remain in the output;
review their execution conditions before changing them. The
[expanded inventory summary](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/scan-audit-expanded/summary.json)
records coverage, source hashes, and validation.

The scan profiler combines existing rules-work counters with caller-attributed
shared-adapter traversal over the same complete Search game, grouped by command
kind and submission. It excludes a warmup game, setup, initial clones, output
aggregation and final assertions.

```sh
cargo run --release --locked --manifest-path tools/engine-comparison/Cargo.toml \
  --target-dir target/engine-comparison --features scan-profiling \
  --bin engine-scan-profile -- 60 3 > target/scan-audit/work-60.json
cargo run --release --locked --manifest-path tools/engine-comparison/Cargo.toml \
  --target-dir target/engine-comparison --features scan-profiling \
  --bin engine-scan-profile -- 240 3 > target/scan-audit/work-240.json
```

Instrumentation changes execution cost; use these counts to locate work, and
the uninstrumented paired benchmark to establish speed. Coverage includes
selected rule families and shared state adapters, not every census site.
Prioritize measured visits and cycle cost, then investigate scaling with unused library cards, unrelated
effects, or inactive games. Keep independent full-scan comparisons in Checked
mode when replacing a scan with an index or narrower candidate set.

The opt-in `vizier-magic/scan-profiling` feature counts object/effect/relation
payload rows, match-wide directory rows, explicit slot traversal, records and
game instances. Thin query wrappers preserve the caller's source location,
including through macro-generated adapters and deferred game selection. Each
site records its collection family, game or match scope, invocations, rows
visited and iterators that returned `None`. Early exits count only actual visits;
constructing an iterator or reading its length does not visit its rows.

Keep the row kind in comparisons. Directory rows exclude vacant arena slots;
explicit slot traversal includes them. Record and instance rows are counted
before live-record filtering, and all adapter rows precede caller predicates.
These are not predicate-match counts or cache-line touches. Direct collection
loops, bulk copies, library internals and other uninstrumented access remain
outside these counters. Sessions are thread-local; an iterator must be created
and consumed in the same active session to contribute. The counters and caller
attributes are excluded when the scan feature is disabled.

The rules-work counters separately count upkeep-history and next-turn phase-in
queries, designation candidates and reference-scan objects. These remain
visible when the optimized queries consume an indexed ID vector instead of a
shared state adapter. Zero shared-adapter visits alone do not mean zero work.

Characteristic memo counters cover all five object-keyed cache tables: direct
and inherited hits, object/board/other misses, epoch probes, explicit remembers,
layer insertion, inheritance and flattening. Probes include a missing epoch;
inherited hits are classified before copying into the requesting epoch. These
counts exclude the separate variable-range lookup table. Inheritance attempts
exclude complete invalidations, which never enter inheritance. They are enabled
by runtime profiling (and therefore scan profiling), not ordinary engine builds.

The output's `scan_sites` array assigns IDs to source/scope/row-kind combinations.
`command_groups_scan_total` and each command's `scans_total` refer to those IDs;
site totals must equal both aggregations. IDs are local to one report. Compare
source coordinates and scope across reports, not the numeric report ID.

The summarizer checks that site totals equal both command aggregations, then
compares average visits per game across deck sizes. Source names are resolved
against the current checkout unless `--source-root` supplies the matching tree.

```sh
python3 tools/engine-comparison/summarize-scans.py \
  target/scan-audit/work-60.json target/scan-audit/work-240.json \
  --output target/scan-audit/scaling.json
```

Keep a coverage row for each reviewed site: instrumented, exercised, measured,
and, if changed, protected by a complexity assertion. An unexecuted mechanic
remains unmeasured. A zero count in the shared game cannot establish that its
scan is cheap in another workload.

For each reviewed candidate, record the collection's scope, invocation count,
rows examined, rows selected, temporary allocation bytes, and the fact that
invalidates a cached answer. A small candidate set does not by itself prove a
scan is wasteful: the predicate or ordering may require examining every row.
Look especially for a known-ID search, a whole-game query for one object's
relations, full index reconstruction after one write, or repeated traversal
inside a caller's loop. Inspect bulk clones, `retain`, sorting and collection
construction too; they can traverse data without an explicit loop at the call
site. Sampling profiles help find indirect work the untyped census misses.

Change one workload dimension at a time while keeping the tested command's
meaning and expected outcome fixed:

| Dimension | What unexpected growth can reveal |
|---|---|
| Unused library cards | Whole-object scans in board-local work |
| Battlefield width | Repeated derivation or pairwise candidate checks |
| Unrelated effects and timed records | Broad predicate or expiration scans |
| Attachment chains and unrelated relations | Repeated relation scans during traversal |
| Inactive games and flows | Match-wide work for an active-game query |
| Trigger queues and scheduled turns | Unrelated collection copies in small mutations |

The shared Bolt/Bears game currently varies unused libraries. It does not cover
all the other dimensions or mechanics. Add targeted fixtures for uncovered
families, then use operation-count assertions to retain a measured complexity
improvement. Keep CPU and allocation comparisons separate from that assertion.
Before replacing any scan, test independent reference equality, canonical
order, stale identities, rollback, forks and the invalidation events relevant
to that query. No static inventory or finite workload set proves that every
inefficient scan has been found.

The payment allocation diagnostic compares the production matcher with the
frozen pre-optimization allocator, requiring identical paid/unpaid plans. Its
16 cases cover direct matches, exhausted pools, no eligible edges, partial and
covered costs, and residual reassignment chains. Resource counts reach 1,025;
the long residual chain has 65 units. Input creation and comparisons are outside
allocation counters. It reports calls, requested bytes and peak extra live
bytes, not CPU timing.

```sh
cargo run --release --locked --manifest-path tools/engine-comparison/Cargo.toml \
  --target-dir target/engine-comparison --bin engine-payment-allocations
```

The ability-allocation diagnostic varies intrinsic ability counts through
0, 1, 4, 8, 12 and 24. It checks every printed ordinal and state preservation,
then measures warmed single-ability lookups and Search projection. This catches
allocation regressions that the ordinary game can miss, including loss of
owned-vector reuse behind an iterator wrapper.

```sh
cargo run --release --locked --manifest-path tools/engine-comparison/Cargo.toml \
  --target-dir target/engine-comparison --bin engine-ability-allocations
```

Its output is allocation traffic, not CPU timing. Preserve before/after binaries
and use identical diagnostic source when comparing revisions.

The type-list diagnostic compares actual runtime `TypeLine` clones with the
former three-`Vec` storage. It varies each family through 0, 1, 2, 3, 4, 8, 12,
24, 128 and 1,025 IDs, plus mixed distributions. It checks contents and reports
native headers, allocation calls, requested bytes and peak extra live bytes.
These synthetic IDs exercise storage; they do not claim catalog admission or
CPU performance.

```sh
cargo run --release --locked --manifest-path tools/engine-comparison/Cargo.toml \
  --target-dir target/engine-comparison --bin engine-type-list-allocations
```

The event-layout diagnostic reports native type sizes and committed variant
counts for both execution modes and deck sizes:

```sh
cargo run --release --locked --manifest-path tools/engine-comparison/Cargo.toml \
  --target-dir target/engine-comparison --bin engine-event-layout
```

It excludes setup events, checks contiguous event sequences and exact final
states, and distinguishes record width from occurrence frequency. Temporary
clones and uncommitted proposals are not counted. This is neither an allocation
measurement nor a timing benchmark.

Defaults: 30 games per sample, 30 repetitions of each branch set, nine measured
rounds plus one discarded warmup. Outputs go under
`target/engine-comparison/results/`: raw timing samples, separate allocation
samples, summary statistics, and repository/toolchain/binary fingerprints.
Do not run competing builds or benchmarks during measurement.
Use `--deck-size 240` for the same plays with larger unused libraries.

To compare object layouts, retained position memory and the additional memory
of a search fork, run the separate allocation-instrumented diagnostic:

```sh
cargo run --release --locked --manifest-path tools/engine-comparison/Cargo.toml \
  --target-dir target/engine-comparison --bin engine-state-memory
```

It measures the opening and terminal positions with 60- and 240-card decks.
`position_snapshot` excludes undo storage and Cantrip's layer cache; Cantrip's
vectors are copied at their occupied length while Vizier keeps shared backing
capacities. `position_plus_rules_log_bytes` includes Cantrip's external history
used by rules, matching Vizier's in-state rules history. Original-state rows
also show retained journal capacity. Neither measure includes the catalog,
allocator overhead or thread-local caches. Additional-fork bytes are measured
with the parent alive and must not be interpreted as the whole state size.
Candidate layouts are diagnostic types only, not changes to either engine.

To measure heap retained across games, including thread-local caches, use:

```sh
cargo run --release --locked --manifest-path tools/engine-comparison/Cargo.toml \
  --target-dir target/engine-comparison --bin engine-retained-memory -- search 60 1024
```

The arguments select `search` or `production`, deck size and game count. Every
game checks its final state and drops game-owned values before sampling. Live
requested bytes are sampled at powers of two, then after dropping the prepared
transcript and scenario. Reporting storage is allocated before the baseline.
Compare preserved builds in fresh processes with equal-length executable paths
and identical arguments: argument storage also contributes to live bytes. This
diagnostic includes caches excluded from the state-memory report and retained
capacity excluded from warmed batch peaks. It does not measure RSS, allocator
overhead or CPU performance.

For compatibility checks across representation changes, `--bin engine-fingerprint`
prints canonical state and event-chain hashes at every command boundary, including
the opening position. It covers both execution modes and deck sizes. Compare its
output from preserved before/after builds; it is a correctness diagnostic rather
than a throughput benchmark.

For a correctness smoke run after building:

```sh
cargo run --release --locked --manifest-path tools/engine-comparison/Cargo.toml \
  --target-dir target/engine-comparison -- --games 1 --rounds 1 --branches 1
```

## Shared game

`scenario.json` defines ordered 60-card decks with seven-card opening hands,
starting at 20 life. Player 1 plays Mountains and Lightning Bolts. Player 2
plays Forests and two Grizzly Bears. One Bear dies to a Bolt; the other attacks
for two damage. Player 1 wins on turn 9, with life totals 18 and -1.
Intermediate checks on turns 5, 7, and 9 verify life and battlefield counts.
Deck construction bypasses format legality (eight Lightning Bolts), in both
engines. The game itself uses ordinary engine rules.

Each driver prepares a typed command transcript. Setup, content compilation,
script parsing, action selection, projection, cloning initial games, and
assertions are outside the raw-game timer. The timer includes engine submission
and the work it triggers. Search mode drops event batches and completed-command
deduplication history as Vizier's hypothesis runner does. Production mode keeps
its normal checks, hashes, and history. Neither timing includes networking,
rendering, recipient-root construction, bot evaluation, or move enumeration.

Compare **time per completed game**, not time per API call: the engines expose
different decision granularity, including mana payment. Their APIs also do
different amounts of work to expose the next decision; this is deliberately
part of each raw engine's cost.

The October 29 [call-stack investigation](RESULTS.md#call-stack-comparison)
found a rules-trace mismatch that terminal-state checks missed. The repaired
engine skips blockers and damage when no creature was declared or entered
attacking, retaining that history even when the last attacker leaves. Both
timed transcripts now start at first main; Cantrip's four opening passes run
during preparation. Before timing, `trace.rs` compares all 152 scripted
priority-pass boundaries by turn, step and player. The fixture now uses 208
Vizier submissions and 182 Cantrip answers. Earlier results retain their
original transcript and must not be treated as this corrected comparison.

## Branch experiments

Every command boundary in the game supplies a parent and one selected edge.
These are component benchmarks, not an end-to-end bot search benchmark.

| Measurement | Timed work |
| --- | --- |
| Vizier `clone_make_drop_*` | Clone a search engine, submit, trim history, drop child |
| Vizier `make_unmake_*` | Capture current rollback records, submit, trim, undo |
| Vizier `cached_clone_drop_all` | Clone and drop an already computed child |
| Vizier `cached_redo_undo_all` | Reapply committed events through the reducer, then undo |
| Cantrip `clone_make_drop_all` | `fork_for_search`, answer, drop child |
| Cantrip `fresh_make_unmake_drop_all` | Answer, `goto(parent)`, discard the explored tree edge |
| Cantrip `cached_clone_drop_all` | `fork_for_search` from an already computed child, drop |
| Cantrip `cached_redo_undo_all` | `goto(child)`, `goto(parent)` on an explored edge |

Cantrip fresh trials discard the explored tree after restoring the parent,
using its public `Tree::rooted` constructor and a fresh node ID. Tree disposal
and replacement are timed, as is child disposal in the cloning arm. The working
state stays in place. This prevents `answer` from silently using a cached child,
without preparing a huge array of cold parent copies for only one arm.
Cached navigation excludes the first exploration cost for both engines.

Vizier's opt-in `search-journal-experiment` feature retains the existing reducer
inverses and restores mutable engine metadata. It does not change the search
algorithm or its default path. Redo reuses the event reducer, not a second rules
implementation; it still constructs undo records. Cantrip's redo restores
lower-level writes. These implementations should not be equated.
All Vizier measurements use this feature-enabled binary, with capture inactive
for the cloning and raw-game baselines. The feature-off binary is not separately
timed, so the small cost of inactive capture checks is not isolated.

Before any measurements, the harness checks Vizier outcome and complete engine
serialization equality against ordinary execution, exact parent restoration,
canonical hashes, redo equivalence, full-game nested undo twice, and restoration
after a rejected submission. Cantrip checks fork/forward/undo/redo state equality.
Every timed full game must match its prepared final state.

The feature API is experimental and valid only on the corresponding owned
engine lineage. Passing these cases is not admission evidence for other cards,
work-yield paths, randomness, subgames, or concurrent searches.

## Allocation measurements

The runner builds a second executable with an instrumented allocator; those
elapsed times are not used. It reports allocation/reallocation calls and total
requested heap bytes per unit. They measure allocation traffic, not RSS.
Peak extra live requested bytes are recorded per whole batch, relative to the
start; frees of prebuilt inputs can reduce that delta. Shared catalog memory and
prepared parents are outside the measurement. No claim about total search-tree
memory follows from this figure.

Use a quiet machine and inspect the per-round range. One small board does not
establish performance for layer-heavy, trigger-heavy, token-heavy, or long games.

## Native profiling

On macOS, with `sample` and `rustfilt` installed:

```sh
python3 tools/engine-comparison/profile.py
```

This builds a separate `engine-profile` executable and samples each engine's
raw-game loop for ten seconds. It writes compressed demangled stack reports,
source/binary fingerprints, and inclusive category counts. Categories overlap;
their percentages must not be added. Unlike the primary timing benchmark, this
diagnostic loop includes initial clones and final disposal. It changes no
engine behavior and does not disable hashing.


## Comparing revisions in one session

`compare-revisions.py` alternates preserved binaries to reduce drift between
separate benchmark sessions. Build each revision with the same release settings
and save its `engine-comparison` binary twice: once with default features for
timing, once with `--features allocations` for allocation counts. Do not rebuild
or run tests during measurement. The runner checks each binary's instrumentation
flag, records fingerprints and revisions, and retains every pair and its logs.

```sh
python3 tools/engine-comparison/compare-revisions.py \
  --before-revision 3d92c279ee \
  --before-timing target/engine-comparison/round-two-before-timing \
  --before-allocations target/engine-comparison/round-two-before-allocations \
  --after-revision d1099c7622 \
  --after-timing target/engine-comparison/round-two-after-timing \
  --after-allocations target/engine-comparison/round-two-after-allocations \
  --deck-size 60 --games 30 --pairs 9 --branches 10 \
  --output target/engine-comparison/search-paired-rerun
```

These paths are local preserved binaries, not checked-in artifacts. Rebuilding
another revision requires its matching source tree and the same sibling Cantrip
revision. The resulting measurements cover raw execution and the existing
traversal scenarios; they do not time a complete bot's policy and tree search.

## Large allocation call sites

The diagnostic binary prints a backtrace for each allocation/reallocation at or
above a byte threshold during one raw game. Preparation, initial cloning and
final state validation stay outside the trace. Backtrace/report allocations are
excluded by a recursion guard. It verifies the final state but measures no time.

```sh
cargo run --release --locked --manifest-path tools/engine-comparison/Cargo.toml \
  --target-dir target/engine-comparison --bin engine-allocation-profile -- \
  search 240 4096 2> target/engine-comparison/large-allocations.log
```

Arguments are engine (`search`, `production`, `cantrip`), deck size and minimum
request bytes. Use the ordinary uninstrumented binary for runtime measurements.
Set the threshold to `0` to capture every request. Summarize a plain or gzip
trace with its matching binary and revision:

```sh
python3 tools/engine-comparison/summarize-allocations.py \
  --input target/engine-comparison/large-allocations.log \
  --output target/engine-comparison/allocation-summary.json \
  --binary target/engine-comparison/release/engine-allocation-profile \
  --revision REVISION
```

The summary reports the first symbolized Vizier caller and inclusive cache,
derivation and event-staging counts. Inclusive groups overlap; LLVM may merge
generic symbols, so inspect full callers before attributing a concrete type.

To attribute Search time to command kinds and script positions, run:

```sh
cargo run --release --locked --manifest-path tools/engine-comparison/Cargo.toml \
  --target-dir target/engine-comparison --bin engine-command-profile -- 100 60
```

This diagnostic includes a warmup and verifies each complete game. It times
individual submissions and history trimming; per-command clock reads add
overhead, so use the regular benchmark for reported speed comparisons.

The two-engine diagnostic additionally records each command's turn/step and
event cursor or log length. Commands and initial states are cloned before
measurement, one warmup game is discarded, and every game verifies its final
state. The third argument is deck size:

```sh
cargo run --release --locked --manifest-path tools/engine-comparison/Cargo.toml \
  --target-dir target/engine-comparison --bin engine-command-comparison -- search 100 60
cargo run --release --locked --manifest-path tools/engine-comparison/Cargo.toml \
  --target-dir target/engine-comparison --bin engine-command-comparison -- cantrip 100 60
```

Build separately with `--features allocations` for command-level allocation
traffic. Its clocks are not throughput evidence. Per-game initialization and
cache history differ from the primary prebuilt-batch harness, so keep these
counts distinct from the primary allocation comparison. Native command kinds
and event records also differ across engines. Removing a command's recorded
time is not a measured optimization: a corrected boundary may do its remaining
work in a different command.

The scan diagnostic's `span_counts_total` reports `[entries, inclusive memo
lookups]` for existing runtime spans. Values cover all measured games; nested
spans overlap. These supply invocation counts alongside the separately
collected cycle profiles, without treating instrumented wall times as speed.

Both timers also report thread CPU nanoseconds on Unix. This excludes time
descheduled by other jobs, making it useful under load. It does not remove
shared-cache contention or changes in CPU frequency. Unsupported or failed
clock reads produce `null`, and old result files remain readable. Allocation
instrumentation stays separate from timing evidence.

The Python runners also save load averages and, on macOS, `pmset -g therm`
output before and after each timing process. These observations run outside
the engine timer and help identify CPU speed limits and changing load. They
are coarse process-level observations, not frequency measurements for each
individual sample, and are never used to rescale the reported times.

On macOS, capture hardware cycle-weighted stacks from a preserved profiler
binary, including while other work is running:

```sh
python3 tools/engine-comparison/capture-cycles.py \
  --binary target/engine-comparison/parity-four-profile \
  --revision 2185308514 --mode search --deck-size 60 --seconds 10 \
  --output target/engine-comparison/cycle-profile
```

This uses Instruments' CPU Profiler with cycle-triggered samples, verifies the
export has a CPU profile, demangles frames and reports cycle-weighted call
stacks. Inclusive percentages overlap. It is attribution evidence, not an
exact instruction count or isolated throughput comparison. Keep the raw
`.trace` under `target`; it contains process environment metadata. The script
also writes a sanitized table of contents and compressed stack export.
If Instruments starts slowly under load, pass `--startup-grace 180` to keep
the target alive while it attaches. Empty exports fail instead of becoming
performance evidence.

To separate work beneath a broad wrapper without collecting another profile,
break down the existing export by caller. Repeat `--under` for each substring
of a demangled frame name:

```sh
python3 tools/engine-comparison/summarize-cycles.py \
  target/engine-comparison/cycle-profile/cpu-profile.xml.gz \
  --output target/engine-comparison/cycle-profile/branches.json \
  --under '::stage_initial_mutations' \
  --under '::stage_with_controller_change_watch'
```

For each caller, samples are assigned to the immediate child beneath its
outermost matching frame, or to caller self. The child weights partition that
caller's sampled cycles; different caller groups can overlap. Inlining and
deduplicated generic symbols affect the labels, and an unobserved frame does
not prove zero cost. These are cycle weights, not invocation counts. Inspect
the code and add work counters before treating a wrapper's cost as scan cost.

Use repeated `--root` arguments to restrict attribution to command execution,
excluding the profiler loop's setup and cleanup. Both `--root` and `--under`
accept a leading `=` for an exact demangled symbol; this avoids matching
`castable_ways` when selecting `cast`. For example:

```sh
python3 tools/engine-comparison/summarize-cycles.py \
  target/engine-comparison/cycle-profile/cpu-profile.xml.gz \
  --output target/engine-comparison/cycle-profile/execution.json \
  --root '=<cantrip_rules::Game>::answer' \
  --under '=cantrip_rules::actions::cast'
```

Use the actual symbol spelling in the export; an inherent method may appear
as `<cantrip_rules::Game>::answer`. An unmatched root fails instead of reporting
zero cost. The output records excluded samples/cycles, nearest Vizier or Cantrip
callers, and a disjoint mechanism partition with its precedence stated.
Inclusive categories still overlap. The allocation summarizer also recognizes
both engines' callers.
