# Compliance throughput

Status: implemented

The complete native and PlayerView compliance run now passes in **117.92 seconds**
on a fixed eight-worker budget: 11,738 cases per boundary, 23,476 executions.
The current-corpus two-minute target is achieved. The additional goal of room
for 30,000 more cases remains unmeasured; this result does not establish it. Rust
compilation is a separate cost; corpus preparation and admission are included.
Preserve the full catalog, definition identities, expected outputs, recipient
checks, checkpoint/replay policy and per-case CPU limits.

The final cache-off acceptance and its scope are recorded below. Earlier timing
sections describe intermediate measurements, when the target was still open.

## Baseline and iteration

Main `adab85f60a` contains 11,738 cases. The previous complete 11,715-case run
took 729.93 seconds for both boundaries on eight workers. A deterministic
200-case sample on current main spends about 156/166 ms per case preparing
content and 16/58 ms on native/PlayerView execution and remaining work.
Input compilation accounts for only about 0.2 ms; repeated whole-catalog
assembly, hashing and admission dominate. Corpus loading and validation alone
take 28.37 seconds per invocation.

Use a fixed small subset during implementation, with both boundaries and the
normal final checkpoint/replay directives. Compare exact raw outputs against
the baseline and retain cold preparation separately from per-case costs.
Only run the complete corpus after the subset and focused regressions pass.

## Work order

1. Share immutable registry storage and its derived name lookup; remove
   redundant temporary catalog construction. Test copy-on-write invalidation
   and equivalence with complete index reconstruction.
2. Reduce repeated catalog admission and hashing through validated immutable
   content reuse. Preserve full-reference verification for changed content;
   never use a caller-supplied hash as proof of admission.
3. Reuse prepared content between independent native and PlayerView executions,
   and load/validate the corpus once for both passes.
4. Profile remaining PlayerView and checkpoint/replay costs on the subset;
   retain all visibility, action-binding and replay checks.
5. Run the full corpus and required integration checks, record total time and
   remaining bottlenecks. Do not report the two-minute target achieved from a
   warm-cache subset or a reduced execution policy.

## Paired execution contract

`mtg-compliance test ... --also-player-view-report PATH` checks and loads the
corpus once and writes separate native and recipient reports. Each selected
case, including negative cases, runs through both boundaries with the same
suite execution policy. Fail-fast retains the original sequential behavior.

An adapter advertising `paired_boundaries_v1` can accept
`batch --paired-boundaries`. MTCB 2 framing is unchanged; each CASE payload in
this explicitly selected mode starts with `native\n` or `player-view\n`, then
the unchanged case source. Unknown/missing selectors are invalid inputs. The
runner checks the advertised handshake capability and sends two distinct
requests per case, each with its own process-CPU interval, timeout, expectation
comparison and report entry. Workers recycle between pairs. A failed worker
is replaced before the other boundary; failures remain in their own report.
Adapters without this capability keep the two original execution commands.

The adapter shares only immutable compiled content. Parsing, elaboration,
fixture construction, execution, checkpoints, replay, observations and recipient
proofs still run separately. Neither game state nor execution results cross
between requests.

## Prepared execution plans

Static characteristic queries previously decoded the same immutable program
on each visit. A prototype `Mutex`/map cache removed decoding but retained a
lock, program lookup and vector clone per query. Its 24-case total was 19.65
CPU-seconds versus 20.09 before it, too small a difference to claim a reliable
throughput improvement.

The implementation instead keeps typed static plans with the program table.
Catalog finalization prepares referenced static contributions. Gameplay borrows
those plans by dense program ID, without a map or plan-vector clone. Unchanged
catalogs share the program table and plans; append-only compilation preserves
prepared prefix rows. Arbitrary mutable access discards the derived plans.
Unfinished authoring tables prepare a requested row on first use. Failed decodes
remain failed, and ordinary admission still runs. Plans are excluded from
canonical bytes and equality.

The same 24-case sample took 19.89 CPU-seconds with prepared plans and preserved
every baseline output. These small differences are within the range where host
variation matters. This change fixes preparation ownership; it does not explain
the larger end-to-end improvement. Whole-catalog preparation and repeated
state-dependent queries remain the main areas to investigate.

## Validation evidence

The first complete paired run, before the prepared-plan change, ran all 11,738
cases through each boundary in 385.52 seconds (eight workers), compared with the
previous 729.93-second, 11,715-case baseline. Every behavior comparison passed.
One PlayerView case, Transcendent Master, exceeded the six-second process-CPU
budget at 6.377 seconds. This is not a fully passing timing gate and is not the
two-minute target. The final source ran the same 11,738 cases through each boundary in 357.41
seconds (5m57s), with all behavior checks passing and no case exceeding six
process-CPU seconds. Native case CPU totaled 1,684.90 seconds (143.54 ms mean),
and PlayerView totaled 713.60 seconds (60.79 ms mean). The slowest cases were
Transcendent Master: 2.073 seconds native and 5.699 seconds PlayerView.

This is about 51% less wall time than the earlier baseline, still far above two
minutes. It does not isolate a decoder speedup: final case CPU is slightly
higher than the earlier paired run, and corpus preparation/cache warmth and
host variation affect wall time. Keep the prepared representation for its
ownership and borrowed access; further throughput work should target the
whole-catalog costs. Evidence: `full-iteration7*` and `final-summary.json` in the
alpha evidence directory above.

The paired transport reserves its selector bytes separately from the existing
source limit. Tests cover boundary negotiation, independent fixture executions,
unknown-selector refusal, and exactly-at-limit versus oversized case sources.

## Next structural work

The current runner reuses one prepared overlay across its two independent
executions. Each new overlay still pays for whole-catalog construction and
runtime admission. Before adding more memoization, separate immutable admitted
base data from append-only overlay data, and incrementally build only the new
indexes and execution plans. Preserve full catalog visibility and dense IDs.
The incremental path needs a typed admitted-parent boundary, explicit checks for
cross-row dependencies, and equality/refusal tests against full reconstruction;
a supplied catalog hash is not admission evidence.

After that, measure repeated characteristic/source queries within one immutable
state evaluation and reuse already computed typed inputs at their callers.
Keep dependency and layer semantics intact, including reference-derivation
checks. The two-minute target with 30,000 additional cases requires a much larger
reduction than the static decoder work alone can provide.

