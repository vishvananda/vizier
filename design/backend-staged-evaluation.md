# Staged evaluation work record

Status: active

Updated: 2026-09-07

The essential-consistency scope of item 1 in
[backend consolidation](backend-consolidation.md) is complete. The owner
approved mainline sync with the aggregate timing failure parked below.

Live resolution retains draw replacements, chosen discards,
source choices, damage-order choices and interpreter work slices across
checkpoint restore. Spells and abilities share the evaluated request runner.
Their information references follow the old incarnation across staged zone
changes, including a resolving spell leaving the stack.
A surviving chooser keeps source choices, partial discard selections and
pre-draw library-selection answers across another player's departure. Post-draw
discard placement also resumes. The [request-departure increment](#retain-answers-across-request-refresh)
extends the [target/departure audit](#target-boundaries-and-source-choice-departure).
Typed damage requests now retain actual result facts through subsequent
choices; see [linked damage results](#persist-damage-requests-and-result-facts).
Explicit [simultaneous damage batches](#persist-simultaneous-damage-batches)
retain all recipients through work slices and prevention choices.
The [target-group audit](#filter-target-groups-independently) now preserves legal
members independently, including an empty group alongside a surviving group.
Essential continuation consistency and all individual correctness stages are
verified. The owner approved mainline sync after the combined publication run
hit its 120-second test-only deadline. See the final verification record below.
Keep that failed timing result and the existing limits; this approval does not
establish a passing combined gate.

Draw/skip chains and library-selection composition now pass (see below).
Per the owner's 2026-09-07 scope decision, departed non-payment chooser handoff
and the remaining multiplayer matrix are parked in the
[multiplayer handoff](early-expansions/multiplayer-continuations.md). This sync
does not include deployment or the parent's lifecycle/reference optimization.

The earlier sections record the baseline and foundation increments.
The [e2 integration](#integrate-the-e2-mainline) records the current source base
and supersedes the earlier requirement to create a cohort before publication.

## Reproduced defect

I added two local engine regressions under
`game::combat_tests::library_of_leng::draw_composition`. Both construct and
verify a synthetic catalog before creating the game. One appends a life-change
proposal after the draw action; the other also computes the type mask with
`CheckedAdd`. They use the production command and reducer path.

The first baseline regression receives the discard-placement choice, then
finishes at 20 life instead of 23. The second receives no replacement choice.
I retained these red tests and their fixture helpers for command integration.
The live draft passes their original expectations.

The baseline executable is `target/verify/backend-draw-composition-red`, SHA-256
`9a98abf788535e9a9ad4643d9c06f586b8393bf43f376e77a9168820a31bfab9`.
Its failure log is `target/verify/backend-draw-composition-red.log`.

## Shared evaluator traversal

I replaced recursive evaluation with a cursor that retains branch paths, loop
values and positions, registers, captures and invalid-register tracking. Both
draining evaluation and the pause tests call this traversal and the same leaf
operation dispatcher. Simultaneous and move-then blocks retain their partial
effects inside the cursor until the group finishes.

A work slice checks the next operation's existing semantic price before
advancing its instruction position. Insufficient slices report the required
work without skipping that instruction. Program-budget exhaustion remains a
fault; the failed cursor refuses further execution. Straight-line programs
keep their root position inline and allocate no control-flow frame.

I added seven evaluator tests. They cover both branches, multiple loop items,
computed draw masks, later queries against changed host state, early return,
zero-work retries, failure poisoning and pauses inside both effect groups.
Across the tested slice budgets, the complete typed cursor and effects equal
the draining result, including remaining semantic work. These tests clone
owned cursors; they do not claim checkpoint-codec coverage.

## Verification and measurements

Full-workspace, all-target, all-feature Clippy passes with warnings denied.
Preparation for the final native executable takes 86 seconds. All 71 evaluator
tests pass in 0.03 seconds of harness time.

The full engine-library diagnostic runs all 623 tests: 621 pass and the two
draw-composition regressions fail as above, with none ignored or filtered.
Execution takes 26.99 seconds of harness time, 27.02 seconds of process wall
time and 261,983,902,977 retired instructions. Maximum RSS is 51,015,680 bytes;
this process measurement does not replace retained-match heap acceptance.

The final executable is `target/verify/backend-evaluator-inline`, SHA-256
`f94d9fe009da4dd462559ec084fac95f551b0400a1ace58b7004350b0a2f9b5d`.
Logs use `target/verify/backend-evaluator-inline-{build,clippy,tests,native}.log`.
The required-test manifest adds the seven passing evaluator tests, preserves
the prior inventory, and records 1,716 selected tests for this increment.
At that increment, the two uncommitted engine regressions prevented
whole-worktree acceptance.

I compared 64 unchanged evaluator tests in five interleaved direct-process
runs before and after keeping the root position inline. Both binaries pass.
Median retired instructions are 47,216,771 before and 47,136,236 after, a
0.17% difference within this short harness's variation. The first pair costs
about 73.7 million instructions; subsequent pairs range from 46.1 to 47.8
million. This experiment supports no production throughput claim. The earlier
frame-allocating executable is `target/verify/backend-evaluator-slices`, SHA-256
`f879d39f01d53069960f64b384bed02750e843da8a98a9698b9021e1fd913f50`;
the comparison logs use `backend-evaluator-root-{before,after}-{1..5}.log`.

## Typed cursor boundary

I moved the evaluator's owned registers, branch and loop frames, captures,
work balance and partial effect groups into the shared state model. Execution,
canonical hashing and the private Protobuf adapter use those same types.
Draw and zone-move proposals have one typed owner across group assembly and
resolution planning.

The decoder bounds bytes, registers, frames and collections. It rejects
unknown value and branch tags, duplicate keys, invalid parameter types,
impossible parent/child instruction positions and excess work balances.
Program-aware validation uses the caller's cached verification report; the
slice tests validate their live cursors after each pause. The initial standalone
codec did not bind the cursor to its pinned program and flow; the live command
increment below adds that owner binding.

Seven new wire tests cover the value variants and duration kinds, sparse
registers, captures, invalid-value markers, partial groups and their proposals,
malformed records and hash sensitivity. They round-trip owned records through
the binary adapter and compare the complete typed result, canonical hash and
re-encoded bytes. The group fixtures construct cursor records; they do not
prove live command checkpoint/resume behavior.

All 141 wire tests pass in 2.57 s harness time, 2.62 s process wall time and
21,914,900,723 retired instructions. The immutable wire binary is
`target/verify/backend-evaluation-codec-wire-final`, SHA-256
`db0caa4bf5cd86812dce3d2a3342399c67b4fd8c8e893fd2013afee2d70b5e9d`.
All 71 evaluator tests pass. The full engine diagnostic still reports 621
passes and the same two draw-composition failures, with no ignored or filtered
tests: 26.55 s harness time, 26.62 s process wall time and 262,963,839,465
retired instructions. Its immutable binary is
`target/verify/backend-evaluation-codec-native`, SHA-256
`f11f4f50a5a570fcbc6c57b38083546d6c8663b13b9d22cf3bb6adf7bc9cc2e2`.
These diagnostic samples support no throughput claim.

Full-workspace, all-target, all-feature Clippy passes with warnings denied.
Formatting and the architecture ratchet pass. Initial test preparation takes
4m 37s; the final build after wire-test additions takes 1m 04s. Build time
remains separate from test execution. Logs use
`target/verify/backend-evaluation-codec-*`. The test manifest adds the seven
passing wire tests, preserves the prior inventory and selects 1,723 tests.
That worktree also contained the two uncommitted red engine tests.

That codec increment added standalone private adapters without changing a
published version or deployment.

## Live draw-resolution draft

I replaced `draw_observation`'s literal decoder with the shared evaluator's
typed output. The command runner retains the program identity and evaluator
cursor in the existing revision-fenced in-flight record. Checkpoint admission
checks the resolving ability's program, active flow, instruction positions,
work balance and admitted decision stage. I reuse the cached verification
report instead of verifying the program on resume.

Between effects, I stage the ordered prefix through the production reducer
and query the resulting state. I retain the evaluated recipient and exact
drawn successor, reveal that card, and pause for its discard replacement.
The resolution-pause transaction keeps state-based actions and priority outside
the unfinished resolution. On an answer, I apply the discard prefix before
resuming the same registers and instruction frames. The query guard restores
both state and cursor after errors and unwinding.

The two-player loop test exposed an ownership error in the draft: I attached
the next decision to the answering actor instead of the original command's
idempotency record. I fixed the resume path to retain the originating command
metadata. Test drivers also reuse that command ID, as the existing resume
protocol requires. Both players can now answer successive choices across
record restore, and the final state replays through the production reducer.

Five engine regressions pass. They cover the original following-action and
computed-mask defects in checked and production modes, record restore and
exact retries, later queries over preceding effects, malformed program cursors
with recomputed hashes, and a two-player loop. The loop asserts the evaluated
recipient and the complete reveal list for both viewers, including a different
card retained in hand.

Three wire regressions pass through actual command-created checkpoints. They
compare complete records and encoded bytes, reject missing or corrupt cursor
fields, and restore a state-based work yield after the evaluated program ends.
Retries during that yield and after completion preserve checkpoint bytes.
This last test covers the existing state-based scheduler, not an interpreter
slice inside unfinished IR; that remains open below.

The native executable is `target/verify/backend-live-evaluation-native-verified`,
SHA-256 `12c473e1be967358406fc374a2521c00f8b2ff930e272fb7923812b3b35e49e3`.
Its five new tests pass in 0.51 s harness time, 0.53 s process wall time and
1,765,165,321 retired instructions. The wire executable is
`target/verify/backend-live-evaluation-wire-verified`, SHA-256
`58aafc3be37190c6449564da80e32401ff80b6ace1464341048b47b5afa56c96`.
Its three new tests pass in 0.53 s harness time, 0.54 s process wall time and
1,906,375,749 retired instructions. Final source preparation takes 54.97 s,
separate from test execution.

The full engine-library run passes 626 tests in 46.39 s harness time, 46.41 s
process wall time and 262,221,157,137 retired instructions; maximum RSS is
55,001,088 bytes and peak footprint is 30,400,512 bytes. The full wire run passes
144 tests in 4.60 s harness time, 4.63 s process wall time and 23,618,255,429
retired instructions; maximum RSS is 46,137,344 bytes and peak footprint is
25,153,536 bytes. Neither run ignores or filters tests. These diagnostic
samples support no throughput or retained-match heap claim. Logs use
`target/verify/backend-live-evaluation-*`.

Full-workspace, all-target, all-feature Clippy passes with warnings denied in
25.79 s. Formatting checks 41 roots, and the architecture ratchet passes after
pruning the removed decoder. I refreshed the test inventory to 1,731 selected
tests: eight additions and no removals.

The prepared workspace run passes 1,726 tests, preserves five existing ignored
tests and reports no correctness failures with three batched workers. One
unchanged child-departure test takes 2.0014 s against its 2 s individual limit:
`departed_child_number_chooser_is_replaced_without_changing_effect_controller`.
I retain that overrun in `backend-live-evaluation-workspace-timings.jsonl`.

Three interleaved direct runs of that case pass before and after the change.
Median retired instructions are 7,303,805,006 before and 7,293,499,874 after;
median wall times are 1.42 s and 1.37 s. One baseline sample takes 2.16 s.
I used the prior `backend-evaluation-codec-native` artifact identified above
and the current immutable native executable. These samples show comparable
instruction cost with variable elapsed time; they do not erase the batched
overrun or close the reference-throughput work. Logs use
`backend-live-evaluation-slowcase-{before,after}-{1..3}.log`.

## Remaining command and persistence work

I audited literal operand reads outside the evaluator and found four helpers
in three runtime modules: `draw_observation`, `chosen_discard` and
`chosen_source_prevention`. The prevention handler also reconstructs filter
and gain-life operands from constants before selecting its own resolution
finish. Keep it in the continuation-composition audit.

The architecture policy first recorded these four existing helpers under
`runtime_literal_decoders`. The new check rejects added locations or constant
kinds, including a same-count replacement; removing a helper reduces the
count. The live draft removes `draw_observation::constant` and prunes its
baseline entry, leaving three helpers in the two adjacent modules. The only
production evaluator exception is `evaluator_constant.rs`.
This check covers constant-payload match arms. It does not prove that other
raw-IR dispatch is composable. Continue the presence-check and staged-finish
review below, and preserve the separate effect-sequence inventory and inline
full-clause compiler ratchet.

Before registration, the new ratchet rejects those four sites. After the
reviewed baseline addition, its check and 33 architecture tests pass. The full
repository self-test run passes 25 Python modules in 21.16 s wall time; this
diagnostic does not meet the parent plan's reference-budget acceptance. Logs
use `target/verify/backend-literal-*`.

The engine now uses a live continuation for observed draws and still drains
other programs. Finish these steps before publishing the systemic change:

1. Finish pending evaluated requests beyond draws. The draw continuation now
   retains its typed recipient, count and observation across library-selection,
   outside-card and optional-skip decisions. Keep the replacement planners and
   choice validators shared. `plan_evaluated_chunk` still faults on a
   damage-order choice; extend the typed request contract without rerunning
   prior instructions. Review grouped and conditional effect requests before
   claiming general pre-effect suspension.
2. Integrate deterministic interpreter slices with the live work scheduler.
   Production uses `UntilEffect`; `Mode::Slice` remains test-only. Preserve
   registers and partially assembled groups across binary checkpoints and
   retries inside unfinished IR. Audit target/fizzle handling and historical
   resolving references before exposing additional committed boundaries.
3. Complete the adjacent-decoder review. `chosen_discard::instruction`
   also rebinds the controller, reads literal draw/discard counts and returns
   through its own staged finish. The optional-choice handlers need separate
   review: some evaluate the full program after an action-presence check.
4. Preserve Sindbad, Leng, Jalum Tome and Bazaar cases, then run the full
   publication and runtime gates. Profile the new runner's state clones and
   repeated reducer staging before selecting an optimization. Coordinate the
   codec/IR versions with a new retained-host cohort; the current cohort's
   four slots are occupied.

The private in-flight field is an unpublished schema draft. I have not bumped
artifact versions, pushed this draft or deployed it. The parent plan's
lifecycle profiling and four reference-throughput obligations remain open.

## Pre-draw replacement continuation

I moved `DrawInstruction` and `DrawObservation` to the shared typed state model
and added an optional pending request to `ProgramEvaluation`. The evaluator
cursor points past that request. Resume reuses its operands and the existing
replacement planners, then returns to the remaining IR. The private Protobuf
codec and canonical cursor hash include the pending request. Absent requests
preserve the preceding draft's hash encoding.

A second replacement choice for the same request retains the first answer and
advances the decision revision without committing replacement events. Once the
request completes, the runner clears its answers before the next instruction
or post-draw discard decision. The original command keeps idempotency ownership
across those boundaries. I removed the superseded observation conversion from
the general runner; observed and ordinary draws share the typed request path.

The new command-created wire fixtures cover library selection followed by
discard replacement and library selection followed by an outside-card choice.
They restore binary checkpoints and retry answers at both boundaries, compare
checked and production events, and assert one earlier and one later life
change. They also check the revealed identity and ensure that the outside-card
substitution neither draws nor reveals that card. Setup uses normal activation,
variable-cost payment and spell resolution; it does not install private
replacement state.

Three engine regressions cover successive optional-skip decisions within a
two-card request, a following observed draw and the remaining life change.
They compare checked execution with a restored production engine and reject
malformed pending requests with recomputed cursor hashes. The all-skipped case
covers an event-free request followed by another draw decision. Review exposed
that the draft retained completed answers at this boundary; I made the runner
track request completion and clear those answers even without committed events.
A lower-codec test
rejects missing recipients, nonpositive counts and malformed observation tags
or masks.

The final native executable is
`target/verify/backend-evaluated-draw-replacements-native-verified`, SHA-256
`5470a75664899ba55160ffc68abfa4ec83662d1809f157b5f0bef87e28f4bda9`.
All eight draw-composition regressions pass in 1.82 s harness time, 1.83 s
process wall time and 5,578,881,738 retired instructions. The full engine run
passes 629 tests with none ignored or filtered. It takes 151.79 s harness time,
151.82 s process wall time and 266,029,749,050 retired instructions; maximum
RSS is 45,809,664 bytes and peak footprint is 21,303,296 bytes.

That serial diagnostic exceeds the 120-second test budget. I retain the
overrun and did not repeat broad execution or claim a local timing-gate pass.
Other worktrees had active release builds during this run. Their presence does
not waive the limit or prove the cause of the elapsed-time increase.

The final wire executable is
`target/verify/backend-evaluated-draw-replacements-wire-verified`, SHA-256
`7f4209759d61970def99b4e432e525e577a5f6ef16c44cf6f13c1a520f16aa45`.
Its 13 evaluation-focused tests pass in 2.50 s harness time, 2.52 s process wall
time and 9,458,870,233 retired instructions. The full wire run passes 147 tests
with none ignored or filtered in 16.56 s harness time, 16.59 s process wall
time and 31,166,504,817 retired instructions; maximum RSS is 44,830,720 bytes
and peak footprint is 23,932,928 bytes. These process measurements do not
measure retained match heap.

Three interleaved before/after samples run the five preceding draw regressions
with the same inputs, excluding the new `skip` module. I used the preceding
`backend-live-evaluation-native-verified` artifact identified above. All six
samples pass. Median retired instructions are 1,757,411,454 before and
1,756,983,417 after; median process wall times are 0.33 s and 0.32 s. The
instruction difference is below 0.03%, so I claim no throughput improvement.
Logs use `backend-evaluated-draw-replacements-common-{before,after}-{1..3}.log`.

Full-workspace, all-target, all-feature Clippy passes with warnings denied in
19.77 s. Formatting checks 41 roots, and the architecture ratchet passes with
its three registered adjacent literal decoders unchanged. The final source
build takes 1m 14s; preparing the 35-binary manifest afterward takes 1.33 s.
The test inventory contains 1,737 entries, six additions and no removals.
I prepared but did not execute the full workspace manifest after the serial
overrun. Logs and that manifest use `target/verify/backend-evaluated-draw-replacements-*`.

Interpreter work slices, damage-order requests and the adjacent literal
decoders remain open. The private schema still needs its coordinated version
and retained-host boundary before publication. Keep the full workspace,
publication and runtime gates pending; the engine and wire diagnostic passes
do not close those gates or the parent plan's throughput work.

## Live instruction-budget slices

The live draw evaluator now yields through the existing `BoundaryWork`
scheduler. It retains the verified program cursor, typed registers, partial
groups, loop positions and private reducer state. Resuming work appends to the
same event transaction; the engine grants no priority or state-based-action
boundary between instructions. Completion rejoins the shared state-based and
subgame-return scheduler.

Each slice adds deterministic instruction credit. An instruction larger than
one slice waits until enough credit accumulates. The restore validator checks
the program position, next instruction price, remaining verified work and the
equation `credit + completed work = slice budget * slices`. It also checks the
flow, resolving object, checksum and original command fence. A yield before
the first event has no parent event. Other boundary stages still require one.
In the evaluation stage, `completed_iterations` reports charged IR work units;
the state-based stage retains its existing iteration meaning.

I retained the preceding choice revision across work slices. Consecutive
event-free draw choices advance that revision so an exact retry cannot consume
the next answer. Game-core and local-host dispatch validation admit the new
evaluation stage with zero completed work while preserving command identity,
nonzero slice counts and unknown-tag rejection.

Four new tests cover event-free choice lineage, grouped/looped resolution in
production and checked modes, and malformed retained work. The grouped fixture
moves two library cards together, performs an observed draw with a discard
replacement, then queries life after the preceding life change. It restores
each yielded slice and compares the complete events and state against unsliced
execution. The existing state-based-work regression now restores each slice
and asserts that it still reaches a state-based yield. I renamed two host
validation tests to describe their expanded stage coverage; I removed no test
behavior.

### Verification and measurements

The prepared 35-binary workspace run selects 1,741 tests: 1,736 pass and five
existing tests remain ignored. Execution takes 51.10 s under the verification
wrapper's 120-second test-only deadline, with three test workers. No individual
test exceeds two seconds. The slowest existing departure test takes 1.980 s;
the production and checked grouped regressions take 0.945 s and 1.005 s.
This run covers the Rust inventory, not the complete release gate. The
20-second Rust reference group still fails. See
`target/verify/backend-evaluation-work-workspace.json` and its measurements.
Final incremental Clippy overlaps the first 5.40 s of that diagnostic run;
do not treat its wall time as an isolated throughput comparison.

The first grouped test combined both modes at a one-unit slice budget and
took 5.02 s during a Clippy build. I separated the mode assertions and used
two-unit slices for that fixture. It still proves partial groups, credit
accumulation and restore/retry equivalence at each yield. A separate one-unit
fixture checks a yield before the first instruction. I kept the original
timing in `backend-evaluation-work-group-timing.log` and left the two-second
limit unchanged.

The focused native run passes nine draw tests in 1.28 s and retires
7,602,208,544 instructions. Its immutable artifact is
`backend-evaluation-work-native-3`, SHA-256
`f835bc6f2f9853205fedca02ad2b87de843770b8aada8af65ef99cb215e19bb3`.
The final focused checkpoint run passes eight tests in 3.30 s and retires
17,945,551,854 instructions. Its artifact is
`backend-evaluation-work-wire-verified`, SHA-256
`a3ce5a8c4f08a27e3c02d996b7eabb99a6c4c36f0552d3e01ed19e1462095e60`.
Maximum RSS is 18,743,296 and 25,010,176 bytes; peak footprint is 5,697,536 and
8,597,504 bytes. These process measurements do not measure retained match heap.

Three interleaved samples of the five unchanged draw regressions pass on both
the preceding `backend-evaluated-draw-replacements-native-verified` artifact
(SHA-256 `5470a75664899ba55160ffc68abfa4ec83662d1809f157b5f0bef87e28f4bda9`)
and the new native artifact. Median retired instructions rise from
1,760,458,020 to 1,762,365,309, about 0.11%. Median process wall time is 0.31 s
for both. I claim no throughput improvement. The six logs use
`backend-evaluation-work-common-{before,after}-{1..3}.log`.

Full-workspace, all-target, all-feature Clippy passes with warnings denied.
Formatting covers 41 roots, and the architecture ratchet reports no new debt.
All artifacts and logs in this section live under `target/verify/` with the
`backend-evaluation-work-` prefix.

### Remaining scope

These private cursor fields and evaluation stage remain an unpublished schema
draft. I changed no version tuple, published cardpack or deployed service.
Finish damage-order requests, the three registered adjacent literal decoders,
and the resolving-object/LKI audit before the coordinated compatibility and
retained-host boundary. Then profile state cloning and duplicate reducer
staging in the completed path. The full release/runtime gates and the backend
plan's lifecycle and reference-throughput obligations remain open.

## Retain evaluated damage through prevention choices

I routed a live evaluator's single typed damage effect through the shared
damage/prevention pipeline. The existing damage-order stage retains its
proposal and prior selections; the evaluator retains the instruction position
after that proposal. Answering an ordering choice continues prevention and
then the remaining instructions under the original command owner.

I extracted choice outcomes and revision advancement from draw-specific code
so both requests use one implementation. Damage answers can now continue to
draw replacement, discard placement or an instruction-budget yield without
restoring the preceding damage cursor over the new decision. Restore rejects
a missing evaluator for a resolving program in the live cohort. The native
corruption test checks that rejection after recomputing the cursor hash.

Three new checkpoint tests cover computed damage, consecutive prevention
orders and a following observed draw with Library of Leng. The fixture gains
two life before proposing four damage, consumes three one-damage shields,
then gains three life and queries the updated total. The final life total is
48. I compare complete states and event batches against unsliced execution,
restore choices and yielded work, check exact retry bytes, and reject the
wrong player's answer without changing the checkpoint. The checked test
asserts that both the initial command and following discard answer yield.

The wire corruption case removes or corrupts the retained evaluator. The
required-test inventory adds these three cases, removes none, and selects
1,744 tests. The existing nine native draw regressions also pass.

This increment handles a single damage effect in the live draw-program
cohort. Grouped/multi-recipient damage and linked damage results still need
continuation coverage. The three registered adjacent literal decoders and
the resolving-object/LKI audit remain open. I added no schema field or
published artifact here; the preceding cursor schema draft still requires a
coordinated version and retained-host boundary. Keep the full release/runtime
gates, completed-path profiling and parent plan's remaining obligations open.

### Damage increment verification

The prepared full-workspace run reached the 120-second test-only deadline.
The verification wrapper terminated its process group and returned code 124
after 120.09 s, including shutdown. The runner had not emitted its completed
inventory or per-test measurements. Its selection check therefore reports
zero completed selections against 1,744 expected; this is an incomplete run,
not evidence of removed tests. I did not repeat the broad run. Compilation in
another worktree overlapped execution. Full-workspace acceptance and the
unchanged 20-second reference target remain open. See
`target/verify/backend-evaluated-damage-workspace.json` and its log.

Focused verification passes all eleven evaluator checkpoint tests and all
nine native draw tests. The wire executable has SHA-256
`bf614eb9e7ea29d07a090e69cf5fa17bcedb753144e61369e1dc482a175ca1b6`;
the final semicolon-only lint fix produces the same binary. I retained it as
`backend-evaluated-damage-wire-verified`. Its eleven-test process retires
24,603,466,404 instructions in 14.72 s, with maximum RSS 26,812,416 bytes and
peak footprint 10,043,392 bytes. The native artifact,
`backend-evaluated-damage-native-1`, has SHA-256
`10259d58712c010cbbfed1745a37c54495d097d36fa70411ce82edf3cd42369d`.
Its nine-test process retires 7,654,551,146 instructions in 2.18 s, with
maximum RSS 20,320,256 bytes and peak footprint 7,319,552 bytes.

These contention-affected process measurements establish no throughput or
retained-match-heap improvement. The initial three damage tests pass in
2.06 s total and retire 6,331,976,833 instructions; the final eleven-test run
includes the additional authority and explicit-yield assertions. Logs use
`backend-evaluated-damage-{focused-1,wire-focused-2,native-focused-1}.log`.

Full-workspace/all-target/all-feature Clippy passes with warnings denied.
Formatting passes for 41 roots, and the architecture ratchet reports zero
growth with the three adjacent literal decoders retained. Final preparation
takes 48.91 s and emits 35 test binaries. I keep this increment on the draft
feature branch; the timeout prevents full-suite acceptance and no service
deployment accompanies this checkpoint. Evidence paths in this section live
under `target/verify/` with the `backend-evaluated-damage-` prefix.

## Evaluate chosen discard operands and remaining work

I removed the chosen-discard raw-program decoder and its post-draw callback.
The live evaluator now accepts both chosen-discard operations through their
verified capabilities. It evaluates counts and recipients, retains ordered
draw/discard requests, and continues the remaining IR after the answers.
The existing per-card choice interface still selects a discard batch. Its
Library of Leng placement goes through the shared replacement planner.

The request queue replaces the draw-only pending field. Each entry owns a
typed draw or discard instruction; a compound draw/discard action retains
both requests until the draw completes. Completing one request clears its
answers before the next request, including a replaced draw that emits no
events. The cursor retains the original command owner across replies and
instruction-budget yields. Restore checks queued recipients and counts,
the active request's decision stage and the verified program position.

The looped-discard regression found a completed cursor left attached when
discarding without a replacement. The old final-commit cleanup recognized
replacement stages but missed object choices. I added evaluator-owned cursor
cleanup at the shared commit boundary, retaining the cursor for rollback on
commit failure. Both the native batch test and checkpoint loop test now
restore the completed record. This cleanup also covers other completed live
evaluator decisions.

Five new tests cover computed counts, checked work slices, loop recipients
with an empty first hand, a queued discard behind a pre-draw replacement, and
malformed request encodings. The computed fixture draws three cards across
two instructions, chooses three discards, offers the full batch to Library
of Leng, and then executes a life change and a query of the updated total.
Its life total reaches 50. Checkpoint tests compare complete state and event
batches against unsliced execution, restore decisions and work slices, and
check exact retries. The native batch regression also corrupts the request
and recomputes the cursor hash before checking rejection.

The private draft reserves the old `ProgramEvaluation.pending_draw` field 3
and stores typed requests in field 4. I updated its canonical hash and bounded
decoder. This changes the unpublished continuation format; I added no
migration and changed no deployed version tuple. Finish the coordinated
compatibility and retained-host boundary before publication. The two remaining
registered literal decoders belong to chosen-source prevention. Grouped damage,
linked damage results and resolving-object/LKI review also remain open.

### Initial chosen-discard diagnostics

Sixteen focused checkpoint tests pass in 5.41 s, retiring 32,016,733,457
instructions. The immutable wire executable is
`backend-evaluated-discard-wire-3`, SHA-256
`acc9752f4b5c9e463b87fe77388dc1ff5309e5f1d71dc465f4f76949daf7271c`.
Maximum RSS is 26,230,784 bytes and peak footprint is 9,138,176 bytes.
Ten native draw/discard tests pass in 1.27 s, retiring 8,163,780,420
instructions, with maximum RSS 18,874,368 bytes and peak footprint 5,730,304
bytes. Their executable is `backend-evaluated-discard-native-3`, SHA-256
`90135a277f045837e4285cda05a39789b87b8f99b210c306f3358a2468b5d8b7`.
These process measurements do not establish retained-match heap usage.

Three interleaved comparisons run four unchanged draw regressions against
the preceding `backend-evaluated-damage-native-1` artifact, SHA-256
`10259d58712c010cbbfed1745a37c54495d097d36fa70411ce82edf3cd42369d`.
Both artifacts pass. Median retired instructions rise from 1,418,037,738 to
1,493,434,206, about 5.3%. Median wall time changes from 0.30 to 0.26 s; the
instruction increase prevents a throughput-improvement claim. Profile the
new request storage and additional reply validation alongside reducer
restaging before choosing an optimization. The comparison excludes the
native corruption test whose assertions changed. Logs use
`backend-evaluated-discard-common-{before,after}-{1..3}.log`.

The initial loop fixture declared an unused draw capability and failed pack
verification. After fixing the fixture, its completed checkpoint exposed the
cursor-cleanup defect above. I retained both failures in the focused logs.
Full-workspace/all-target/all-feature Clippy passes with warnings denied;
formatting checks 41 roots. The architecture ratchet passes, and its registered
literal-decoder count falls from three to two. The accepted inventory selects
1,749 tests, five additions and no removals. Evidence in this section lives
under `target/verify/` with the `backend-evaluated-discard-` prefix.

### Targeted-player restore and complete verification

The first full run passed the native inventory in 37.03 s but failed two of
1,106 compliance cases: foundation chosen discard and Disrupting Scepter.
The evaluator and verifier accept `Player` or `Target` registers for target
validation; continuation restore accepted only `Target`. I made restore reuse
the evaluator's typed target accessor. I extended the existing compliance
projection test through native restore, binary checkpoint restore and the
answer. It fails before the fix and passes afterward, retaining its private
hand and decision-authority assertions. Both unchanged compliance cases pass
with the final release adapter.

The final prepared Rust/compliance run passes in 37.47/120 s. Its 1,749-test
inventory contains 1,744 passing Rust tests and five existing ignored tests;
all 1,106 compliance cases pass with zero unsupported cases or engine faults.
No individual test exceeds its limit. The unchanged reference budgets remain
open: Rust takes 31.87/20 s and compliance takes 5.60/5 s. I retain the failed
run as `backend-evaluated-discard-acceptance.json`; the corrected report is
`backend-evaluated-discard-acceptance-4.json`. This prepared pair does not
substitute for the full publication gate.

Final all-workspace/all-target/all-feature Clippy passes in 18.19 s with
warnings denied. Formatting passes for 41 roots, and the architecture check
reports zero growth and two remaining literal decoders. Source-edited native
preparation takes 43.97 s; the release adapter build takes 81 s. Neither build
counts toward the test-only deadline. I made no deployed version, main-branch
or service change for this draft increment.

Final immutable artifacts, all under `target/verify/`:

- `backend-evaluated-discard-native-4`: SHA-256
  `2d381805e288da6f1e24327d8ed9f6b2144ac717afbc9b913b2460d433e18701`.
  Ten focused tests pass in 1.45 s with 8,159,316,644 retired instructions,
  19,005,440-byte maximum RSS and 5,779,456-byte peak footprint.
- `backend-evaluated-discard-wire-4`: SHA-256
  `44beb49d4f37adc53d174575a0a40875646d300b3b0620cf8886d276e109a551`.
  Sixteen focused tests pass in 5.43 s with 32,003,226,697 retired instructions,
  26,746,880-byte maximum RSS and 9,674,752-byte peak footprint.
- `backend-evaluated-discard-release-adapter-4`: SHA-256
  `654c7290614e35abc267b971dc14938df728f73a90a87e4157d2b48670973cb6`.

Three interleaved samples of the four unchanged draw tests compare the same
preceding damage artifact with final native artifact 4. Both pass. Median
instructions rise from 1,415,805,417 to 1,491,270,724, about 5.3%; median wall
time rises from 0.23 to 0.24 s. Logs use
`backend-evaluated-discard-common-4-{before,after}-{1..3}.log`. This confirms
the earlier instruction regression. Profile request storage, reply validation
and reducer restaging before choosing the next optimization. The process
footprints above do not measure retained match heap. The backend goal remains
active through the remaining staged-request, lifecycle and reference work.

## Persist evaluated source choices

I replaced the chosen-source handler's constant decoders and resolution finish
with typed pending requests. The evaluator supplies the source filter,
gain-life flag, redirection target and unprevented amount. The request retains
those values across source selection, then resumes the remaining instructions.
I removed the 487-line `chosen_source_prevention` module; Git retains its prior
implementation. The architecture inventory now contains zero registered
runtime literal decoders. Grouped effect dispatch remains separate debt.

Spells and stack abilities share the live runner through a typed resolution
context. I extracted the existing staged-spell planner and final boundary so
the runner can apply intermediate effects without ending resolution. Source
selection still uses the existing prevention constructors and legal-candidate
rules. Typed permanent filters reuse the cardpack's resolved type IDs in draw
and runtime queries too; they no longer render a name for registry lookup.
An unrestricted source filter needs no characteristic derivation.

Four command-created checkpoint tests cover computed operands, later queries,
checked instruction slices and spell resolution. A two-player IR loop creates
a gain-life shield and a reflection shield, then offers a damage-order choice
before the remaining life change and query. The tests compare complete events
and state against unsliced execution, restore binary checkpoints at decisions
and work yields, check exact retry bytes, and assert decision visibility.
The initial computed-operand fixture faults on the preceding implementation.

Checked restore exposed an object-choice handoff error. After an answer, I had
used the decision cursor's updated revision as the resumed command's original
metadata. The private-work validator rejected that ownership mismatch. I made
the shared handoff retain the stored command metadata, covering evaluated
discard and source choices. A separate fixture revision used two identical
shields, which require no ordering choice; the final loop creates distinct
prevention and reflection effects to exercise that boundary.

The private request oneof adds source choice at tag 3. Its typed filter and
instruction variants participate in canonical hashing and bounded decoding.
The codec test round-trips seven values and rejects malformed variants,
invalid masks and negative unprevented amounts. These fields extend the
unpublished continuation draft. I changed no deployed version tuple or service.
Finish the coordinated compatibility and new-cohort boundary before publishing
this format.

Grouped/multi-recipient damage, linked damage results and resolving-object/LKI
review remain open. Review source rebinding between staged effects and target
fizzle behavior before admitting more live boundaries. Then profile request
storage, reply validation and repeated reducer staging. The parent plan's
lifecycle and reference-throughput acceptance also remain open.

### Source-choice verification and measurements

The prepared full-workspace and compliance run passes in 39.18/120 s under
the test-only deadline. The Rust inventory contains 1,754 tests: 1,749 pass
and five retain their existing ignored status. I added five tests and removed
none. All 1,106 compliance cases pass. No individual test exceeds its limit.
The unchanged reference groups still overrun: Rust takes 33.27/20 s and
compliance takes 5.91/5 s. See
`target/verify/backend-evaluated-prevention-acceptance-6.json` and its log and
measurements. This prepared pair does not close the full publication gate.

Full-workspace/all-target/all-feature Clippy passes with warnings denied in
23.88 s. Formatting checks 41 roots; the architecture ratchet passes with
zero growth and zero registered literal decoders. Final native preparation
takes 41.55 s and emits 35 binaries. The release adapter build takes 82 s.
I excluded both builds from the test deadline.

Final immutable artifacts, under `target/verify/`:

- `backend-evaluated-prevention-native-6`: SHA-256
  `5381a798e06eb1e8cf6393ed9214cbb685791133793a38a6d0df7adff4de7c23`.
  Ten focused draw/discard tests pass in 1.50 s with 8,162,157,679 retired
  instructions, 18,812,928-byte maximum RSS and 5,636,096-byte peak footprint.
- `backend-evaluated-prevention-wire-6`: SHA-256
  `b9aa488826809d5b0c749ad6b578c8caedf780fcf37258bbcb48c14dc33760d6`.
  Twenty-one focused tests pass in 7.22 s with 38,049,824,673 retired
  instructions, 27,549,696-byte maximum RSS and 10,424,320-byte peak footprint.
- `backend-evaluated-prevention-release-adapter-6`: SHA-256
  `82203a29ecf60e71a38f7ce00cd9ec849743fdc487110d672b621d8ce6340fe1`.

Three interleaved samples compare four unchanged draw tests against the prior
`backend-evaluated-discard-native-4` artifact identified above. Both binaries
pass. Median retired instructions change from 1,493,454,862 to 1,493,170,732,
less than 0.02%; median wall time is 0.32 s for both. I claim no throughput
improvement or recovery of the preceding 5.3% instruction regression. Logs use
`backend-evaluated-prevention-common-6-{before,after}-{1..3}.log`.
The process footprints do not measure retained-match heap. The feature-branch
increment leaves production artifacts and the backend goal unchanged.

## Preserve resolving information across zone changes

The lifetime audit reproduced two defects. The runner retained a cloned ability
source after staging its departure, and the evaluator kept stale live references
in registers, captures and loop values. Several resume guards also required
the resolving object to remain live on the stack. The initial ability fixture
retained stale references; the spell fixture faulted during execution or failed
private-work restore. See `backend-evaluated-lifetime-baseline-2.log`.

I now load the resolution context from the current staged state. The context
borrows live abilities and spells. For a retired ability, I retain the existing
rebound executing copy without changing its immutable snapshot. A shared query
checks the selected flow's exact resolving incarnation for decision admission,
source/discard candidates and work restore.

After the reducer appends last-known information, I rebind the evaluator's
information references through the existing scoped query. I use the store's
append count to avoid traversing registers after effects that add no snapshot.
The typed visitor covers object values and sets in registers, captures and loop
iterations. Targets and grouped proposals keep their old mutation identities;
an information reference must not retarget an effect to the successor object.
Decision and work admission reject information references absent from the
selected game, including stale live generations and missing snapshots.

Four command-created tests cover production and checked execution for a source
permanent and a resolving spell. Each program gains two life, exiles its source,
deals two damage from the departed source, offers a source choice, then queries
the old object's owner and gains three life. A final query and life change reach
46 life. The tests preserve the exiled successor and prove that converting the
old information reference back to a mutation target cannot move it again.
They compare complete state and events against unsliced execution, restore
binary checkpoints and work slices, and check choice visibility and exact
retries. The damage before the choice exercises source rebinding within one
preparation pass.

A fifth test corrupts a retained work slice with stale live references or an
unknown last-known ID. It keeps the collection and loop item coherent, verifies
the typed program position, recalculates the work hash, and proves that native
admission rejects the invalid identity. The valid slice passes binary restore.
The first diagnostic used the auto-draining submission API and missed the
private slice; I corrected it to use tracked submission.

This increment changes no schema field or deployed artifact. The private
continuation draft still needs its coordinated compatibility and retained-host
boundary. Continue the target/fizzle and departure audit before claiming full
lifetime coverage, then finish ordered multi-recipient damage and retained
linked damage results. The lifecycle measurements, full publication/runtime
gates and unchanged reference budgets remain open.

### Lifetime verification and measurements

The prepared full-workspace and compliance run passes in 62.34/120 s. Its
1,759-test Rust inventory contains 1,754 passes and five existing ignored tests;
I added five tests and removed none. All 1,106 compliance cases pass. No
individual test exceeds its limit. The unchanged reference groups remain open:
Rust takes 53.32/20 s and compliance takes 9.02/5 s. The report is
`target/verify/backend-evaluated-lifetime-acceptance-6.json`, with its log and
measurement sidecar. This prepared pair does not replace the publication gate.

Full-workspace/all-target/all-feature Clippy passes with warnings denied in
39.44 s. Formatting checks 41 roots, and the architecture ratchet reports zero
growth. Final native preparation takes 64 s and emits 35 binaries. The release
adapter build takes 124 s; I exclude both builds from the test-only deadline.

Final immutable artifacts, under `target/verify/`:

- `backend-evaluated-lifetime-native-6`: SHA-256
  `c33705ce7905fd8805a927edb2a4cba891e6424b6f0764f8aaa689d4678c80d9`.
  Ten focused draw/discard tests pass in 1.30 s with 8,159,419,737 retired
  instructions, 18,862,080-byte maximum RSS and 5,787,648-byte peak footprint.
- `backend-evaluated-lifetime-wire-6`: SHA-256
  `c02819e5a929f4601c6242ddfb90fae9d76fd0bf7252a14cb3bbd694016ed5f1`.
  Twenty-six focused tests pass in 7.72 s with 46,538,826,029 retired
  instructions, 26,673,152-byte maximum RSS and 9,420,800-byte peak footprint.
- `backend-evaluated-lifetime-release-adapter-6`: SHA-256
  `ec57cc5ec8c0b3d309818d63c3921c0848ba27aa026bb4dca32c33617e87d3ff`.

I compared four unchanged draw tests in three interleaved samples against
`backend-evaluated-prevention-native-6`, identified above. Both binaries pass.
Median retired instructions change from 1,493,724,084 to 1,493,490,501, less
than 0.02%; median wall time is 0.29 s for both. I claim no throughput
improvement or recovery of the earlier instruction regression. Logs use
`backend-evaluated-lifetime-common-6-{before,after}-{1..3}.log`.
The process footprints do not establish retained-match heap usage. Keep the
goal active through the remaining continuation, lifecycle and throughput work.

## Integrate the e2 mainline

I rebased the ten continuation commits onto main
`95839a727b217de9806543b488336319ed3705a8`, producing
`4372b2e97ab414dcc9d0f6596a6c3edb54725da8` on
`codex/backend-continuations-e2`. I preserved the published
`codex/early-expansions-ir` branch at
`8ef0cd84960232e55d5f753d8c9c8d912cf42cd1`; this integration requires no merge
commit or force push.

Both branches changed the work index and required-test inventory. No source
files overlapped. I compared the resulting blobs with both branch tips and
confirmed that the rebase preserved their unilateral changes. I resolved the
generated test-count and fingerprint conflicts from the union of test names.
The canonical build confirms 1,772 tests, with no inventory additions or
removals after the rebase: SHA-256
`42d7a6b9a145ab6873a01240ba6bb8aaa6e104b1946214c96e7e24bee7e0e829`.

The prepared full Rust/compliance pair passes in 55.42/120 s with two Rust
workers. It runs 1,767 Rust tests with five existing ignores and all 1,106
compliance cases. No individual limit fails; the slowest test takes 1.06/2 s.
The unchanged reference targets remain open: Rust takes 49.48/20 s and
compliance takes 5.94/5 s. I retain the report, log and measurement sidecar as
`target/verify/backend-e2-rebase-acceptance-1.{json,log,jsonl}`.

All-target/all-feature workspace Clippy passes with warnings denied in
37.83 s. Formatting checks 41 roots, and the architecture ratchet reports zero
growth. Service import boundaries and the cohort routing/SQL regression pass,
including persisted e1 retries after creation switches to e2. The architecture
script first rejected my missing `check` subcommand; the corrected invocation
passes. Native preparation takes 67 s and the release adapter build takes
121.55 s, both outside the test-only deadline.

Focused tests pass on immutable binaries under `target/verify/`:

| Artifact | Coverage | SHA-256 |
|---|---|---|
| `backend-e2-rebase-native-1` | 22 autotap tests | `d53b688761624c7204fc8edc8eed33046c4a5e24c9ab9f9d9e5644433ac25126` |
| `backend-e2-rebase-game-core-1` | Two mulligan handoff tests | `7fe06dc1b67151207003c889c4d0b979c0d360664b1ebfb7707d80a4f5f832c0` |
| `backend-e2-rebase-wire-1` | 26 continuation/codec tests | `43819d6460f2cae86f3e6bb1bee83439fefa829bcccfaed7a7d051fb8a9d00ee` |
| `backend-e2-rebase-release-adapter-1` | Full compliance run | `42e0a5d0bb51d0edf341bbdc3371cb76c3eb1004001dfd20b63ffd368bab8045` |

The 26 continuation/codec tests take 7.56 s and 46,540,564,353 retired
instructions, with 27,197,440-byte maximum RSS and 9,936,896-byte peak process
footprint. This integration run establishes correctness, not a throughput
improvement or retained-match heap acceptance.

Main includes the deployed e2 cohort and mulligan handoff, plus damage-aware
autotap for the next backend release. Follow the current cohort inventory
procedure in [backend consolidation](backend-consolidation.md); preserve e1
and the existing e2 executable. I changed no artifact version or deployment in
this integration. Continue the target/fizzle and departure audit, then finish
grouped damage and linked results before the compatibility, publication and
runtime gates. Keep lifecycle profiling and reference throughput work active.

## Target boundaries and source-choice departure

I checked the initial target boundary against CR 608.2b and the separate
departed-chooser requirement in CR 800.4g in the
[Wizards rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020260819.txt).
I moved the duplicated spell/ability all-targets-illegal check into
`AbilityTargetQueries`. Both callers retain their scoped target definitions,
selected modes and source information.

Four command-created regressions cover spells and activated abilities in
production and checked execution. Removing the target before resolution
prevents both life changes and the source-choice prompt. Moving the target
during resolution preserves its old identity across the prompt and binary
restores. The later move cannot affect the exiled successor; the remaining
instructions finish at 50 life. Each test compares complete state and events
against unsliced execution, restores work slices and checks exact retries.

The departure audit reproduced `Rejected(DecisionPending)` in production and
checked mode while another player had a live evaluated source choice. I routed
that concession through the existing staged request runner. The reducer stages
the departure; the runner rebinds information references and recomputes source
candidates. It retains the typed request if a candidate remains and continues
the remaining program if none remains. It does not rerun earlier instructions.

Four three-player regressions retain three battlefield objects in a register
and a capture before a source choice. A different player concedes and removes
one of those objects. Both the register and capture acquire its last-known
reference, which the remaining owner query can still read. With an unrestricted
choice, the surviving player chooses a source from the refreshed candidates
and finishes at 50 life. A creature-only filter loses its last candidate,
creates no prevention effect and finishes at 46. The earlier two-life gain
occurs once in both paths.

These cases compare production with checked execution and an unsliced
reference. They restore before departure, at the refreshed choice and during
each two-unit work slice. They preserve the concession's command identity for
resumed work, compare complete events/state and check stale answers, hidden
choice visibility and exact retries. Work slices expose no partial departure.
The test setup uses normal casts and empty combat declarations; the first
fixture attempts omitted those declarations and did not reach the concession.

This increment covers a surviving source chooser. Finish departures during
draw/discard and damage-order requests, and add the player-choice handoff when
the original chooser departs. Preserve partial answers and replacement history
in those paths. Continue the multi-target-group audit, grouped/multi-recipient
damage and linked damage results before publishing the continuation format.
I changed no schema field, artifact version or deployment. The compatibility,
runtime and reference-throughput gates remain open.

### Target/departure verification and measurements

The prepared full Rust/compliance pair passes in 57.21/120 s with two Rust
workers: 1,775 passes, five existing ignored Rust tests and all 1,106 compliance
cases. I added eight tests and removed none. The 1,780-test inventory has
SHA-256 `0c520070cbdaa05d06590c6e5717087d814589fd6a99037326f1204996354036`.
No individual limit fails; the slowest test takes 1.16/2 s. Rust takes
51.36/20 s and compliance takes 5.85/5 s, so reference throughput remains open.
The report, log and measurement sidecar use
`target/verify/backend-evaluation-target-acceptance-8`.

Full-workspace/all-target/all-feature Clippy passes with warnings denied in
26.16 s. Formatting checks 41 roots and the architecture ratchet reports zero
growth. The final native test-only rebuild takes 11.04 s; the release adapter
build takes 77.03 s. Both precede the test-only deadline.

Immutable artifacts under `target/verify/`:

| Artifact | SHA-256 |
|---|---|
| `backend-evaluation-target-native-8` | `287e7a972e9dac8b8b65a4d735a4509725b7ab415bb325ef99b7b2fb73fad4ab` |
| `backend-evaluation-target-wire-8` | `317beea55e0e99d6fa89338eb7621dfdc5480eaf7dafd6ec22acc1abff98bcfe` |
| `backend-evaluation-target-release-adapter-8` | `2215c8dc4229590f79c1f486bcfe9f005ff70a9e788f15be02dc9fad9340afbd` |

All 34 focused continuation/codec tests pass in 16.04 s with 92,118,042,198
retired instructions, 31,703,040-byte maximum RSS and 14,073,856-byte peak
process footprint. This larger test set includes the eight new regressions.
These process measurements do not establish retained-match heap usage.

Three interleaved samples of four unchanged draw tests compare the new native
binary with `backend-e2-rebase-native-1`, identified above. Both pass. Median
instructions change from 1,495,842,296 to 1,497,264,332, an increase of 0.10%;
both median wall times are 0.31 s. These samples establish no throughput
improvement and do not recover the earlier instruction regression. Logs use
`backend-evaluation-target-common-8-{before,after}-{1..3}.log`. This prepared
pair does not close the full publication/runtime gate or the parent goal.

## Retain answers across request refresh

I reproduced six concession rejections with three-player command histories:
partial multi-card discard, library selection followed by an outside-card
replacement, and post-draw discard placement, each in production and checked
mode. The shared runner now distinguishes completing a request from refreshing
one after departure cleanup. It stages that cleanup without consuming the
request's answers, then prepares the same typed request against the new state.
I removed the source-choice-only concession entry point.

I added a typed transfer of existing answer vectors to `ResolutionDecision`.
Completion clears those answers, including the transition from draw replacement
to post-draw discard placement. Refresh preserves legal partial discards and
reuses the shared discard planner before resuming the interpreter. No new wire
field or runtime text decoder is involved.

The first implementation passed post-draw departure checks but failed checkpoint
restore after an earlier partial answer: the old command still advertised a
suspended choice. I reused the existing concession outcome retirement for the
evaluated path. A retry of that superseded command returns `Cancelled`; the new
concession-owned continuation keeps the selected cards and replacement history.
I kept checkpoint validation unchanged.

The six regressions compare complete state/events with unsliced execution,
restore private binary checkpoints before and after answers and during two-unit
work slices, and check private choices, stale replies and exact retries. The
discard case checks the exact three discarded incarnations and a final computed
life total of 50. The replacement cases preserve the first library answer or the
pending post-draw discard and finish at 24 life. I also strengthened the four
source-departure tests to check the departed object's exact snapshot identity
and owner, alongside the surviving live references.

Continue the departure audit for changed replacement candidates and skip-draw
answer chains, damage-order requests and a departed chooser's player-selection
handoff. Multi-target groups, grouped damage and linked damage results also
remain open. This increment changes no published artifact or schema allocation
and does not authorize deployment of the continuation draft. Keep the runtime,
compatibility/publication and reference-throughput gates open.

### Request-refresh verification

The prepared full Rust/compliance pair passes in 64.05/120 s: 1,781 Rust
passes, five existing ignored tests and 1,106 compliance cases. The six added
tests bring the accepted selection to 1,786 with SHA-256
`1be5f28752baad5ef01339e7055e405ecb4ee0092be2ef5297f2f3d75adc8640`.
The slowest test takes 1.42/2 s. Rust takes 57.63/20 s and compliance 6.42/5 s;
the reference-group obligations remain open. The report and timing sidecar use
`target/verify/backend-request-departure-acceptance-5`.

All-target/all-feature workspace Clippy passes with warnings denied in 25.26 s.
Formatting checks 41 roots and the architecture check passes without debt
growth. Final native preparation takes 47.26 s; release-adapter preparation
takes 87.15 s. Neither build consumes the test-only deadline.

The 40 focused continuation/codec tests pass in 22.04 s with 128,372,693,748
retired instructions, 31,612,928-byte maximum RSS and 14,004,224-byte peak process
footprint. These measurements do not establish retained-match heap usage.

Immutable artifacts under `target/verify/`:

| Artifact | SHA-256 |
|---|---|
| `backend-request-departure-native-5` | `b5f8c2bc6283ea5d613714d1c44272ba05dc87f9fa05004d9630059c6852c420` |
| `backend-request-departure-wire-5` | `37f4d4f4e2698044079f4acaa95071673fa9fb1593bd5878eb16e8393598dd1d` |
| `backend-request-departure-release-adapter-5` | `db8938697b14cac5bdb259c8c32ba033d75c73c32f127f53539c63b655a99d8d` |

Three interleaved samples compare nine unchanged draw-composition tests against
`backend-evaluation-target-native-8`, identified above. Median instructions
change from 7,728,606,549 to 7,727,556,333 (-0.014%); median wall times are
1.33 and 1.34 s. I claim no throughput improvement. The selected namespace
includes the skip-draw tests, so this comparison has nine tests rather than
the four in the preceding report. Logs use
`backend-request-departure-common-5-{before,after}-{1..3}.log`.

## Persist damage requests and result facts

Damage now has an owned request in the staged queue. Its evaluated targets,
amounts and optional result register survive prevention decisions. Validation
requires the request to match the retained proposal and its result register to
remain pending. Finishing prevention replaces that register with typed facts:
total damage, actual damage per recipient and each recipient's pre-damage bound.
The private checkpoint grammar and canonical hash encode these values directly.

The shared evaluator uses completed facts for bounded life gain and conditional
tapping. It emits the existing life-change and tap effects, so the reducer and
effect planners remain authoritative. The older draining paths still use their
registered linked-effect dispatch; this increment does not claim their removal.
I extracted the pre-damage bound query for both paths and fixed damage-answer
routing to preserve a following chosen-discard decision.

Two production/checked regressions retain one actual damage after three shields,
then pause for a draw/discard choice. Later instructions reduce the recipient's
life to zero before applying the saved result and doubling the resulting life.
Both finish at two life; recalculating the bound at the later action would fail.
Two triggered-ability regressions retain a result through the same kinds of
choices: partial prevention taps the source afterward, while full prevention
leaves it untapped. They restore every work slice and decision, compare complete
state/events against unsliced execution and check exact retries.

The codec regression rejects missing targets, oversized requests, out-of-range
result registers, negative damage, duplicate recipients and inconsistent totals.
The existing all-value round trip also covers completed damage facts. Initial
trigger-fixture attempts used unsupported text and invalid IR operands; those
were corrected before acceptance. The work-slice test helper now accepts an
explicit expected command owner instead of assuming actor 102 for every fixture.

This extends the unpublished continuation grammar. Published codec/IR versions
and deployments are unchanged. Finish the coverage list at the top, then run
the coordinated compatibility, retained-host and runtime gates before syncing
the completed boundary to main. The verifier currently limits `Simultaneous`
to zone moves; explicit damage grouping is the next increment, not a property
proved by these single-proposal tests.

### Damage-result verification and measurements

The prepared full Rust/compliance pair passes in 69.23/120 s: 1,786 Rust passes,
five existing ignores and all 1,106 compliance cases. Five tests were added and
none removed. The 1,791-test selection has SHA-256
`9b1064ea2f96f2c3f2dff726cf91cd4363b5c52b26a2ad9aa64bb24cdcf1cc84`.
The slowest test takes 1.79/2 s. Rust takes 62.64/20 s and compliance 6.59/5 s;
the reference-group obligations remain open. The report, log and measurement
sidecar use `target/verify/backend-damage-results-acceptance-8`.

All-target/all-feature workspace Clippy passes with warnings denied. Its final
test-only update takes 4.60 s, following the full source check at 24.59 s.
Formatting checks 41 roots and the architecture ratchet reports no growth.
The final native test rebuild takes 11.30 s; release-adapter preparation takes
104 s. Preparation is outside the test-only deadline.

Immutable artifacts under `target/verify/`:

| Artifact | SHA-256 |
|---|---|
| `backend-damage-results-native-8` | `69e6cd8e9873f8398afc8720c7c04563fb2685d27589e1a34f6da0dc153d13d8` |
| `backend-damage-results-wire-8` | `2fcb9987f0b3e6e6838ece5f2768fe876ff84fe40802b42ed5a30bc0dd993c4e` |
| `backend-damage-results-release-adapter-8` | `d94462db5dd3543000037f3bfc903b9d50cc1cb9ce7808b286ea39df47f680b2` |

All 45 focused continuation/codec tests pass in 25.12 s with 157,099,042,718
retired instructions, 32,956,416-byte maximum RSS and 15,065,088-byte peak process
footprint. These are process measurements, not retained-match heap acceptance.
The log is `backend-damage-results-focused-10.log`.

Three interleaved samples compare nine unchanged draw-composition tests against
`backend-request-departure-native-5`, identified above. Median instructions
change from 7,719,466,552 to 7,720,134,969 (+0.009%); median wall times are 1.16
and 1.13 s. This does not establish a throughput improvement. Logs use
`backend-damage-results-common-8-{before,after}-{1..3}.log`.

## Persist simultaneous damage batches

Simultaneous IR blocks now assemble homogeneous scalar damage or zone-move
proposals, never a mixture. Each collection retains its 1,024-item bound; a
batch declares a nonzero aggregate bound up to `u16::MAX`. Existing semantic
work prices still charge the declared batch bound. The verifier rejects mixed
branches, nested batches, actions and result-bearing proposals inside a batch.
The saved group and codec enforce its domain and bound, and program-aware
admission rejects a damage group in a zone-move program.

Mass-damage lowering selects its creature and player collections before one
explicit batch. Evenly divided target damage uses the same grouping. Both
renderers read that grouping. Six cards' compiled evidence changes: Earthquake,
Hurricane, Fireball, Pestilence, Sandstorm and Ifh-Bíff Efreet. Set and supported
artifacts were regenerated; all set rendering checks pass. No published codec
or IR version changes in this draft, and no host was deployed.

Six new tests cover verification, saved group rejection, exact evaluator work
charges, and production/checked command-created checkpoints. The live case
assembles one creature and two players. Both players order three prevention
effects; none of the recipients takes damage while either choice is pending.
One damage event carries all three recipients. A following draw choice and
computed life change complete after binary restore and exact/stale retries.
Every yielded slice is restored, including a partially assembled batch.

The first full runs exposed two stale test expectations. Pestilence's compiler
assertion now checks the same two recipient loops inside the batch. All 24
characterization rows retain their command and event hashes. Their state hashes
change because the canonical match header includes the regenerated cardpack
identity; the state-hash profile and traversal are unchanged. The reviewed
baseline retains every row and both behavioral hashes.

Two correctness-passing runs exceeded individual restore-test limits. Comparing
the prior verified wire binary with the new production code found no material
instruction growth in those tests. I then changed three integration fixtures'
work budgets from two to four, preserving their assertions and adding explicit
proof of restored work before/after the relevant answers. The evaluator's
fine-grained budget matrix remains unchanged. Across three interleaved samples
of five affected tests, median instructions fall from 43,066,142,130 to
31,043,130,321 (27.9%); median process time falls from 7.08 to 5.09 s. This is
test-cost reduction, not production throughput improvement. Logs use
`backend-simultaneous-damage-slices-{before,after}-{1..3}.log`.

The final prepared pair passes in **96.49/120 s**:
`target/verify/backend-simultaneous-damage-acceptance-8.json`. Rust selects 1,797
tests, adding six and removing none; 1,792 pass and five existing tests remain
ignored. Rust takes 88.10 s and compliance takes 8.39 s. The slowest individual
test takes 1.866/2 s. Selection SHA-256 is
`0c817ed334294ced71bf7cd83115080bd7297f1acdece856e3fe1721da07079f`.
The unchanged 20/5-second reference targets still fail. This prepared pair is
not the full publication or runtime gate.

Full-workspace Clippy, formatting and the zero-growth architecture gate pass.
Final test preparation takes 12.50 s; final Clippy takes 5.96 s. Release
preparation takes 3m 47s with another worktree also compiling. All preparation
remains outside the test-only deadline. The final 14-test focused wire run takes
12.44 s and 75,408,626,395 retired instructions, with 31,891,456-byte maximum RSS
and 14,340,096-byte peak process footprint, not retained-match heap measurements.

Immutable artifacts under `target/verify/`:

| Artifact | SHA-256 |
|---|---|
| `backend-simultaneous-damage-native-4` | `c0baafbe94ec7b12c8a2bc59fafd161206ce33550d92ca38530542e47f615aa4` |
| `backend-simultaneous-damage-wire-8` | `33aeb6d188d7414f1c5d94ddbfedf82b6dd22edee8af621cb7799c6b5c22bc07` |
| `backend-simultaneous-damage-release-adapter-4` | `3e074512cdbc56809d5698de322b7c2f0726943cdd06d3925069a60e69f827e6` |

Read-only e2 inventory on 2026-09-07 finds the one retained executable from
`069f38953ad9d438c9e9ce3a4491ff9dfe58da0f` and zero live matches. Keep that host
for rollback and recheck coverage at publication. Receipts are
`target/verify/backend-e2-{registry,live}-inventory-20260907.*`.
Main remains `95839a727`. The multi-target audit found that the per-group legal
selector returns no query result if any selected target becomes illegal;
the all-groups selector filters correctly. Fix and cover that inconsistency
next, then finish departure chains, chooser handoff and the remaining gates.

## Filter target groups independently

`LegalTargetsInGroup` now filters individual targets, just like `LegalTargets`.
An admitted group with no legal members returns an empty set; a missing group
or wrong ability still fails the query. The shared spell/ability entry check
continues to fizzle a resolution when every selected target is illegal.

Six command-created wire cases cover partial legality, an empty first group
with a surviving second group, and global fizzle in production and checked
modes. Legal target sets persist across a following source choice and work
slices. Final assertions follow each original object's successor, compare full
state and events with unsliced execution, restore every yield and decision, and
check exact retries. Slice budget eight still demonstrably pauses before and
after the source choice; fine-grained evaluator tests remain unchanged.

The initial fixture incorrectly left target parameters unconsumed before the
controller parameter. After correcting that fixture, the unchanged selector
fails the two partial-legality cases and passes global fizzle; see
`target/verify/backend-target-groups-red-2.log`. The shared query fix passes all
six cases and the four existing single-target continuation cases. The final
ten-test run takes 7.09 s harness / 7.11 s process time and 27,039,327,099 retired
instructions. Maximum RSS is 26,087,424 bytes and peak process footprint is
9,662,464 bytes; these are not retained-match heap measurements or a throughput
claim. Receipt: `target/verify/backend-target-groups-focused-4.log`.

Full-workspace Clippy, structure, formatting and zero-growth architecture checks
pass. Final test preparation takes 12.94 s and Clippy takes 7.14 s. The inventory
adds six tests and removes none, selecting 1,803 with SHA-256
`16e17e82972825f22847d4d04e682fdb571ec8970ba6d1720410051822cd6288`.
The immutable `target/verify/backend-target-groups-wire-4` binary has SHA-256
`194a3b42fb2660b0ab3a4eea05fb567ffb318ebde6cdde5399f31204d84e3822`.
This fast increment does not replace the periodic full gate or publication
acceptance. Main remains `95839a727`; departure coverage continues next.

## Retain applied damage prevention across departure

Live damage requests now retain transformed damage, consumed interception
identities, remaining shields and replacement amounts, counter deltas and life
gains. These are typed applied facts, not arbitrary pending events. The shared
prevention simulator resumes from those facts and refreshes only remaining
candidates. Retained source references follow last-known information. Removed
effects and objects cannot receive deferred mutations, and departed recipients
are removed without redirecting their damage to a surviving player.

Six command-created cases cover selected and unselected static sources leaving,
and the damage chooser leaving, in production and checked modes. They preserve
the already-applied reduction, reject stale choices, restore work slices and
decisions, check exact retries, and compare complete state and events with
unsliced execution. Later draw, discard and life instructions still execute.
Two codec cases round-trip every progress lane, check hash sensitivity, and
reject fourteen malformed fact shapes. The first codec fixture used invalid
zero-generation IDs; correcting that fixture completes all eight new cases.

The six live cases pass in 5.88 s process time and 36,465,696,050 retired
instructions. Maximum RSS is 30,101,504 bytes; peak process footprint is
13,234,176 bytes. The two codec cases plus nine unchanged damage-continuation
cases pass in 7.04 s and 41,893,573,400 instructions. These diagnostic samples
are not paired throughput comparisons or retained-match heap measurements.
Receipts use `target/verify/backend-damage-progress-*-6.log`.

The prepared full Rust/compliance pair passes in **68.83/120 s**: Rust takes
62.30 s and compliance 6.53 s, with no correctness or individual-test-limit
failures. The inventory adds eight and removes none, selecting 1,811 tests with
SHA-256 `8b9c0113a99a2f79c010d7c70176168b87af6c9b21167050713b1fd366162c36`.
The unchanged 20/5-second reference targets still fail. This is not the full
publication/runtime gate; see `backend-damage-progress-acceptance-6.json`.

Full-workspace Clippy, structure, formatting and the zero-growth architecture
gate pass. Final cached test preparation takes 0.58 s; release preparation takes
1m 25s, outside the test-only deadline. Immutable artifacts under `target/verify/`:

| Artifact | SHA-256 |
|---|---|
| `backend-damage-progress-native-6` | `715ba13bbc1f9acc734eebbc6a39a9bae2c8e7f5566cccd7f2eb0cb7b6f5ad3c` |
| `backend-damage-progress-wire-6` | `390e9673bb85355bcbe930a2333f5be7541d1231474d53bc1b019bd008f60a29` |
| `backend-damage-progress-release-adapter-6` | `6af2beaff54a1c99d21d437431bbab5f6dc84d80c8a49171dffe0481a1cc1aaf` |

Keep the private codec changes within the pending coordinated boundary. Main
and deployment remain unchanged at this increment. The subsequent owner
scope decision parks chooser handoff rather than making it a publication gate.

## Preserve applied draw replacements and compose allocation

An applied skip now retains its verified rule program and original occurrence
and player. It remains applied when its source leaves; an unselected departed
source is removed from the refreshed choices. Wire admission rejects malformed
applied-rule facts. Later evaluated draws clear prior request answers, and
library selection remains intact across intervening skip decisions.

The composition regression also exposed a two-player allocator defect:
library selection schedules an effect removal before the skip creates an
attack restriction. Predicting the next ID from creation counts ignored that
removal and failed with `IdentityMismatch`. A shared helper now walks explicit
effect removals and insertions in event order using cloned allocator metadata,
including generation reuse. It neither clones effect payloads nor mutates the
live allocator. Implicit zone-expiry effects are outside this helper's contract.

Six production/checked draw cases compare complete state and events with an
unsliced run, restore decisions and work yields, retry exact commands and
replay the complete history. Three corrupt applied-rule shapes are rejected.
The final draw and damage neighbor run passes all twelve cases in 15.01 s,
with 76,931,059,362 retired instructions, 32,063,488-byte maximum RSS and
14,467,072-byte peak process footprint. Four existing native skip cases and
the allocator regression pass in 0.98 s. These diagnostic samples are not
production throughput or retained-match heap measurements.

The fixture audits its command-created, quiescent setup checkpoint once and
uses that validated snapshot for repeated restore checks. Every tested suffix
still goes through normal admission/replay, with a final replay from the
original initial state. The card process now describes this bounded fixture
optimization and the effect-removal/creation allocation check.

All-feature Clippy, formatting and the zero-growth architecture gate pass.
The required inventory adds seven and removes none (1,818 tests). Receipts:
`target/verify/backend-draw-chain-final-{build,wire,native}.log` and
`backend-draw-chain-clippy-1.log`. Compatibility and full publication verification
are recorded separately below.

## Publish the coordinated continuation boundary

The bounded catalog audit checks all fourteen published abilities entering the
live evaluator. None combines that entry with a separately staged resolution
payment, sacrifice, object/number choice, subgame or the audited optional-action
handlers. The new catalog regression guards those combinations. Supporting
them later requires a typed invocation context; this audit does not claim
arbitrary optional-handler composition. The card process records that rule.

Publish IR **91**, continuation contract **1** and state codec **44** together.
The verifier rejects previous IR/continuation versions, and checkpoint admission
rejects codec 43. There is no inferred cursor or automatic checkpoint upcaster.
Retain old executable/cardpack tuples for existing matches. Catalog section 188,
ruleset section 151, manifest section 162, event codec 32, state hash profile 30
and public wire schema 27 remain unchanged: their layouts/tags did not change.

Publication regeneration and the specialized-path characterization pass. All
24 characterization rows retain their command and event hashes; only state
hashes change with the pinned version/header and cardpack identities. The new
catalog check and both old-version rejection checks pass. Required selection
is 1,819 tests, adding one and removing none at this boundary. The first
selection preparation rejected a nonstandard documentation status; restoring
the supported status and recording scheduling separately fixes that error.
Receipts use `target/verify/backend-continuation-{publication-update,
characterization-update,selection-2}.log`.

### Final verification and approved sync

The first publication run stopped on the known-answer hash fixture's stale
codec-43 assertion. The fixture now pins its historical codec-42/43 inputs and
keeps both exact expected hashes unchanged. It separately validates the current
state and compares its complete and incremental hashes. This is not a changed
hash profile or an upcaster.

The second run passes 28 stages, including the 1,819-test Rust inventory,
release compliance, client transcript, WASM ABI and web typecheck. No individual
Rust test exceeds two seconds (maximum 1.817 s). It stops during web unit tests
at **120.08/120 s** of cumulative execution: repository self-tests take 11.46 s,
Rust 90.92 s and compliance 8.80 s. Total wall time is 454.56 s; preparation and
checks account for 334.48 s. Reference-group budgets also overrun. The report is
`target/verify/backend-continuation-publication-reference-2.json`; selection SHA
is `d66d9e8ed4617b5df1bc121c6e0497ab9390162e9c646b2b5e488ec5777b2245`.

The unchanged combined gate was not rerun. A diagnostic completion executes
the four remaining stages: web unit tests (9.14 s), browser tests (8.58 s),
release probe preparation (118.36 s) and the probe (11.44 s). All pass, with no
individual timing-limit failures. This establishes correctness across all 32
stages, not aggregate timing acceptance. See
`target/verify/backend-continuation-remaining-checks.json`.

The release O2 probe passes product budgets: reducer p95/p99 **0.696/0.977 ms**,
legal-action query p95 **0.647 ms**, and replay **22,489 events/s** at the median.
The retained report is `target/verify/backend-continuation-release-profile.json`.
This is a current-build acceptance sample, not a paired optimization claim or
the parent's full capacity/heap closeout.

`scripts/check-game-core-worker.sh` passes native, Node and Wasmtime parity,
durable work-yield restart, semantic-tail cache rebuilding, rollback, lost
acknowledgments, exact retries, open decisions, encrypted archive validation,
archive import and deliberate reproduction divergence. Total wall time is
325.98 s including builds; the shell's instruction and peak-footprint counters
do not measure the child runtimes. Receipt:
`target/verify/backend-continuation-host-parity.log`.

Retained artifacts under `target/verify/`:

| Artifact | SHA-256 |
|---|---|
| `backend-continuation-codec44-core.wasm` | `d9964ab9dbee71bc2966723d256b609ff9db9a43f3bb510ed61aa114cfa786ed` |
| `backend-continuation-codec44-runtime-perf` | `d55933b34b45f97e43143727125cd7c1f1e162d6cab9511ff877947c7d9f5cf0` |

The supported cardpack SHA-256 is
`88eb50dda8fcd18cc6482f47ca6db3aac34c53dc356c0fa530aa8ab504877f8f`.
The owner approved syncing the verified implementation at `129dfc6fa` and these
closeout notes into main, fast-forwarding from `95839a727`. This one-time
approval parks the recorded aggregate timing failure; it changes no test limit
or reference budget. No source changes or unchanged full-gate rerun accompany
the sync. Remaining multiplayer behavior and broader performance follow-ups
stay parked.

No deployment occurred. Preserve the existing e2 host, e1's retained hosts and
the selected Vue release. Reinventory live tuples before a separately
authorized rollout.
