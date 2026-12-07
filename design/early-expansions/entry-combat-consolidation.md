# Entry choices and combat-effect consolidation

Status: active

Base: the shared `79aef71f6` main checkpoint, following `fa1d9bc43`. The backend
lane owns this Route C, systemic/publication repair. Shahrazad remains in its own lane.
Keep the 451-card publication intact until the focused admission gates pass.

## Architecture failure

The 453-card trial exposed three single-consumer actions: `ChooseEntryColor`,
`CreateBlockingProhibition`, and `MakeObjectsUnblocked`. The latter two also
add single-consumer source effects. Preserve the shrink-only ratchet and the
inline full-clause check. Passing behavioral cases do not close this review.

## Representation decisions

1. Replace opponent/color action siblings with one entry-value decision and
   a validated value-domain operand. Keep `EntryValueKind` typed through
   compilation and static-program decoding. Preserve ordered slots, deciding
   player, legal options, public visibility and designation meaning. Copy,
   characteristic-profile and object-integer choices retain their distinct
   operand/continuation contracts; they cannot use an operand-free value
   declaration. Include basic-land-type choices in the common declaration:
   their current Aura-specific resume path does not justify a separate choice
   action. Preserve Aura target validation and attachment creation while
   consolidating the entry planner. Reject a mixed-domain declaration unless
   that planner consumes all of its choices.
2. Consolidate captured-subject attack requirements and blocking restrictions
   behind one typed rule-effect declaration. Its operands identify the rule,
   subject and duration. Preserve the existing requirement/restriction query
   events, target validation and selected-game scope. An attack requirement
   can capture a player; a blocking restriction applies to a live permanent.
   Reject invalid subject/rule combinations instead of broadening either rule.
3. Consolidate removal from combat and becoming unblocked as combat-membership
   changes with an explicit operation kind and bounded selected objects. Keep
   selection separate from mutation: Ydwen composes the existing related-object
   selector and sole-blocker history filter. Preserve recorded blocker history,
   source LKI, the staged combat graph and the ordinary `CombatChanged` reducer.

Migrate the existing consumers with each shared representation. Removing only
the new variant names, adding policy allowances, or moving a card-shaped bundle
to another enum would leave the defect open. Keep concise compliance authoring
forms when they lower to the shared model; add no observation fields.

## Delivery and evidence

The first implementation increment consolidates resolved combat effects into
`ChangeCombatMembership { kind, objects }`. Both operations accept selected
object references and share the staged `CombatChanged` event. Last-known
objects do not mutate the graph; removal preserves recorded blocker history
for surviving attackers. The evaluator rejects non-object removal operands
before constructing an effect. Existing serialized actions remain until the
coordinated IR boundary below, so this increment does not close admission.

The existing combat matrix adds empty, last-known, duplicate and multi-object
selections, shared staged-event composition and unchanged authoritative input.
Retain the source-departure, phasing, returned-incarnation and child-game cases
alongside evaluator operand/bound checks. Verify this runtime-only change
against the existing cardpacks before changing their operation tags.