Final-source validation includes 113 content tests, 13 characteristic/layer and
invalidation tests, 106 runner self-tests, seven focused paired-runner tests,
four shell-wrapper tests, workspace Clippy with warnings denied, touched-source
formatting, dependency policy and card-scale architecture checks. The rules
suite (97 tests), focused compiler tests (20), compliance-core tests (seven),
and paired adapter tests cover the other changes. All six new Rust test names
are registered without removing existing required tests. The full 35-stage
release gate and all workspace tests were not rerun.

The additional runtime catalog-scan audit reports 16 existing scan sites. A
fresh extraction of the base commit produces the identical findings; none was
introduced here. These sites are useful leads for the next preparation pass.

## Board-size work

Static contribution selection used to derive every source before rejecting
self-only selectors. Partition candidates by whether their effects can reach
another object: a target visits its own self-only source and the external
sources. Preserve canonical source order, level-independent membership, and
board-read dependencies. Temporary ability grants retain a broad fallback,
using the existing effect index's distinct operation kinds rather than scanning
all effects for every characteristic query.

The timestamp-ordered keyword-removal pass also used to scan every permanent
for every creature with keywords, including boards with no remover. Its source
index now records printed removers and relevant keyword grants. No remover
means no pass; with a remover, self-only grants are restricted to their target.
The evaluator still checks current phasing, zone, selector and timestamps.

Large-board regressions compare all characteristics against forced full scans
at 8, 32 and 128 permanents and count visited candidates. Committed-event tests
cover temporary grants and their removal. Existing index tests cover face,
copy, level, zone and rollback invalidation.

Evidence-payment validation now tracks unique selected objects once, and its
reflexive ability lookup uses the existing owner/ordinal index.

## Incremental runtime admission

A compiler overlay can reuse an admitted `CardPack` parent's program reports
and static program classifications. This path checks the exact definition and
registry prefix, equal native verifier registry and version, and a capability
superset. It verifies only appended programs. A changed prefix or verifier
input uses ordinary full runtime admission. The identity hash is never proof.

The compiler still performs full structural/catalog admission and runtime
admission still checks permanent types and resolution invocations across the
complete catalog. This is a limited first step: it does not yet remove prefix
comparisons, table cloning, full catalog validation or index reconstruction.
Tests compare the entire result with full runtime admission, count verified
programs, and check refusal parity for changed programs and verifier inputs.

The forced-scan scaling fixture measured 576 → 72, 9,216 → 288, and
147,456 → 1,152 static source visits at 8, 32 and 128 permanents respectively.
Keyword visits fell from 64, 1,024 and 16,384 to zero. These are candidate-work
counts with exact characteristic equality, not wall-clock speedup claims.

Remaining rules-query leads include sharing typed characteristic inputs across
combat restriction helpers and narrowing the temporary-ability-grant fallback
to its recipients. Genuine external static sources still cost one visit per
possible target. The standalone corpus-loader profile also identifies lexing
and TOML coverage parsing as its largest cold costs; no parsing or validation
is skipped by this change.

Three interleaved before/after runs of the fixed 24-case paired subset preserve
every expected result and exact raw baseline output. Median combined process
CPU fell from 20.546 to 13.171 seconds (35.9%); native from 7.336 to 5.402, and
PlayerView from 13.210 to 7.768. Cold preparation is retained separately in the
subset reports. These medians combine source selection and runtime admission;
they do not isolate the contribution of either change.

The five new Rust tests, 37 existing characteristic/memo/payment regressions,
and 12 effect-index/isolation/rollback tests pass. Strict Clippy for both
changed crates and all targets, with the performance harness enabled, passes,
as do touched-source formatting, dependency policy and card-scale architecture.

The complete final-source run passes all 11,738 cases through each boundary
with zero CPU-budget failures. End-to-end time is 347.00 seconds (5m47s),
including preparation on the same eight-worker budget, versus 357.41 seconds
previously. Native case CPU totals 1,640.94 seconds (139.80 ms mean), and
PlayerView totals 665.13 seconds (56.66 ms mean): 3.85% less combined case CPU.
The slowest PlayerView case is Herald of Torment at 5.241 CPU seconds.

The full-suite improvement is much smaller than the deliberately slow-case
subset's. Most cases do not exercise large self-only boards, and their
whole-catalog preparation remains. The two-minute target is not achieved.
Next prioritize append-only compiler assembly/admission with a typed admitted
parent, retaining exact prefix and cross-row proofs, rather than adding a
larger result cache. Full reports, timings and subset medians are in
`rules-work-20261014/summary.json` and `full-*` in the alpha evidence directory.
No source, expected output, replay, checkpoint or recipient check was removed.


## Compiler admission and canonical streaming

`AdmittedCatalog` owns a private immutable snapshot after ordinary catalog and
program validation. Compliance validates its prepared base once and passes that
proof to the overlay compiler. A child can reuse prefix ability-shape and program
checks only after an exact definition/registry-prefix comparison, equal native
verifier inputs and a capability-superset check. New abilities must belong to
new owners: adding a sibling to an old linked group forces full validation.
Full graph references, indexes, owner lists, dungeon constraints, global face
and token constraints and requested text coverage remain checked. Arbitrary
edits and relinks retain the original path and first-error ordering.

The compiler's typed admission path is attempted even after a previous case
initialized the source compiler for relink fallback. Such initialization does
not invalidate the admitted base. This still leaves whole-table cloning, index
reconstruction, exact-prefix comparison and canonical traversal to optimize.

Canonical hashing now stages small fields in a bounded 256-byte streaming
buffer before SHA updates. Large strings bypass it. This changes the work per
scalar, not the canonical byte stream, hash algorithm, identity or replay
contract. Known-answer and direct unbuffered-SHA comparisons cover block
boundaries, empty and large strings, scalar types and extension tags.

The development sample now also includes 60 deterministically selected ordinary
cases plus the life-change warm-up case, alongside the existing 24-case slow
sample. Expected checks and exact raw outputs are compared against the previous
binary. Build-profile comparisons must be reported separately: `fast` uses
optimization level 1; the existing release lane uses level 3. Compilation is
excluded from both runtime measurements.


On the unchanged fast profile and eight-worker budget, the complete paired run
passes all 11,738 cases per boundary in 322.14 seconds, down from 347.00 seconds.
Native CPU totals 1,443.41 seconds (122.97 ms mean); PlayerView totals 658.17
seconds (56.07 ms mean). Combined case CPU is 8.9% lower. No case exceeds six
CPU-seconds; the slowest PlayerView case takes 5.199 seconds. Preparation remains
included. The two-minute target is not met.

Validation: 113 content tests, 28 core tests and 14 focused compiler tests pass,
including prefix/suffix corruption, immutable proof ownership, changed verifier
inputs and old linked-owner refusal ordering. Strict Clippy for all changed
crates and targets, touched-source formatting, dependency policy and card-scale
architecture pass. Four new Rust test names are registered. Evidence is in
`admitted-full-fast-*`, `ordinary-*`, `buffer-slow.log` and the preserved adapter
binaries under the existing `rules-work-20261014` directory on alpha.


The same final runtime source also passes all 11,738 cases per boundary in the
existing release-profile lane in 252.14 seconds (4m12s), still on eight workers
with preparation included. Native CPU totals 1,164.87 seconds (99.24 ms mean);
PlayerView totals 429.58 seconds (36.60 ms mean), with no six-second overruns.
This is a build-profile comparison, not an additional algorithmic speedup. The
slowest PlayerView case takes 3.483 CPU-seconds. Full reports and binary digests
are summarized in `admitted-summary.json` beside the evidence above.

An off-tree eight-process corpus parsing prototype preserved the exact parsed
case values but took 18.80 seconds versus 19.02 seconds serially. Transferring
the parsed documents offsets the parallel parsing benefit. No parallel-loader
change was retained; this single comparison does not justify its complexity.

Next remove whole-prefix cloning and index reconstruction through append-only
catalog storage backed by the admitted immutable parent. Keep dense definition
IDs and canonical bytes unchanged, and keep arbitrary authoring edits on the
full reconstruction path. Then profile remaining recipient execution with the
catalog-preparation cost separated. Neither the two-minute target nor capacity
for 30,000 additional cases has been demonstrated. The full 35-stage release
gate and all workspace tests were not rerun.

## Finalized indexes and append provenance

Catalog indexes now have one immutable owner shared by catalog clones. They
retain weak identities of exact card/ability table storage as construction
evidence. This keeps allocation identities distinct without retaining row
payloads or forcing copies when a uniquely owned catalog is edited. Reopening a
catalog whose rows still match that evidence gives the append-only assembler
its indexed prefix; finalization adds only the new identities, names, owner
ordinals and linked pairs. The shared identity-index builder retains its
checked entries, including local identities, instead of discarding them and
reconstructing them for each append. First-definition lookup precedence and
first-error order remain unchanged.

Admission checks the exact storage binding before accepting those indexes.
Arbitrary public row mutation detaches the table, so stale indexes use full
reconstruction and equality checks. This certifies only index construction;
structural references, ability owners, global face/token constraints, dungeons,
programs, capabilities and source receipts retain their existing checks.

Append-only table operations also retain a weak identity of the exact immutable
parent storage, without keeping its rows alive after the parent is dropped.
Compiler and runtime extension checks can use that provenance instead of
comparing every old definition/program. Mutable slices, reordering and other
arbitrary writes discard it. Independently reconstructed rows and more distant
ancestors retain exact value-comparison fallback. An empty program append now
keeps the original shared table instead of copying its entire prefix.

This removes repeated index construction and prefix comparison; it does not
remove the definition-row copy on the first nonempty append, nor all index-map
copying. The remaining storage work needs a representation that shares the
immutable prefix while providing dense lookup, iteration and the existing
canonical byte stream. A lazily flattened overlay alone would merely move the
copy into current slice-based hashing/validation callers.

The complete fast-profile run passes all 11,738 native and 11,738 PlayerView
cases in 278.05 seconds (4m38s), versus 322.14 seconds previously, with the same
eight workers and cold preparation included. Native case CPU falls from
1,443.41 to 1,125.44 seconds (95.88 ms mean); PlayerView totals 646.52 seconds
(55.08 ms mean). Combined case CPU is 15.7% lower. No case exceeds six CPU
seconds; the slowest PlayerView case takes 5.657 seconds. Most of the gain is
in the first request's overlay preparation; the second request already reused
that compiled overlay. The two-minute target remains unmet.

The final 61-case ordinary paired sample uses 10.068 CPU seconds versus 11.579
for the preserved baseline rerun. The 24-case slow sample uses 11.433 seconds.
Both samples retain all expected checks and exact raw baseline outputs. These
are individual samples, not repeated medians; the complete run supplies the
acceptance evidence. Reports, binary digests and timings are retained in
`index-summary.json`, `index-full-fast-*` and `index-final-*` under the existing
alpha `rules-work-20261014` evidence directory.

The fast measurement above preceded the final memory refinement: index bindings
now use weak storage identities too. A strong binding would force a full row
copy even when an authoring catalog otherwise had a single owner. Weak bindings
still invalidate on `Arc::make_mut`, while preserving the backing row buffer on
a unique-owner edit. Tests cover that path as well as expired-parent storage,
shared edits and reconstruction fallback.

The initial release-profile measurement, before that refinement, passed both
complete suites in 284.08 seconds, slower than the previous 252.14-second run.
Native CPU totaled 1,135.97 seconds and PlayerView 520.54 seconds, with no timing
failures. This does not establish a release-profile improvement. Compare the
preserved release binary and final candidate in interleaved small subsets on
the same host before interpreting the difference; retain the measured full
wall time regardless of the subset result.

Three interleaved ordinary-subset runs of the preserved release binary and the
final weak-binding binary all preserve expected checks and exact raw outputs.
Median combined CPU falls from 8.461 to 7.519 seconds (11.1%). Each of the three
paired comparisons improves, while PlayerView-only times remain close. This
supports a preparation-work improvement, but does not by itself explain the
slower earlier full release measurement or establish an end-to-end target.
The complete comparison is retained in `weak-subsets.json` beside the evidence.

Final-source validation passes 117 content tests, ten compiler admission tests,
two shared identity-index tests, workspace all-target Clippy with warnings
denied, touched-source formatting, dependency policy and card-scale
architecture. The generated compiler census changes only its source fingerprint;
card/mechanic membership remains identical. Four new Rust test names are
registered. The full 35-stage release gate and all workspace tests were not
rerun.

The final weak-binding source passes all 11,738 cases through each boundary in
223.86 seconds (3m44s) in the existing release lane, using eight workers and
including cold preparation. This compares with 252.14 seconds (4m12s) for the
previous committed source. Native CPU totals 907.29 seconds (77.29 ms mean) and
PlayerView 425.32 seconds (36.23 ms mean), a 16.4% combined CPU reduction. There
are no six-second overruns; the slowest PlayerView case takes 3.375 CPU seconds.
The intervening slower run remains in the evidence: these measurements do not
isolate the weak-binding refinement from host/run variation.