The runtime-only increment passes eight focused combat/evaluator tests and
the 30-stage repository gate on the `fa1d9bc43` base. The final report is
`target/verify/m5b-combat-bounded-parallel.json`: 1,479 active native tests,
five ignored, 1,085 compliance cases and the retained-package browser/WASM
checks. Test execution takes 105.53 s; the slowest native test takes 1.742 s.
The [query report](condition-query-cache.md#combined-runtime-boundary) records
the failed serial experiment and build costs. No schema, cardpack, observation
or required-test inventory changes accompany this runtime consolidation.

### Captured-rule preparation

The backend lane rebased the verified performance commits onto `79aef71f6` in
`codex/early-expansions-ir`. The pushed `codex/early-expansions-perf` branch
retains its history. This increment replaces the attack-requirement and
blocking-prohibition source variants with `CreateRuleEffect`, carrying a typed
rule, recipient and duration. Their shared lowering preserves the published
action encodings. The evaluator emits the same shared rule/subject/duration
shape for spell and ability resolution; one constructor owns query-effect
creation and the blocking rule's live-permanent check.

The policy replaces the two retired source names with their shared declaration
in the existing `Create` sibling cluster, reducing its registered membership by
one. It removes their retired card-shaped registrations and adds no
single-consumer allowance. The action siblings remain open until the IR
boundary. Existing source hashes retain their encoded meaning; compiler
semantic tag 183 distinguishes attack requirements with an explicit non-turn
duration. No published consumer uses that added source shape.

Sixteen focused tests pass, including captured operands and durations, missing
capabilities, hash discrimination and legacy hashes, identity-independent
compilation, combat loss/LKI, child-game isolation and departed-player effects.
The existing specialized-path characterization passes without updating its
expected hashes. Native inventory preparation took 62.54 s and adds two tests,
with none removed. Logs use `target/verify/m5b-rule-effects-*`.

The fast gate passes native correctness for 1,485 tests, with five ignored,
and the complete compliance suite. Set audits, the architecture ratchet,
published cardpack verification, Clippy, type checking and retained-WASM
checks pass. The aggregate test timer stops web unit tests at 120.13 s;
browser tests do not run. Twelve native tests exceed their 2 s limits,
including the departure matrix (7.973 s) and Tetravus ordering (7.319 s).
This is an incomplete gate, not a verified publication boundary.

The report is `target/verify/m5b-rule-effects-fast.json`: 463.01 s total,
120.13 s test execution and 342.89 s preparation/checks. Native execution
takes 95.29 s; the fast adapter build takes 148.84 s; compliance takes
10.57 s. A process sample during adapter preparation records a 39.17
one-minute load average, a subgame-worktree compiler and another disposable
browser harness. That sample does not isolate the native timing regression.
Do not repeat this unchanged capped run. Finish the remaining representation
work, then validate that changed boundary with the timer and per-test limits
intact. No admissions, schema publication or deployment accompany this
checkpoint.

### Shared entry planner and domain action

The backend lane now routes Aura resolution through the common permanent-entry
planner. It validates the original spell target before each resumed choice and
creates the attachment relation in the entry batch. The ordered entry cursor
handles opponent, color and basic-land-type choices, including repeated domains.
The concise compliance basic-land-type form lowers to that shared declaration.
The compiler no longer owns an exact-clause Aura entry parser.

The reduced Aura regression checks all three domains, unchanged authoritative
state while choices remain open, checkpoint restoration, answer retries,
attachment endpoints and the enchanted land's resulting subtype. The runtime
preparation passes five entry tests, two wire-prefix tests, the prior-codec
rejection test and six compiler entry/Aura tests. Its native inventory adds one
test and removes none. `target/verify/m5b-entry-planner-tests.log` records the
five native entry tests (0.31 s). These results precede the IR changes below.

The shared action replaces `ChooseEntryBasicLandType`, `ChooseEntryOpponent`
and `ChooseEntryColor` with `ChooseEntryValue`. Its operand uses a typed
`EntryValueDomain` constant; the verifier rejects domain parameters and captures.
The static decoder requires matching registers, one-item decisions, consecutive
slots and a complete bounded declaration. The existing `Choose` sibling cluster loses
two members; no single-consumer allowance accompanies the replacement.

At this entry increment, all 75 rules tests and 18 focused compiler, engine and
wire tests pass. The focused set includes the child-game entry/concession matrix.
The content suite passes 72 of 73 tests; its remaining permanent-condition test
rejects the retained ruleset-v150 cardpack. Four existing land-type Aura compliance
cases pass through the rebuilt production adapter, covering all options,
illegal-target resolution, granted abilities and reentry. Workspace/all-target/
all-feature Clippy passes with warnings denied. The native inventory contains
1,492 tests, two more than the previous pushed checkpoint and none removed.

Logs use `target/verify/m5b-entry-domain-*`. Canonical native preparation takes
70 s and the focused adapter build takes 27.25 s. These are build measurements,
not test execution. The rules and content logs retain the complete suite output;
the compliance log records four passes and no unsupported cases or engine faults.

Development retries included two failed native preparations for incorrect test
API types, one missing-basic-land fixture correction, two failed compile checks
for the new IR wiring, and three failed Clippy attempts for lint findings. Times
for those failed preparations are unavailable. Two successful runtime-test
rebuilds took 31.69 s and 32.17 s before the final IR rebuild. Include this rework
in the final throughput audit; checking the edited test target before workspace
code generation would have caught the type errors without those native builds.

The architecture check finds stale census references to the retired variants.
Its refresh stops with `StaleEvidence` for Wyluli Wolf: compiled-ability evidence
hashes include `program.version`, so IR 90 invalidates the prior evidence across
the pool. Do not rewrite those hashes or refresh cardpacks to pass this partial
boundary. Complete the two remaining action migrations, run the required
behavioral evidence, then regenerate evidence, census and publication together.
The source inventory counts two fewer inline full-clause matches and two fewer
`strip_prefix` calls; it reports no native or runtime card-debt growth. The full
architecture gate and repository verification remain open.

Keep IR 90, catalog 188, ruleset section 151, manifest 162 and state codec 43
unpublished until the captured-rule and combat-membership migrations finish.
The implemented entry action uses tag 87, its constant uses operation tag 36,
and its value type uses tag 24. Reserve action tags 88/89, operation tags 37/38
and value-type tags 25/26 for captured-rule and combat-membership operands in
this same boundary. Retire prior tags without reuse. The state migration retires
the separate basic-land-type continuation, reserving private field 25 and
decision-stage tag 7; chosen values retain their existing typed representation.
Do not regenerate or push interim cardpacks. The published count remains 451.

With the native query and runtime combat gates complete, implement the remaining
representation changes at one coordinated IR/ruleset boundary. Retire old
serialized tags without reusing them. Since main contains
a published cardpack, record new compatibility versions rather than rewriting
the 451-card contract. Coordinate those allocations with the subgame lane
before its next integration.

Preserve compiler identity-independence, malformed/trailing-input rejection,
exact operands, missing-capability failures, codec round trips and complete
canonical/effective rendering. Run the existing ordered entry, combat-history,
attack-requirement and Ydwen suites, including child-game isolation, restored
choices, retries, phasing/source departure and replay. Add reduced regressions
for any uncovered generalized operand.

Re-run the architecture census against the trial admissions. Promote Jihad
and Ydwen through their declared focused evidence only after the ratchet passes;
then regenerate publication artifacts and run the full repository gate. Keep
build/preparation and test execution separate. Reuse the affected L200/C4
measurements only while their runtime implementation and version tuple match.
The mandatory final set audit still owns consolidation gaps and card-throughput
analysis across all 163 ARN/ATQ identities.

### Shared captured-rule and combat-membership IR

The backend lane has implemented the remaining action migrations at IR 90.
`CreateRuleEffect` takes typed rule, target and duration registers; its compiler
and evaluator share the declaration for Siren's Call, Nettling Imp and Ydwen.
`ChangeCombatMembership` takes a typed operation kind and bounded object set.
Mijae and Ydwen share that action and source representation. Scalar-object
construction and related-object selection remain separate from combat mutation.

The final allocations are action tags 88/89, constant operation tags 37/38 and
value-type tags 25/26. Rule tags 1/2 mean attack-if-able/cannot-block; membership
tags 1/2 mean remove/become-unblocked. Operation 39 constructs a one-element
object set, preserving last-known references. The combat planner ignores those
references. Converting an unavailable source to a target skips its dependent
rule action while independent related-object effects still resolve. Both actions
retain their non-suspending resolution/trigger-resolution contracts and bounded
work prices. Retire tags 44/71/84/85 alongside the earlier entry tags.

The renderer checks the captured rule's subject, duration and action contract.
Its combat branch handles both operation kinds with scalar and related-object
selections and preserves sentence case. Codec tests reject unknown metadata
tags. The verifier rejects metadata parameters/captures and wrong scalar-set
operands. Hash tests distinguish kind, selection, recipient and blocker-history
filters while preserving the existing source hash meanings; semantic tag 184
encodes the added source combinations.

Verification at this source checkpoint:

- Workspace/all-target/all-feature Clippy passes with warnings denied. The
  subsequent hash-only test addition passes compiler Clippy.
- All 76 rules tests and 63 evaluator tests pass. Five combat-loss lifecycle
  tests, the child-game combat case and seven entry-value cases pass.
- Four random compiler tests, three attack-requirement compiler tests, the
  captured-rule lowering test, two rendering regressions, four hash tests and
  the new operand-codec test pass.
- The rebuilt production adapter passes all 1,086 compliance cases, including
  the declared Jihad and Ydwen cases, with zero unsupported cases or engine
  faults. See `target/verify/m5b-combat-domain-compliance.json` and `.log`.
- Native inventory contains 1,497 tests, five additions and none removed from
  the entry checkpoint. Native preparation takes 72 s, followed by 15.40 s for
  the hash regression; adapter preparation takes 43 s. Another worktree's
  compiler overlaps the first native build. Keep these preparation costs
  separate from test execution. Aggregate compliance wall time is unavailable.

The 453-card candidate census in
`target/verify/m5b-combat-domain-trial-census.json` includes both proposed
admissions and finds no new single-consumer variant in any of the three tiers.
Five cards consume `ChooseEntryValue`, three consume `CreateRuleEffect`, and
two consume `ChangeCombatMembership`. The policy records the shared names in
the existing sibling clusters: replace the two `Create` action members with
one and add the shared combat source declaration to `Change`. No new cluster
or single-consumer allowance accompanies these changes.

The full architecture gate still reads the old published census and reports
retired names and a stale fingerprint. The candidate census alone does not
close that gate. The current gate expects refreshed supported source/evidence
before checking a proposed admission; the focused card gate checks architecture
before promotion. Resolve that ordering through a candidate-input check, then
regenerate admitted evidence, census and artifacts together. Keep the 451-card
publication, all five allocated versions and these local commits unpublished
until the coordinated gates pass. The final repository/reference gate and the
affected performance rows remain open.

Development retries include the verifier's function-size split and two missing
semicolon Clippy findings. Earlier compile retries corrected renderer method
visibility and a test's self-crate path. Failed-check durations are unavailable.
No runtime optimization or new speedup claim accompanies this IR migration.

### Candidate admission and publication preparation

The integration lane added a read-only candidate mode to the architecture
checker. Supply `--candidate-source` and `--candidate-evidence` to `check`;
the tool compiles a fresh census and applies the existing validator to it.
Candidate records must retain the published sources and match the pinned set
sources for additions. The tool includes candidate names in runtime identity
checks and rejects duplicate or missing identities. It cannot update the
published census or policy baseline. All 28 architecture-tool tests pass,
including the candidate-input regressions.

The candidate architecture gate passes for all 453 identities. The integration
lane prepared Jihad and Ydwen's support shards using the prior checkpoint's
passing compliance report and rebuilt adapter
`56fea4561009340dc185c411e5114fcfe159ba0b15d9054fd74ce0d180a8a025`.
The declared cases total 1.147 s for Jihad and 0.471 s for Ydwen in that report.
`card_promotion.py --passed-report` now checks runner case outcomes, including
expected command rejection, and refuses incomplete, duplicate or failing
reports. The combined architecture/promotion tool suite passes 31 tests.
The card process documents this coordinated-IR preparation path; ordinary
card lanes retain the focused gate's promotion path.

The generated draft publication contains 453 cards: ATQ 85/85 and ARN 77/78.
The integration lane refreshed the source/evidence shards and cardpacks,
coverage, browser manifests and architecture census. The ordinary architecture
gate passes, and the refreshed baseline removes retired registrations. Existing
manifest records retain their rendered rules text; Jihad and Ydwen are the two
added records. Shahrazad remains in the subgame lane.

Publication preparation required a retry: an ad hoc report guard rejected
successful negative cases because their adapter result code was 1. The shell
continued generation before promotion, producing an interim 451-card draft.
After correcting the guard, the integration lane reran generation with both
admissions; that pass took 64.87 s wall. The new report-reading tool removes
the manual guard. Shell-child instruction totals are not a runtime measurement.

The characterization refresh takes 37.68 s to build and 1.64 s to execute.
All 24 command-trace and event-chain hashes remain unchanged; the state roots
change with codec 43 in the pinned header. The first systemic gate passes
125 compliance, 74 content and 418 compiler tests, plus 480 of 481 engine
tests. The remaining frozen root still expected codec 42. Its corrected test
checks the codec-43 root and preserves the old codec-42 answer, proving the
hashing algorithm did not change. That exact regression passes after 27.09 s
of checking and 30.82 s of native preparation. The systemic gate's Clippy
preparation takes 50.52 s; the gate now uses the canonical `target/verify-checks`
cache instead of creating another check cache in the default target.

The systemic rerun passes in 174 s wall, including build/preparation. It runs
1,308 library tests, one ignored compiler capacity test, the 16 selected
compliance cases, and publication/transcript/WASM provenance checks. Logs use
`target/verify/m5b-combat-domain-systemic-final.log`. Keep these admissions and
allocated versions unpublished until full/reference verification passes.
The affected runtime measurements, rollout checks and final 163-card audit
remain open.

### Reference gate and repeated test replay

The first reference run completes all 32 correctness stages and passes the O2
runtime probe. It takes 569.17 s wall: 107.97 s of test execution and 461.20 s
of preparation/checks. Native selection contains 1,497 tests, five ignored;
the release adapter passes all 1,086 compliance cases. The report is
`target/verify/m5b-combat-domain-reference.json`.

The gate fails seven timing checks. The repository, Rust-check, Rust-test,
compliance and web groups take 17.25, 112.71, 127.10, 197.06 and 28.90 s.
Their restored-cache reference limits remain 8, 28, 20, 5 and 28 s. This
source-edited run includes native preparation (61.34 s), release-adapter
preparation (180.08 s) and reference-probe preparation (74.93 s). Another
worktree's compiler overlaps the release-adapter build; no sample establishes
that overlap during the earlier native stage. The 120 s test-execution limit
passes. Preserve the group limits and distinguish a source-edited measurement
from the restored-cache reference profile.

Two native tests also exceed 2 s under four-process execution: the active
departure phase matrix takes 2.336 s and Tetravus ordering takes 2.585 s.
Three isolated, interleaved before/after pairs use the same canonical native
feature selection, fixture inputs and version tuple. Process samples place
most execution in replay and its checked canonical-hash reconstruction.

| Test | Before wall | After wall | Before instructions | After instructions |
|---|---:|---:|---:|---:|
| Active departure phase matrix | 1.13 s | 0.95 s | 6,599,000,260 | 5,605,115,342 |
| Tetravus ordering and quantities | 1.20 s | 0.38 s | 7,251,450,684 | 1,999,361,393 |

The departure helper no longer calls explicit replay after a restore that
already verifies the complete history. Tetravus validates the shared two-turn
setup and pending ordering decision once, then branches from that snapshot.
It retains both trigger orders and amounts 0, 1 and 3, restores both suspended
choices in each branch, compares complete records, retries the ordering answer
and replays each resulting suffix. Pending-command idempotency records remain
in the snapshot. These edits change test setup only; production restoration
and its validation remain unchanged.

The instruction reductions are 15.06% and 72.43%. Median process RSS changes
from 15,872,000 to 15,708,160 bytes for departure and from 17,862,656 to
16,605,184 bytes for Tetravus. These process measurements do not establish
match-owned heap usage. Logs use `target/verify/m5b-*-paired-*`; one-millisecond
samples use `m5b-*-sample.txt`. The immutable native executable hashes are
`fece88375fdb42a7eb9a01f1d973f28855856684caf11335878eb38cd495ade2`
before and `4a61c68243610f71c3338ba7e8387051dde0fe2cee34238aaa4d1d9ac759354f`
after. Edited-target checking takes 16.67 s and canonical native preparation
takes 33.32 s. No test names or required inventory entries change.

The card process now documents shared validated snapshots for answer matrices.
The complete four-process native selection passes 1,492 active tests, five
ignored, with no timing overrun. Its slowest test is the departure phase matrix
at 0.980 s. Logs use `m5b-test-replay-native`; workspace/all-target/all-feature
Clippy passes in 20.24 s. The affected runtime rows and full repository gate
remain required before publication; the restored-cache group overruns remain
open for the throughput audit.

### Affected runtime rows on the coordinated tuple

The backend lane reran L200-conditions, X and C4 against the draft IR-90,
ruleset-151, codec-43 boundary. Three serial rounds interleave those workloads,
with 100 query samples and one replay sample per run. The uninstrumented
release executable has SHA-256
`6068b0c95e1c2b4c5e8a0ef577cc91ef6a4e256dd4d0b90301f523dfdbe432b8`.
It comes from the first full reference build; the later edits affect tests
and process documentation only. No compiler overlaps these measurements.
Reports and immutable binaries live under
`target/performance/m5b-combat-domain/`.

All three runs pass `--enforce-budgets`. The table uses the worst p95 across
the runs and, for conditions, both absent and late-present witnesses.

| Work | Worst p95 | Limit |
|---|---:|---:|
| Guarded-board priority pass | 1.480 ms | 5 ms |
| Guarded-board ordinary projection | 4.502 ms | 10 ms |
| 32 blocking queries among 256 effects | 0.064 ms | 10 ms |
| Remove 32 changed-control blockers | 0.156 ms | 5 ms |
| Phase out 32 blockers and retain their information | 0.600 ms | 20 ms |
| Commander payment query | 2.171 ms | 10 ms |
| Commander tap transaction | 0.028 ms | 5 ms |

The guarded priority pass's worst p99 is 1.932 ms against 20 ms. Commander
replay exceeds 34,129 events/s in each run. Median process wall/instructions
are 1.91 s / 13,708,174,255 for conditions, 0.22 s / 1,723,869,817 for X,
and 9.36 s / 90,866,657,784 for C4. These totals include construction and
equivalence checks; they are not per-command costs or a before/after speedup.

A separate allocation/profiling build takes 55.82 s and has SHA-256
`3a0a854940341fb98b7ddc2c96057985c09d706834408eef6fba7e814ea638ee`.
Each affected row passes its allocation budget with shared packs excluded.

| Workload | Allocations | Allocated bytes | Peak bytes | Retained bytes |
|---|---:|---:|---:|---:|
| Guarded board, either witness variant | 5,445 | 590,420 | 180,300 | 175,772 |
| Combat and retained absence information | 3,278 | 1,265,284 | 627,228 | 408,236 |
| Commander | 82,475 | 3,328,307 | 396,568 | 373,172 |

Those rows, both proposal variants and the bounded custom-IR row report zero
teardown residue and zero release of preexisting bytes. The one-sample counter
runs retain 780 condition requests / 776 hits / four misses / 800 candidate
reads for both the sweep and ordinary pass. Projection records 3,900 requests,
3,888 hits, 12 misses and 2,400 candidate reads. Combat visits 64 combatants,
removes 32, and evaluates 32 captured-rule queries over 8,192 effect visits.
Dispatch-time program verification, full-scan proposal work and payment-limit
exhaustions remain zero in the measured production paths. The fixture's checked
reference, command equivalence and replay assertions pass.

These measurements close the affected native runtime rows for this boundary.
They do not establish host durability latency or replace the retained-host,
WASM and coordinated deployment checks owned by the separate rollout.

### Prepared reference run and remaining throughput work

The prepared reference run finishes all 32 correctness stages in 188.00 s:
80.89 s test execution and 107.12 s preparation/checks. All 1,492 active
native tests, 1,086 compliance cases, browser/WASM checks and the O2 runtime
probe pass. No individual test exceeds its limit; the slowest native case
takes 1.616 s. The report is
`target/verify/m5b-combat-domain-reference-prepared.json`.

Four group limits still fail: repository 20.27/8 s, Rust checks 63.59/28 s,
Rust tests 56.95/20 s and compliance 10.67/5 s. Web now meets its group limit.
Keep the overall reference result failing. Do not repeat the same full run
until an identified cost or input changes.

Before this run, explicit browser, compliance, transcript and runtime builds
take 0.52, 0.32, 4.50 and 0.21 s. Within the gate, canonical native preparation
still takes 12.41 s and transcript preparation takes 6.23 s. Native execution
takes 38.23 s and compliance takes 10.24 s. Unlimited checks take 11.08 s;
the remaining set checks take 48.99 s. These costs remain visible despite
preparing the artifacts. Investigate repeated feature builds, process-local
fixture work and snapshot scans instead of increasing the group limits.

A traced ARN audit takes 17.22 s. Its membership step occupies about 13 s,
followed by about four seconds refreshing candidates and the compiler audit.
The membership CPU profile records 117,683 calls to `json.loads` (6.646 s
cumulative), gzip reads (2.121 s) and snapshot hashing (0.223 s), within
12.159 s of profiled execution. ATQ invokes the same full-snapshot reader.
The profile process retires 69,855,788,255 instructions, including profiler
overhead. The subgame lane has an active Clippy process during this diagnostic;
do not treat its wall time as an idle-machine baseline. Logs are
`target/verify/m5b-arn-audit-profile.log` and
`target/verify/m5b-membership-before.{log,pstats}`.

Next, share snapshot parsing across enabled sets while retaining the complete
membership and original-printing checks. Measure that change with unchanged
snapshots and generated outputs. Profile native execution and compliance before
changing their process topology. This work contributes to the mandatory final
throughput audit; neither that audit nor the 453-card publication is complete.

### Shared printing-snapshot scan

The set checker now passes its enabled non-2ED sets to one
`update-card-set.sh --check SET...` invocation. The membership importer verifies
the snapshot SHA-256 once and collects the requested memberships during one
complete JSONL scan. Each set retains its existing metadata, collector-number,
support-shard and original-printing checks. The reader includes original
printings outside the requested sets, including records after the selected
printings. The single-set importer uses the same reader. No persistent cache,
validation-skip flag, source format or cardpack changes accompany this edit.

Three interleaved comparisons use the same implementation and pinned snapshot:
two single-set imports versus one combined ARN/ATQ import. Both modes run
`--check` and leave tracked outputs unchanged. Median combined single-set wall
time is 21.97 s; the batch takes 10.55 s (51.98% less). Median retired
instructions fall from 125,077,089,630 to 62,666,524,248 (49.90% less).
These counters measure the Python processes themselves. No compiler overlaps
the comparisons. Logs use `target/verify/m5b-membership-single-*` and
`m5b-membership-batch-*`.

The immutable reader SHA-256 is
`6a08e3deeed93011fd7144dd1ef5dd814221c794821e48cbc2826ab314dd9003`;
the snapshot SHA-256 is
`7f2ad93d97095bb0fc54d6aa3de617e20613e295a11558b9115156299c27706b`.
The full set checker passes in 26.48 s, including both compiler audits,
publication checks and nine compliance indexes from 1,086 cases. This is an
observed whole-stage cost, not a matched whole-stage speedup claim. ARN remains
77 parsed / one unsupported; ATQ remains 85 parsed.

All 21 Python test modules pass. Six added tests cover single/batch byte
equivalence, one scan and pin check, per-set drift, provenance failures,
incorrect snapshot hashes, CLI selection and shell argument rejection.
The first shell probe exposed Bash 3.2's empty-array `nounset` behavior;
the corrected loop guards empty arrays and its regression passes. Bash syntax
checks pass. A separate two-set check with both optional snapshots absent
passes the existing tracked-artifact/compiler-hash path; see
`target/verify/m5b-batch-snapshot-absent.log`. The card process now names the
batch command and its retained checks.

Native process topology, compliance throughput and the remaining repository
group costs still need profiling. Preserve the last full reference failure;
this focused tooling increment does not close that gate or publish the schema.

### Native process-reuse experiment

The next experiment keeps the canonical test inventory and groups bounded
sets of test names within each immutable binary. The current runner creates
one process per test. Its prior four-worker measurements total 39.14 process
seconds for the 481 engine library tests, implying at least 9.79 s elapsed.
One diagnostic invocation of that same retained binary runs those 481 tests
with four libtest threads in 5.86 s (22.14 user CPU, 0.40 system CPU,
144,202,802,152 instructions). See
`target/verify/m5b-native-library-profile.log`. This single sample selects an
experiment; it does not establish an accepted speedup.

The pinned stable harness rejects `--report-time` and JSON reporting without
nightly-only options. A two-test pipe probe confirms that its ordinary format
flushes `test NAME ... ` before running a test, followed by its result. The
pilot should use bounded groups, serial tests inside each process, and the
existing four-process pool. Keep process startup in the stage total and measure
each test between its start and result markers. Do not divide group time by
test count or remove the two-second limit.

Before enabling that path, test split markers and coalesced output, ignored
tests and should-panic labels, malformed/duplicate/unexpected/missing results,
nonzero exits, per-test stalls and cancellation of process groups. Accept a
group only when its observed selection matches the requested names and its
terminal result agrees with those outcomes. Retain the isolated-process path
for matched comparisons. Verify the exact 1,497-entry canonical fingerprint,
native end-to-end timing and failed-test diagnostics, then compare immutable
single/grouped runs before switching the required gate.

### Native process-reuse result

The runner now groups at most 32 exact names and 16 KiB of name arguments per
process. It uses four processes, runs tests serially within each, and validates
the harness header, ordered start/result markers, final counts and exit status.
It keeps the two-second measurements, adds a 30-second deadline for each test
and for startup/exit, and caps each process's diagnostic output at 4 MiB.
Cancellation terminates process groups, including descendants whose leader has
exited. The isolated mode remains available for diagnostics and comparisons.

All 24 runner tests and all 21 Python test modules pass. The regressions cover
split/coalesced markers, ignored and should-panic tests, missing and duplicate
results, malformed summaries, nonzero exits, per-test deadline resets, output
floods, cancellation and an orphan descendant that ignores SIGTERM. A compiled
four-test Rust fixture also proves that the parser retains panic diagnostics,
reports the failing case, and preserves its passing/ignored siblings. The first
pipe test caught an extra blank line in the simulated summary; the fixture and
parser now match the pinned stable harness. Darwin's orphan-zombie EPERM
response required a cleanup correction; live-process permission failures still
propagate and a lingering output reader fails the group.

Three interleaved comparisons run the same 35 copied native binaries and test
inputs with isolated and grouped execution. All six runs pass 1,492 active
tests, retain five ignored tests, and match the 1,497-name fingerprint
`f62e4694ea7b95c530165a3533e593f784631be5e57722c80f35b228cf80f9fc`.
They each retain 1,492 test measurements plus the native end-to-end measurement,
with no individual limit overrun. Logs and the copied binary manifest live in
`target/verify/native-process-pilot.o1NOc3/`; Python results are in
`target/verify/m5b-native-batch-python.log`.

Median runner wall time falls from 23.23 s to 18.99 s (18.25%). Execution
processes fall from 1,497 to 61, excluding the unchanged 35 inventory probes.
Grouped wall samples are 18.33, 18.99 and 22.57 s; isolated samples are 22.02,
23.23 and 24.26 s. No compiler overlaps these comparisons. The launcher-level
`time` instruction counter excludes its Rust children, so it does not establish
an aggregate instruction reduction. This is a test-runner improvement, with no
runtime, test-selection, schema or cardpack change.

The required runner now defaults to grouping. One grouped sample still exceeds
the 20-second Rust-test group budget before preparation, so the reference gate
remains open. Recheck it with the shared set scan and grouped runner, then use
its remaining stage costs for the closeout throughput work. Shahrazad remains
outside this lane's closeout under the project owner's updated scope.

### Reference recheck and transcript build graph

The grouped-runner reference recheck passes all 32 correctness stages, the
1,497-name selection and the individual timing limits. It takes 161.45 s wall,
including 78.72 s test execution against 120 s. The report is
`target/verify/m5b-native-batch-reference.json`. Group failures remain:
repository 17.46/8 s, Rust checks 40.75/28 s, Rust tests 49.36/20 s,
compliance 12.16/5 s and web 30.20/28 s. This run does not close publication.
Native execution takes 29.53 s within the full run; compliance takes 11.67 s.
The native and transcript preparation stages still take 12.96 and 6.79 s.

Cargo's fingerprint trace identifies `UnitDependencyInfoChanged` for
`vizier-client-core` after the package-only transcript build. That change
invalidates the retained transcript, example harness and server test targets.
A following canonical preparation recompiles those targets in 13.89 s despite
byte-identical outputs. See `target/verify/m5b-post-gate-native-build.log`.

Both transcript entry points now select `--workspace --all-features` while
retaining the single `generate_client_transcript` example target. They share
the native suite's feature graph and existing target directory. The first
aligned example build takes 1.51 s; the following native preparation needs no
compilation. Three alternating preparation/transcript checks take 0.77/0.38,
0.67/0.39 and 0.67/0.36 s. None logs a dirty fingerprint or compilation; the
generated transcript matches its checked fixture in all three cycles. A runner
regression checks both command entry points. Logs use
`target/verify/m5b-unified-*-repeat-*` and
`m5b-transcript-topology-unit.log`. This removes repeated preparation without
adding a cache directory, changing a feature's meaning or dropping a test.

### Compliance policy and path-classification reuse

An eight-worker phase probe passes all 1,086 cases. Thread CPU measurements
attribute 1.65 s to corpus validation, 1.23 s to suite-policy lowering and
3.05 s to observation validation/comparison. These phases overlap adapter
execution; their wall totals must not be added as serial costs. See
`target/verify/m5b-compliance-phases.log`. The first cProfile attempt fails at
worker startup because Python reports another active profiler. A separate
single-worker probe passes, but its overlapping thread call stacks cannot
supply additive phase timings. Retain those diagnostics without using them as
before/after performance evidence.

Suite-policy lowering now retains the parsed input tree after appending its
typed final directives. It renders the same source bytes and checks byte/NFC,
statement, nesting and list limits without parsing that text again. The
typed-bound regressions compare rejection reasons with the parser across the
valid vectors. They also cover added statements, stricter limits, repeated
policy application, intermediate checkpoints and rendered Unicode escapes.

The observation reader caches immutable version-1 fact-path classifications.
The key is the complete path, with at most 4,096 entries and 256 characters per
cached key. Longer valid paths use the uncached parser. The reader still checks
values, limits, duplicate facts, required fields and action outcomes for each
observation. Tests compare cached and uncached classifications with the full
typed reference parser and exercise changed values, missing/duplicate fields,
strict limits and cache eviction. This cache contains no observation values or
case-dependent validation result.

All 75 framework tests pass within their individual limits; the portability
suite passes through both single and batch transports. The focused syntax,
corpus and observation tests pass. Logs use
`target/verify/m5b-{typed-policy-unit,observation-cache-unit,compliance-throughput-framework}.log`.

Three interleaved before/after runs use copied Python packages and the same
release adapter, whose SHA-256 is
`de24793772e269ed35b96247694e65b80cdb201d8ecc8f77d4f19f5c927a3afe`.
All six pass 1,086 cases, with no two-second overrun. The result code and raw
adapter-response hash agree for each case across all six runs, including the
expected rejections. Median wall time falls from 9.38 to 7.58 s (19.19%).
The Python process's retired instructions fall from 30,377,749,782 to
20,807,985,544 (31.50%); these counters exclude its unchanged Rust children.
Median process RSS falls from 135,843,840 to 89,260,032 bytes. The after runs
classify about 26,000 paths and reuse about 126,000 classifications apiece.
Logs, case reports and response hashes use `target/verify/m5b-compliance-{before,after}-*`.

This improves compliance throughput without changing the grammar, adapter,
suite inventory, observations or persistence checks. The five-second reference
group remains open; further profiling and the final full gate remain required.

### Bounded decoded-membership cache

The importer now keeps one decoded selection under `target/card-sets`, capped
at 16 MiB. Its key includes the verified compressed snapshot SHA-256, the
complete `card_set.py`, `card_support.py` and cache implementation bytes, and
the sorted requested set codes. Each hit still hashes the complete snapshot
and checks current collection, support and original-printing provenance.
The entry contains complete selected rows and original-set lists, not a saved
validation result. Atomic replacement bounds normal storage to one selection;
damaged, stale, oversized and unwritable caches use the fresh reader.

`--snapshot-cache fresh` bypasses reuse. `--snapshot-cache checked` compares
a decoded hit with the complete scan and fails on disagreement. The checksum
detects accidental local corruption; this disposable build input cache is not
an attestation against a hostile local toolchain. Eight tests cover the key,
typed equality and mutable-result isolation, corruption, bounded storage,
write failure, pin enforcement and support drift on hits. The complete pinned
ARN/ATQ checked-mode comparison passes in 10.82 s.

Three interleaved fresh/cached comparisons pass on unchanged snapshot and
support inputs. Median wall time falls from 11.09 to 0.45 s (95.94%); retired
instructions fall from 62,437,997,924 to 2,997,334,402 (95.20%). Median RSS
falls from 43,032,576 to 25,640,960 bytes. No compiler overlaps these runs.
The 967,890-byte entry contains both requested sets. The reader fingerprint
is `7077e7f4ea9200312fd92a5dc549988d8c962172159416f467c8056ff55e15ce`;
the snapshot retains SHA-256
`7f2ad93d97095bb0fc54d6aa3de617e20613e295a11558b9115156299c27706b`.
Logs use `target/verify/m5b-membership-cache-*`.

The complete set checker passes in 17.22 s, including both fresh compiler
audits and publication checks; see `m5b-cached-card-sets.log`. This is one
whole-stage observation, not a paired stage-level speedup. The full reference
budgets remain open. The card process now requires checked-mode validation
after changing the reader or cache and documents the fresh diagnostic path.

### Capacity recheck

The coordinated tuple passes the release 10,000-definition capacity check.
Preparation takes 42.52 s, followed by 2.43 s test execution. The fixture has
11,500 abilities, 13,500 programs and a 7,386,096-byte artifact. Its stage
times are compile 302 ms, link 545 ms, validation 132 ms, evidence 137 ms,
encode 211 ms, decode 334 ms and lookup 18 ms. Process RSS ends at
207,864 KiB; this compiler measurement does not represent live-match heap.
The artifact hash is
`d90a6a40a76448a0b26379133d484f3ce8a36f6663f1b3da2c4bf12bae508709`.
The log is `target/verify/m5b-capacity-closeout.log`. This closes capacity for
the current tuple, subject to any further content or runtime audit changes.

### Concurrent cancellation reaping

The first full Python self-check after the cache edit exposes an intermittent
Darwin `EPERM` during concurrent native-test cancellation. Python's `poll()`
returns `None` when another cleanup thread holds its waitpid lock, including
while that thread reaps an exited process. The runner now waits up to 100 ms
for that reap after a permission error. It propagates the original permission
failure if the leader remains live. Group termination and output-reader checks
remain unchanged.

Two regressions cover the contended-reap result and unsuppressed live-process
failure. All 26 runner tests, eight cache tests and 22 Python test modules
pass. The initial failure remains in `m5b-membership-cache-python.log`; the
corrected run is `m5b-membership-cache-python-fixed.log`. This correction
changes cancellation handling only, not test selection or timing budgets.

### Complete formatting inventory in four groups

The serial formatting probe takes 6.63 s. Cargo's verbose output shows one
formatter process over 41 roots, not one process per crate. The first parallel
pilot uses one process per root and takes 5.33 s with 9.52 user CPU seconds;
reject that topology because startup erodes the wall-time gain and adds work.

The selected topology partitions the same roots into four edition-homogeneous
groups, balancing approximate source bytes. Cargo metadata includes local path
dependencies outside the workspace as well as libraries, binaries, build
scripts, examples, tests and benches. Rustfmt retains module recursion and
configuration handling. The observed target/edition set equals all 41 entries
from `cargo fmt --all --verbose`; the checker adds no source filter or cache.

Three interleaved serial/grouped comparisons use unchanged source and the
pinned formatter. Median wall time falls from 6.45 to 3.53 s (45.27%). Median
user CPU rises from 5.98 to 6.40 s and system CPU from 0.30 to 0.64 s. This
trades bounded process overhead for lower developer wait. Launcher instruction
counters exclude formatter children and do not establish instruction savings.
Logs use `target/verify/m5b-format-*`. The required formatting stage now uses
this checker; five unit tests cover inventory, edition grouping, duplicate
roots and real nested-module rejection without modifying input. The verifier
regression retains its repository-check classification and timing ownership.

### Terminal replay deduplication experiment

The compliance adapter checks replay in the suite's terminal `assert_replay`
directive, then repeats the same replay before returning. For a fixture with
no preexisting event batches, both checks have the same initial state and
committed stream. Remove the final duplicate only when the last input action
is that explicit, successful directive and the fixture began without batches.
Keep the fallback for directive-free inputs, intermediate replay, later
checkpoints/actions and preexisting histories. Failed directives must still
return their error. Do not infer replay coverage from checkpoint restoration;
an optimized production snapshot restore may stop replaying history.

Compare the complete corpus's raw observations and result codes, including
negative cases, through immutable before/after adapters. Preserve the terminal
checkpoint, explicit replay and action outcome list. Measure the adapters
separately from compilation and retain this experiment only after correctness
and measured work reduction pass.

### Terminal replay result

The adapter now omits that duplicate final replay and its unused initial-state
clone under the reviewed fresh-fixture/terminal-directive condition. Two native
regressions cover the shortcut, fallback combinations, preexisting histories,
unchanged state/action outcomes and rejected directives. Edited-target checking
takes 24.20 s, workspace Clippy 5.75 s, the release adapter build 27.46 s and
canonical native preparation 11.25 s. Both native tests pass in 0.28 s; the
selection adds exactly those two tests, removes none and totals 1,499 entries.
All 75 framework tests and both seven-case portability transports pass.

Three interleaved comparisons run one immutable adapter process over the same
1,086 prepared batch frames. The suite still supplies its final checkpoint
and explicit replay. All six output streams are byte-identical, including
result codes, diagnostics, action outcomes and full observations; validating
the common stream against the corpus passes all 1,086 cases. The direct
adapter process's median wall time falls from 16.72 to 16.13 s (3.53%) and
retired instructions from 77,141,603,522 to 73,525,423,579 (4.69%). Median RSS
is 47,566,848 before and 47,718,400 bytes after. No compiler overlaps the runs.

Keep this test-driver deduplication for its measured reduction in repeated
verification work. It is not a production runtime optimization or a claim to
meet the five-percent runtime acceptance threshold. Engine execution, snapshot
restoration, cardpack schemas and the affected runtime rows remain unchanged.
The single-process comparison does not establish the eight-worker compliance
group budget; the full gate still owns that measurement.

The before/after adapter hashes are
`de24793772e269ed35b96247694e65b80cdb201d8ecc8f77d4f19f5c927a3afe`
and `891b4bfc6193f68b3716fde45571d69e484c38ce4485cb9f010326abd51922eb`.
The prepared input hash is
`dd9bdbb0b4b30b6b29d972b6fce6d8971dfcd9cb0708c470f493aa1d40361b3f`;
the common output hash is
`fafc15b0e30f4e7eab2c8ae9ff91ca9ff133bb957f0cc3c3030cf3cedf2df2f9`.
Logs use `target/verify/m5b-terminal-replay-*`. The first diagnostic frame
file omitted the protocol hello and failed before running cases; only the
corrected framed runs supply the measurements above.

### Full reference result after throughput changes

The run at `4c63de178` passes all 32 correctness stages in 103.4148 s, with
54.3447 s of test execution. It passes the 120-second limit, individual test
limits and both end-to-end limits. It checks 1,499 native selection entries
(1,494 active and five ignored), all 1,086 compliance cases and the browser,
WASM and release performance stages. No worktree edit overlaps the run.

Four group budgets still fail: repository 15.43/8 s, Rust checks 29.95/28 s,
Rust tests 21.33/20 s and compliance 7.07/5 s. Web passes. Keep publication
open; correctness and the total test limit do not waive these group limits.
The report and log are `target/verify/m5b-throughput-closeout-reference.*`.
This whole-run observation is not a controlled speedup comparison with older
full runs. The paired experiments above isolate their respective changes.

### Count compliance declarations without counting prose

The eight-card admission report records test titles renamed to avoid false
architecture failures. The census used a regular expression over complete
fixture text, so comments and quoted titles could introduce fake operations.
It also counted nested choice operands as top-level actions.

The census now uses the production syntax tree. It counts declaration heads
and direct children of action blocks, including inline actions and labels.
Quoted strings and comments cannot add operations; malformed syntax fails
closed. Two regressions cover those cases. All 30 architecture tests pass,
and the refreshed architecture check passes without added allowances.

The same 1,086 input/check pairs contain 178 local declaration kinds, down
from the former counter's 288. The 110 removed keys were not declarations.
The inline full-clause count remains 39, prefix count 93 and full-clause
constant count 21. Retain this corrected baseline with the coordinated
publication. Logs use `target/verify/m5b-census-prose-*`. This correctness
fix follows the full reference run above and needs subsequent verification.