Final reports and timings are `index-weak-full-release-*`; the preserved binary
is `index-weak-release-adapter`, SHA-256
`b93db8154217c9698a964935b9c75be16cdb163e63bac95f44b76e039483c6db`.
The two-minute target and capacity for 30,000 additional cases remain open.
Next remove the nonempty append's whole-definition-row copy and remaining
whole-catalog preparation work, without forcing that copy back through slice
consumers or dropping source, admission, replay or recipient checks.

## Shared definition segments

Catalog tables now retain immutable row segments across appends, including
programs and their prepared static-plan cells. Dense IDs keep their meaning:
lookup checks the first segment directly, then binary-searches the segment
boundaries. Iteration traverses the segments in definition order. A fork copies
only its segment directory and, when necessary, a shared tail of fewer than
1,024 rows. Larger shared tails become immutable prefixes. This bounds tail
copying and prevents repeated single-row forks from building a segment per row.
A table assembled without forks remains contiguous.

Read-only tables no longer implicitly dereference to `Vec`. Hashing, artifact
encoding, index construction and admission consume exact-length iterators or
dense lookups. There is no read-side flattening cache. Explicit arbitrary
mutation materializes contiguous rows and discards prefix/index provenance;
program mutation also discards derived plans. Full-row export remains explicit
through `to_vec`. This changes the internal Rust collection API, not definition
IDs, canonical bytes, hashes, artifact formats or execution policy.

Regressions count row clones across large-prefix and repeated-fork appends,
check double-ended iteration and dense lookup, and verify that original rows
and prepared prefix-plan cells stay shared. A segmented copy of the complete
fixture catalog passes ordinary admission and produces identical hashes and
artifact bytes without flattening its tables. Existing mutation, reconstruction
and refusal-order checks still apply.

Three interleaved ordinary-subset comparisons against the previous committed
release binary preserve every expected check and exact raw output. Median
combined process CPU falls from 7.592 to 6.956 seconds (8.4%); native falls from
4.676 to 3.961 seconds, while PlayerView rises slightly from 2.885 to 2.995.
The 24-case slow subset also preserves every check and exact output.

The complete paired release run passes all 11,738 cases through each boundary
in 212.83 seconds (3m33s), compared with 223.86 seconds previously. Eight workers
and cold preparation are retained; builds are excluded. Native case CPU totals
800.94 seconds and PlayerView 442.24 seconds: 6.7% less combined CPU, with a
small PlayerView increase. No case exceeds six CPU seconds. This is a modest
end-to-end improvement, not the two-minute target or evidence of capacity for
30,000 additional cases.

Evidence is `rows-summary.json`, `rows-full-release-*` and `subset-rows-*` under
the existing alpha evidence directories. The preserved release binary is
`rows-release-adapter`, SHA-256
`4947e0768f8d50643e4d1edb03cda05d54da179e9f2724a61b9c9db27c6bff8f`.
The final fixture regression additionally splits the program table before
checking identical hashes and artifact bytes; that test-only refinement does
not change the measured runtime implementation.

Final validation passes 121 content tests, ten compiler admission tests and
17 compiler/hash compatibility tests. The expanded program-table artifact
regression also passes. Workspace all-target Clippy with warnings denied,
touched-source formatting, dependency policy and card-scale architecture pass;
the final test-only refinement receives an additional content all-target lint
check. Four new test names are registered. The regenerated census differs only
in its source fingerprint. The full 35-stage release gate and all workspace
tests were not rerun.

The post-change profile repeats the fixed ordinary sample ten times (610 cases
per boundary) to reduce startup's share. Every expected check and raw output
still matches. Software SHA-256 compression accounts for about 29% of sampled
CPU cycles; allocation, freeing and memory movement remain prominent. This is
an instrumented diagnostic run, not another acceptance timing. The profile
lacks reliable optimized caller attribution, so it does not establish how much
hashing belongs to catalog receipts versus state, checkpoints or replay.
`rows-after.perf` and `rows-profile-symbols.txt` retain the evidence.

Next attribute those hash calls before choosing an optimization. Also audit the
remaining whole-catalog validation, lookup-map and registry construction against
the admitted parent. Source binding, receipt integrity and recipient/replay
checks remain required; an unused publication receipt must not become a forged
receipt or an excuse to omit its underlying source checks.

## Execution output and incremental name hashing

An off-tree diagnostic counted canonical hash input by domain on the fixed
61-case paired sample, retaining every expected check and raw output. Including
the two workers' startup and warm-up, it recorded 43 full-catalog traversals
(215.45 MB), 43 ruleset traversals (26.10 MB), and 315,299 semantic-descriptor
hashes (20.54 MB before SHA padding). The latter includes rebuilding each
appended registry's full card-name lookup. Per-hash logging makes this diagnostic
unsuitable as a runtime measurement. The instrumented source was restored before
building the candidate; `hash-work-summary.json` and `hash-work-adapter` preserve
the evidence.

The compiler now has a distinct `CompiledExecutionCatalog` output for an
explicit synthetic execution identity. It shares source validation, building,
admission, ability/frame binding, registration identity checks, span checks and
unique-use validation with publication. Checked syntax uses have no carrier
hash. Publication binds them to the actual complete catalog hash and retains the
same receipt bytes; execution consumes the same checks without creating unused
receipts. No synthetic hash is placed in a publication receipt. Overlays that
need their actual graph identity, and the authoritative relink fallback, keep
the existing published-output path.

The append-only registry boundary also extends an existing name-hash index by
hashing only new names. It preserves dense IDs and collision handling, leaves
parent lookups immutable, and keeps indexes exact after a partial append followed
by refusal. Arbitrary internal registry cloning still discards its derived
lookup. A regression counts one hash for one new name; equivalence checks compare
against complete reconstruction for both registry extension APIs.

New regressions compare execution and publication graphs, rulesets and execution
identities across frame and variable-context fixtures. They check invalid source
origins and programs, changed frame costs, unknown/stale registrations and empty
source spans. Shared syntax tests preserve duplicate, unknown-form, malformed
span and empty-location refusals and exact published receipt hashes.

Three interleaved 61-case comparisons retain all expected checks and identical
raw outputs. Median combined case CPU falls from 7.112 to 5.167 seconds (27.4%);
native falls from 4.077 to 2.101, while PlayerView stays near 3.05 seconds. The
24-case slow sample also passes all checks and exact-output comparisons.

The complete paired release run passes all 11,738 cases through each boundary
in 166.40 seconds (2m46s), down from 212.83 seconds. Eight workers and cold
preparation remain included; Rust compilation is excluded. Native case CPU
totals 409.11 seconds and PlayerView 448.38 seconds, with no six-second overruns.
The two-minute target remains open. Evidence is `execution-summary.json`,
`execution-full-release-*` and `subset-execution-*` in the existing alpha evidence
directories. The preserved candidate is `execution-release-adapter`, SHA-256
`47ef5da4a7cafcd7b702b5f8a6183bd26564aa8fcdcf615a1dcb569587420e1c`.

A repeated 610-case diagnostic sample keeps exact outputs and places software
SHA-256 compression at roughly 13% of sampled cycles, down from the previous
29%. Allocation, freeing and memory movement remain prominent. This sampling
is diagnostic, not an additional acceptance timing; caller attribution is
needed before selecting the next structural change.

Timing qualification: the wrapper always creates a fresh corpus directory and
compiles a fresh prepared base, but its existing index-generation cache remains
in the default `use` mode. Thus “cold preparation” above means fresh process
loading and base compilation, not a forced miss of that pre-existing generation
cache. Preserve that distinction when comparing numbers, and use an explicit
cache-off run before claiming a completely cold two-minute result. A follow-up
stage probe measures corpus loading alone at 27.50 seconds.

The follow-up timing probe also passes all 11,738 cases per boundary, but takes
198.27 seconds on the same executable. Corpus loading is 27.50 seconds, paired
execution 133.57, and the remainder (preparation and cleanup) 37.20. The Python
runner uses 53.91 CPU seconds during paired execution; adapter case CPU totals
473.52 native and 508.60 PlayerView. Thus the 166.40-second result is a measured
run, not a stable upper bound. The probe does not isolate the reason for the
variation. Both results remain in the evidence; neither reaches the target.

Validation passes 64 focused tests: three execution/publication comparisons,
four shared syntax tests, two registry/name-index regressions, 45 compiler
syntax tests and ten compiler admission tests. Workspace all-target Clippy with
warnings denied, touched-source formatting, dependency policy and card-scale
architecture checks pass. All four new Rust tests are registered. The refreshed
census changes only its source fingerprint. The full release gate and all
workspace tests were not rerun.

Next profile corpus preparation separately, including its default generated-index
cache lookup, and measure a forced-cold path. Generation parses the cases before
execution loads them again; one preparation owner could retain those checked
inputs across the two stages without a cross-run cache. Preserve exact bytes,
source locations, structural validation and run-private corpus ownership. The
engine profile still needs reliable allocation/copy caller attribution: ordinary
and DWARF stack sampling on this optimized binary did not supply it. Retain all
recipient round trips, independent-root checks and final checkpoint/replay.

## Preparation input hashing

The separate preparation profile attributes 17.21 of 21.90 profiled seconds to
building the generation-cache input key, largely repeated `Path.relative_to`
ancestry work over 78,275 files. The walk now derives the relative directory
prefix once per directory, then appends each filename. It retains Path sorting,
exact path spelling, executable-bit and byte hashing, symlink handling, missing
inputs and bytecode exclusions. No input digest or validation is skipped.

Three interleaved unprofiled comparisons on the complete source-input inventory
produce the same digest in every run. Median wall time falls from 5.958 to 4.392
seconds (26.3%); CPU falls from 5.958 to 4.392 seconds. This is a preparation-only
improvement, not another complete-suite timing. Fifteen generation/cache tests
pass, including exact compatibility with the old algorithm and a bounded-work
regression for directory ancestry. Evidence is `execution-preparation.prof` and
`execution-generation-summary.json` in the existing alpha evidence directory.

## Static characteristic preparation

A separate frame-pointer profiling build supplies reliable caller attribution.
On the repeated ordinary sample, matching static contributions accounts for
13.6% of sampled time, early characteristic derivation for 8.4%, and single
static-program decoding for 3.6%. These are inclusive, overlapping diagnostic
measurements, not additive savings or acceptance timings. The profiling build
is separate from the normal release executable.

The type layer now receives the already-matched entry contributions and returns
its final matched contributions to the next layer. It still rematches after
every processed type operation, preserving selectors made eligible by animation,
conditions, timestamp order and refusals. It avoids two identical scans at the
layer boundary. The self-only source regression now bounds candidate visits at
five per card on boards of 8, 32 and 128 permanents, while comparing complete
characteristics against unrestricted source scans. A new regression animates a
land under a creature-only flying grant and stat bonus, in both source orders,
then phases out the animator and checks that both grants disappear.

Characteristic-defining power/toughness reads now borrow the catalog's prepared
static operations and their expression operands. They require exactly one
`DefinePowerToughness` operation, preserving the former single-program decoder's
shape restriction and unknown-program handling. A regression compares this
projection with the old decoder across every program in the published playtest
pack, including compound programs. This extends use of the existing typed plans;
it introduces no new cache or execution-specific rule path.

The next preparation change should keep generation and runner validation in one
process. On a cache miss, `generate-compliance-indexes.py` loads every source case,
then the runner loads and parses those same cases again in its private corpus.
Use the private corpus paths consistently and retain byte/limit binding and all
coverage checks. Any source change must still force parsing and validation.
Preserve the separate source-root grammar behavior used by packet preparation.
The default generated-index cache and a forced-off run must remain separately
reported. Also investigate the remaining whole-ruleset builder copy/hash when a
small synthetic overlay adds semantic names; canonical published hashes and
conflict/dependency checks must remain exact.

Three alternating 61-case comparisons preserve all expected checks and raw
baseline outputs. Median combined case CPU decreases from 5.207 to 4.902 seconds
(5.9%). Two 24-case comparisons, reversing candidate/baseline order on the second,
decrease median combined CPU from 8.156 to 5.395 seconds (33.8%). Individual runs
vary on the shared machine; these subset medians are not full-suite projections.

The first complete paired run passes all 11,738 cases per boundary in 201.22
seconds, with 428.04 native and 438.46 PlayerView CPU seconds and no six-second
overruns. Generation uses the default cache mode but misses: a new cache entry
is written during this run's preparation. This measurement therefore includes
index regeneration and is not directly comparable with the earlier 166.40-second
run. It is not an explicit `VIZIER_GENERATION_CACHE=off` measurement.

Evidence is `static-plans-summary.json` and `static-plans-full-*` in the existing
rules-work evidence directory, with subset raw outputs in the compliance-throughput
directory. The preserved normal release executable is `static-plans-release-adapter`,
SHA-256 `1724bf820663504852ca46a92e9c1b3bebe83ecfb24208c7e76a033b6f095762`.

The subsequent cache-hit run passes all 11,738 cases per boundary in **153.60
seconds (2m34s)**, compared with the previous 166.40-second measured result.
Native case CPU totals 386.03 seconds and PlayerView 402.37 seconds; neither has
a six-second overrun. Both complete runs keep eight workers, fresh corpus
directories and prepared catalogs, all recipient-root checks, final checkpoint
and replay, with Rust builds excluded. The two-minute target remains open;
these results do not establish capacity for another 30,000 cases.

Validation passes 18 focused Rust tests, strict all-target/all-feature Clippy for
`vizier-magic` and `vizier-content-magic`, touched-source formatting, dependency policy
and card-scale architecture. Both new Rust tests are registered; the census
needs no change. All workspace tests and the complete release gate were not
rerun.

An off-tree corpus-loading experiment replaces frozen dataclass tokens/spans
with immutable named tuples. All 11,738 parsed cases, including source locations,
have the same representation digest. One sequential comparison drops loading
from 22.12 to 19.33 seconds, but increases peak RSS from 540,716 to 627,892 KiB.
This is not retained: the modest time saving comes with a substantial memory
increase. It does not change the acceptance executable or runner. Evidence is
`corpus-tuple-*`; eliminating duplicate preparation remains the better next step.

## One preparation process

Corpus generation and runner validation now share a process and use the private
corpus paths from the first parse. Generation hands its `PreparedCases` directly
to the loader. Reuse requires identical root, input and expectation paths, both
source byte strings and limits. The loader still reads and bounds current files,
discovers new files, rejects missing/legacy/unpaired inputs and duplicate IDs,
and checks persistence families, releases, suites and coverage. The handoff is
not limited by the existing 32,768-entry parse cache. Cache hits carry no parsed
cases from a previous run. Other-worktree preparation retains the separate
process that imports that worktree's grammar.

Base catalog preparation runs alongside corpus preparation. The runner waits
for successful base completion before starting gameplay, and generation errors
terminate and reap the owned preparation process. The private directory and
shell cleanup boundary still cover the whole run, including scheduled consumers.

The first serial-base implementation passes the complete paired suite with
`VIZIER_GENERATION_CACHE=off` in 170.74 seconds. The final overlapping version
passes in **163.63 seconds**, including all generation, catalog preparation and
validation, with eight workers and Rust builds excluded. Both runs execute all
11,738 cases through each boundary. The previous observed generation-cache miss
was 201.22 seconds in default `use` mode, which additionally computed a cache key;
these are recorded modes, not interchangeable cold/hit measurements. The last
cache-hit measurement, 153.60 seconds, predates this preparation change. The
two-minute target remains open.

Seventy-eight focused Python tests pass: 42 runner tests and 36 script tests.
They cover byte/limit/path changes, malformed and newly added inputs, pending
cases, exact subprocess/in-process generated outputs, cache-hit isolation,
foreign-grammar refusal, parallel preparation, cancellation, exit propagation,
and overlapping consumers' directory ownership. Architecture and shell syntax
checks pass. Evidence is `preparation-full-off-*` and `preparation-parallel-off-*`
in the existing rules-work evidence directory. Rust and compiler content are
unchanged, so the retained release adapter remains `1724bf8206635048…`.

The cache-off run totals 391.72 native and 407.21 PlayerView CPU seconds, with
no six-second overruns. An off-tree dispatch experiment compares eight thread
controllers with eight independent Python process controllers, keeping the same
Rust workers, prepared base, case assignments and assertions. For 610 distinct
cases spread across the frozen corpus (1,220 boundary executions), thread runs
take 7.11 and 7.18 seconds; process runs take 7.62 and 7.40 seconds. A separate
repeated ordinary-case probe also shows no improvement. No process-pool change
is retained. Evidence is `paired-spread-probe.*` and `paired-process-probe.*`;
remaining execution work should be selected from an updated engine profile.

## Final-layer matching

Characteristic derivation stops at its requested final phase before rematching
static contributions. The prior implementation rebuilt a matching list after
layer 6 even when the query ended there, and after a changed final control or
color phase, then discarded that list. Later phases still rematch as before.
The four static-source regressions pass, including animation, ability grants,
removal and comparison with unrestricted source scans. Self-only source visits
measure three per object on boards of 8, 32 and 128 permanents; the regression
bound tightens from five to four. No new memo or invalidation rule is introduced.

## Semantic builder overlays

A ruleset builder now retains the frozen semantic registry and collects only
new or changed descriptors. It no longer rebuilds the entire base into a map
with a second owned string key per descriptor. Freezing merges the sorted base
and changes into the ordinary flat registry, validating all dependencies and
hashing the complete canonical representation. When no descriptor changed,
the frozen registry keeps its shared storage. Builder equality compares values
across both representations. Duplicate, conflict, capability-union and invalid
descriptor behavior remains unchanged.

Three new regressions compare mixed insertions and repeated capability widening
with a full rebuild, check refusal behavior without mutation, and show that a
one-name extension of 4,096 entries retains the base and stores one change.
All 100 rules tests and ten compiler admission tests pass. The three additions
are registered in the required-test inventory. Strict all-target/all-feature
Clippy for `vizier-rules` and `vizier-magic`, architecture, dependency policy and
touched-source formatting pass. The full workspace test/release gate was not
rerun.

Measured together with the final-layer matching change, three alternating
61-case paired comparisons reduce median combined engine CPU from 4.634 to
4.406 seconds (4.9%). A separate 610-case spread preserves all expected checks
and raw baseline outputs: combined CPU falls from 36.811 to 35.887 seconds
(2.5%), and wall time from 20.78 to 20.44 seconds. These are development subsets
with two workers and prepared bases, not complete-suite acceptance timings.
Evidence is `semantic-summary.json`, `semantic-*-*.log` and corresponding
`subset-semantic-*.json` records in the existing evidence directories.

The complete paired run with `VIZIER_GENERATION_CACHE=off` passes all 11,738
cases per boundary in **161.65 seconds (2m42s)**, versus 163.63 seconds before
these changes. Native case CPU totals 356.06 seconds and PlayerView 388.23
seconds, with no six-second overruns; the ordered case identities match the
previous run. This retains eight workers, fresh corpus and catalog preparation,
all boundary checks, final checkpoint and replay, excluding Rust builds. The
full wall-time improvement is modest; the two-minute target remains open.
The final normal release binary is `semantic-final-release-adapter`, SHA-256
`cffec59cac6befb0cbb71c22dc5c2883782784dfee18515a82609da03e0665cc`.
Full reports and timing are `semantic-full-off-*` and `semantic-full-off.time`.

## Runtime invocation admission

Catalog extension now checks invocation support only for appended abilities
once the existing exact-prefix and verifier proof succeeds. Invocation support
reads an ability and its referenced resolution programs, so unchanged earlier
rows retain their admission. New abilities still check old programs they reuse,
including direct, modal and payment preparation/alternative invocations. Changed
prefixes or verifier inputs retain full admission and the original first error.
The independent permanent-type gate still checks the whole catalog.

Two new registered regressions exercise old-program reuse in all four branches,
supported reuse, changed-prefix fallback and refusal order. Existing extension
tests also count the abilities actually visited. The four extension and 23 resolution-admission tests pass. Strict all-target/
all-feature MTG Clippy, architecture, dependency policy and touched-source
formatting pass. Three alternating 61-case paired runs reduce median combined engine CPU from
4.458 to 4.203 seconds (5.7%). A 610-case spread reduces combined CPU from
34.963 to 32.548 seconds; expected checks and raw baseline outputs match.

The complete cache-off paired diagnostic run passes all 11,738 cases per
boundary in **150.73 seconds**, including preparation and excluding Rust builds,
with the same eight workers. Native case CPU is 315.61 seconds; PlayerView is
388.57 seconds. Ordered case identities match the previous run and neither
boundary has a six-second overrun. Off-tree timers wrap unchanged runner
functions: paired execution takes 103.12 seconds and other work about 47.61
seconds. This is a diagnostic timing, not an uninstrumented acceptance claim.
The two-minute target remains open. The normal release binary is
`invocation-release-adapter`, SHA-256
`2404b2cf45a235b9239426a0d54f7284c0cf15f51f29c15880881524348b7edf`.
Evidence is `invocation-summary.json`, `invocation-full-off-*`,
`invocation-full-off.time` and `invocation-stages.jsonl` in the rules-work directory.

A longer off-tree controller experiment retains the complete corpus and runs
610 distinct cases five times (6,100 boundary executions), with eight unchanged
Rust workers and fixed case assignments. Runs alternate threads/processes/
processes/threads: wall times are 32.32/28.24/28.31/26.46 seconds and engine CPU
221.91/183.47/176.45/174.06 seconds. The initial engine CPU variation prevents
attributing the first difference to dispatch. Once engine CPU is comparable,
threads are faster. Parent garbage collection is negligible. No process pool
or garbage-collection change is retained. Evidence is `paired-sustained-probe.*`.

## Reuse coverage values during generation

The generator builds each set's coverage values once, then renders the TOML
index and tracker from those values. It no longer parses its own generated
TOML to make the tracker. Runner validation still parses the written index.
Support loading also uses the existing bulk-operation text snapshot while
retaining shard, schema, duplicate and collector-number validation. This avoids
reading those shards again after cross-set evidence indexing; inheritance still
follows the exact source root's policy.

All 48 focused script tests pass, including new coverage/tracker round-trip,
Unicode, both schema versions, invalid compiler hash and shared-text validation
cases. Architecture and diff checks pass. A cache-off preparation-and-validation
comparison takes 45.97 seconds before and 44.81 seconds after, with all 24,195
copied/generated files byte-identical (excluding Python bytecode). The combined
path-and-content SHA-256 is
`62fcaef3af58def46a0bc22e6c46e368c209265736ff1aac5189cd72eda2ef1d`.
Both validate 11,738 cases and 214 suites. This is a modest preparation-only
measurement, without base catalog preparation or gameplay; it does not replace
the complete paired timing above. Evidence is `coverage-summary.json` and
`coverage-before/after.*` in the rules-work directory.

## Fixed state-hash padding

State hashes use 17 section leaves in a 32-leaf binary tree. Rebuilding a root
previously recomputed 15 empty-leaf digests, their 15 leaf wrappers, and 11
entirely empty parent branches. These 41 hashes depend only on the tree shape
and domain strings. A fixed padding template now computes them once, while
each root rebuild still hashes all 17 sections and all 37 tree nodes that depend
on them. SHA-256, domains, byte ordering, root format and incremental updates
remain unchanged. The new regression compares with a complete independent tree
rebuild, then checks every section and repeated/multiple updates; existing frozen
known-answer vectors remain in the focused validation set.

The three focused hash tests pass, including frozen known answers and the new
section-update regression. Strict all-target/all-feature MTG Clippy, architecture
and touched-source formatting pass.
Three alternating 61-case paired runs reduce median combined CPU from 6.944 to
5.994 seconds (13.7%) and preserve all expected checks and raw outputs. A
610-case spread also passes exact output checks; its 53.882-to-37.285 CPU-second
difference includes host-load variation and is not treated as an isolated gain.

The complete uninstrumented run with `VIZIER_GENERATION_CACHE=off` passes all
11,738 cases per boundary in **146.27 seconds (2m26s)**. This includes the coverage
preparation change, eight workers, all assertions/recipient-root checks and final
checkpoint/replay, with Rust builds excluded. Native case CPU totals 318.74
seconds and PlayerView 389.82 seconds; no six-second overruns and ordered IDs
match the prior run. Host contention prevents attributing the complete wall-time
difference solely to padding. The two-minute target remains open. Evidence is
`padding-summary.json`, `padding-full-off-*` and `padding-full-off.time`. The
normal release binary is `padding-release-adapter`, SHA-256
`21d41275446195458f25e2b6938124df9c8817b304e7ad794487d48636dbdd75`.

## Refuse absent exile selections before catalog search

`semantic_cascade_selection::public_object_selection` now checks the recorded
public exile prefix before searching abilities for a discover producer. Both
predicates remain unchanged. Ordinary spells with no such selection therefore
avoid a whole-catalog scan. The two recipient-root tests pass, covering direct
and targeted discover, cascade, both recipients, cast/decline continuations and
forged authority/exile data. Strict all-target/all-feature Clippy for MTG and
compliance, architecture and scoped formatting pass.

Three alternating 61-case paired runs are effectively flat: median combined CPU
is 4.082 seconds before and 4.151 after. A distinct 610-case spread drops from
31.653 to 29.799 seconds. Both retain expected checks and identical raw outputs.
The change removes known catalog-size work; no full-suite improvement is claimed
from these subsets. Evidence is `visibility-summary.json` and `visibility-*`
logs. The retained normal release binary is `visibility-release-adapter`, SHA-256
`73835588f76b5b831d27d0fab8611ecefaf60b217b82c5c683513d4fc73fc44b`.

## Compact checked preparation records

Eight preparation workers now run the ordinary complete input/expectation parser
and prepare the three checkpoint/replay rewrites. They return checked metadata,
typed expectations and source variants rather than complete syntax trees. All
syntax, alias, runner-directive and resource-bound checks remain. Policy errors
are retained with their exception type and arguments and raised only when that
policy is selected. Reapplying policies or changing limits reconstructs the
original typed input and prior rewrite, preserving authored-directive rules and
original diagnostic spans. Worker tracebacks are not retained in failure records.

The existing run-private handoff still compares root, input/expectation paths,
source bytes and limits. Changed or new files take normal parsing; duplicate IDs,
orphans, releases, suites, coverage and persistence-family checks still run.
Parallel results preserve path order and ordinary failure order. All children
are joined. Small corpora and one-core hosts use the original serial loader;
foreign-worktree generation keeps its original grammar and calling convention.
There is no persisted parsed-case cache in this path.

The off-tree 5,869-case probe takes 7.20/7.09 seconds serially, 6.71 seconds with
full-tree process transfer, and 1.01/1.00 seconds with compact results. Metadata,
expectations and rewritten inputs match. Complete cache-off preparation and
validation then drops from 44.81 to **25.99 seconds**. An exhaustive comparison
matches 24,167 copied/generated files (excluding changed runner code) and all
46,952 policy variants for 11,738 cases. Execution-input SHA-256:
`4ae4914b7bd7fc7426ae6e70208fdc705cf3c8ebb9ce0931eeb16e1afd268e1c`.

Forty-three focused runner tests and 49 script tests pass. They include real
process workers, child cleanup, ordered duplicate/parse failures, changed inputs,
limits and roots, all policy combinations, chained rewrites, deferred bound and
Unicode errors, and the older grammar loader contract. Architecture and diff
checks pass. Evidence is `compact-preparation-probe.*`, `compact-corpus-audit.*`
and `compact-preparation-summary.json`.

The complete uninstrumented cache-off paired run passes all 23,476 boundary
executions in **121.62 seconds**, including preparation and excluding Rust builds.
It retains eight runtime workers, all assertions, recipient-root checks and final
checkpoint/replay. Ordered IDs match the previous run. The normal release adapter
is the visibility binary above. This is still 1.62 seconds over the target;
remaining serial configuration parsing is the next preparation candidate.
Full evidence is `compact-full-off-*` and `compact-full-off.time`.

## Parallel generated-index parsing

Generated TOML indexes now pass through a bounded preparation pool before the
runner consumes them. The handoff carries the exact text and ordinary parsed
payload, scoped to this run's root and paths. The loader still reads current
files and compares their text, falls back on changes or unknown paths, returns
private decoded dictionaries and runs every coverage/suite/reference check.
Malformed unused indexes remain deferred; selecting one preserves the ordinary
syntax diagnostic. Missing files cannot use an earlier parse. No persistent
index parse cache is introduced.

An alternating off-tree probe of 430 documents takes 3.725/3.788 seconds serially
and 0.689/0.645 seconds with eight workers, with identical parsed values. Four
new real-pool tests cover isolation of returned values, source edits, other paths,
missing files, deferred errors and repair after a failed parse. All 47 focused
runner tests and 49 script tests pass. Evidence is `parallel-toml-probe.*`; the
complete current-tree cache-off measurement follows separately.

The complete uninstrumented cache-off run passes all 23,476 executions in
**120.49 seconds**, with unchanged ordered IDs, eight workers, full preparation,
recipient-root checks and final checkpoint/replay. Native CPU totals 302.93
seconds and PlayerView 369.95 seconds, with no six-second overruns. This remains
0.49 seconds above the target. Evidence is `documents-full-off-*` and
`documents-full-off.time`.

## Copy fixture contents without metadata

Run-private corpus preparation now copies file contents without preserving
timestamps, permissions or extended attributes for each fixture. These files
are consumed as data; runners and executable adapters use their original paths.
Files remain independent copies, including dereferenced symlinks. A focused
test verifies identical bytes, writable copies of read-only inputs, and source
isolation after rewriting and deleting private files. All nine integrated
preparation tests, architecture and diff checks pass.

An alternating complete-corpus copy probe takes 3.141/3.000 seconds with metadata
and 2.282/2.405 seconds without it. It does not exclude any files. Evidence is
`compliance-copy-probe.jsonl` and `copy-preparation-tests.log`.

## Final current-corpus acceptance

Runtime source commit `15df4e5708` passes the complete uninstrumented run in
**117.92 seconds (1m57.92s)** using:

```sh
VIZIER_GENERATION_CACHE=off scripts/run-conformance.sh fast-prebuilt --player-view
```

External `/usr/bin/time` covers private corpus copying, index generation,
validation, base preparation, both boundary executions, reports and shell
cleanup. Rust compilation is excluded. Eight gameplay workers run all 11,738
cases through each boundary. All 23,476 executions pass, with zero failures,
unsupported cases, engine faults or six-second CPU overruns. Native CPU totals
306.93 seconds and PlayerView 365.98 seconds. Ordered case IDs match the previous
complete corpus. Full catalogs and definition identities, assertions,
recipient-root proofs and final checkpoint/replay remain enabled.

The audit matches all 30,111 tracked source and fixture files in the benchmark
snapshot, verifies the release adapter SHA-256 against the visibility binary
above, and confirms cleanup of the private corpus. No Rust runtime code changed
after that binary's tested build. Focused tests and architecture checks pass;
the previous strict MTG/compliance Clippy validation still applies. The last
copy change passes all nine integrated preparation tests.

The measurement artifacts were
`copy-full-off.time`, `copy-full-off.log`, `copy-full-off-native.json`,
`copy-full-off-player-view.json`, `compliance-final-source-digests.json` and
`final-acceptance-summary.json`. The observed margin is only 2.08 seconds on a
shared host; it is a measured pass, not a guarantee under arbitrary contention.
Growth to 30,000 additional cases needs a separate scaling measurement and
further throughput work.
