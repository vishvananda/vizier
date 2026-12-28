# Optimistic pipeline cutover

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

Progress: canary compatibility proof composed; checked admission/refresh adapter
implemented, live acceptance pending. Legacy B's g4 candidate is in independent
validation after retained payment-order and lint repairs. A/C retain their
waiting claims. Shared resource accounting is live.

## First cohort

Pin the canary to published engine baseline
`4f10947ec7b0ec0c29f318e4a1f5a36c52eb95d3`. Run two Luna/max editors on Ralph:

- Xira Arien: activated targeted draw using existing typed operations.
- Flash Counter: instant-only counter targeting using existing typed predicates.

The packets share compiler registration and renderer grants. Each retains its
own card identity, source, compile/roundtrip tests and compliance obligations.
The source snapshot digest is
`7f2ad93d97095bb0fc54d6aa3de617e20613e295a11558b9115156299c27706b`.
Neither card had a legacy assignment or claim at selection time. Admission must
repeat that check in a transaction; this observation alone grants no ownership.

Use `reserve-canary --legacy-database DB --owner optimistic-canary-N JOB...`
before `admit-reserved`. The checked helper rejects prior assignment history,
verified identities and existing claims or reservations. It records two
non-expiring Oracle reservations that the legacy planner already honors. It
does not reserve shared source paths or transfer a legacy job. Editor starts
recheck the recorded fence. Keep the reservation if a run fails; do not erase its
history to retry it.

## Rollout gates

1. Reserve this cohort, admit it into a new staging database, then start two
   isolated editor services. Count them against the existing six-model fleet
   budget; keep the critical repair slot free. Retain logs and usage from the
   existing runner. Do not restart or repin the legacy executor for this test.
2. Freeze both candidates. A local Astra/low consolidator resolves shared edits
   and removes duplicate implementations. Run the fresh deterministic validator
   and a different Astra review against the final tree. No main publication yet.
3. Exercise duplicate rejection and failure/retry behavior, then implement and
   test the trusted publisher adapter using the existing serialized publisher.
   A moved main needs reconciliation and validation of the new tree. A clean
   merge alone does not renew acceptance.
4. Finish or retain the current A/B/C generations, pause their next admissions,
   and record their disposition before switching the intake policy. Preserve
   card lineage, spend and receipts. Schema work stays on the existing authority
   path until its adapter passes; do not relax schema checks for throughput.
5. Expand from two editors after a complete published cohort. Include staging
   executions in the shared dashboard and admission budget before unattended
   expansion. Add retention-aware cleanup before increasing the backlog limit.

Rollback pauses new staging admissions and starts. Existing model attempts may
finish into retained candidate artifacts. Keep legacy reservations until those
attempts have drained and an explicit disposition records who owns the cards.
Do not release A/B/C claims or reset their retry counters as part of rollback.

## Verification

The checked-reservation tests cover card-only fences, idempotence, atomic
failure, existing job history, verified identities and changed ownership.
Recovery tests cover duplicate reviews, setup failures, bounded retries and
nonretryable semantic rejection. Real-card model and final-gate results belong
here after they complete; workflow unit tests do not satisfy those gates.

## Active run, September 9

Workflow commit `d0faef1ee` passed 31 staging/recovery/process tests; 44 related
build, epoch, review-evidence and shutdown checks also passed. Both sandbox
preflight and real Codex startup passed on Ralph. The editors use Luna/max;
each has two Cargo build jobs and the existing 24-minute compiler-worker limit.
The old B repair runs on the Mac, leaving three of the six fleet slots occupied.

The database is `staging.sqlite`; `legacy-before-canary.sqlite` is the backup
from before the two Oracle reservations. Existing coordinator data stays in its
original database. Do not restore the backup over subsequent legacy progress.

Editor services:

- `vizier-optimistic-xira-arien-20260909.service`
- `vizier-optimistic-flash-counter-20260909.service`

The existing LAN dashboard on port 8840 now shows a separate optimistic canary
panel with stages, elapsed time, model and recorded token/cost telemetry. Its
legacy completion totals exclude these unaccepted cards. Pausing or restarting
the dashboard does not control either pipeline.

Both jobs reached `editing` and began source and fixture changes. No
candidate, consolidation or publication has passed yet. The next checkpoint is
two retained candidates, then a frozen batch and local consolidation. Reserve
the third model slot for review only when those candidates are ready.

The local `card-agent-optimistic-watch.py` waits for this exact two-packet
cohort, then invokes the existing remote freeze/prepare commands. It does not
start a model or publish. A parked editor stops that watcher with its artifacts
intact; the other editor can finish. A frozen/conflicted batch is the handoff to
the local consolidator. This is a bounded canary controller, not the unattended
production scheduler.

The split review transport uses `review-prepare BATCH` on Ralph, the existing
`card-agent-review.py` on the Mac after fetching the exact commit, then
`review-accept BATCH RESULT_JSON` on Ralph. A transport failure uses
`review-fail BATCH --job-digest DIGEST --reason TEXT`. Each attempt has a unique
job identity; old results cannot approve a later attempt. `verify-handoff`
checks the original lineage, logs, gate and review without granting publication.

These handoff, remote-review and watcher checks passed 23 tests. The first
canary also exposed ambiguous editor instructions: the helper supports reads
and checks but has no write command. The next prompt now names the patch tool
for edits. Running attempts retain their original workflow pin.

## First-attempt findings and retries

Flash Counter stopped after choosing `SpellType(PermanentType::Instant)`.
`PermanentType` excludes instants, but the existing `SpellCardTypes` owner
lowers them through the card-type registry. Attempt two has a retained pointer
to `compiler_copy.rs` and `catalog_builder_targets.rs` and uses that owner.
This corrects context/reuse discovery without enlarging its grant.

Xira passed its two declared tests, then repeated green runs until it exhausted
the retry ceiling. The prompt's “eight passes” wording caused the mistake.
Compiler, foundation and Astra implementation prompts now describe retry
ceilings and require one green pass per unchanged input. Limits stay unchanged.

`retry editor ID --resume-draft --reason TEXT` checks the prior checkpoint's
hash, job, grant and parent attempt, then checks it again before startup. The
existing draft continuation decoder restores only those unverified bytes into
a fresh worktree with a new attempt ID. Xira attempt two restored its draft on
`94f709c35`; Flash attempt two retains its independent `f55a267b3` workflow pin.
No running executor was changed in place. Fifteen draft/recovery tests passed.

Both retries reached `editing`. The canary watcher was restarted after their
admission. Dashboard telemetry sums unique prior and current attempts, including
failed-run spend, and marks missing usage. Neither first attempt produced an
accepted candidate or consumed publication authority.

## Evidence-authoring correction

Both second attempts stopped at the foundation-proof gate. The hand-authored
canary assignments omitted the assigned support/evidence shards from their exact
grants. Normal coordinator assignments include those paths. The prompt also
required selecting foundation links while forbidding manual shard edits.

The `foundation-cases ORACLE_ID CASE_ID...` helper now checks the assigned card,
its exact shard grant, and existing paired foundation cases. It changes only
the proof links; `check` still runs the cases and generates promotion evidence.
Twenty-four helper, evidence, prompt and routing tests passed after committing
the helper and its provenance binding.

Correct these assignments through `supersede OLD_ID NEW_JOB --reason TEXT`,
not by editing their stored JSON. The successor retains the pinned base, card
sources, semantics and original evidence obligations. It may add only its own
support/evidence shard paths and additive proof/context corrections. The old
packet, attempts and costs remain recorded; its Oracle reservation transfers
to the successor without releasing the legacy fence. One such correction is
allowed per canary lineage. Start a fresh editor: old drafts remain bound to
their original grants and are not silently restored under new authority.

The corrected Xira assignment links the existing activated-draw and targeted
draw foundation cases. Its new LEG case must prove the combined colored-mana,
tap-cost and player-target behavior. Flash links the generic counter foundation;
its new LEG case must prove instant-only targeting and rejection of noninstants.
Those foundation cases exist at the pinned baseline, but selecting them is not
evidence that the new implementations passed.

Candidate, consolidation and handoff checks retain exact-grant enforcement.
There is no implicit generated-file exception. Retired predecessors remain in
the dashboard with their spend; the canary watcher tracks only the explicit
replacement cohort.

The corrected `-v2` packets started together on Ralph at 04:15 UTC September 10,
using workflow `f702cea8189fb889a6afe7fea6e3d5f037734421`. Their systemd units end
in `20260909-v2.service`; retained runs are `attempt-xira-arien-v2-1` and
`attempt-flash-counter-v2-1` beneath the same state directory. The previous
packets are retired, not deleted. The explicit replacement and reservation
checks passed 22 tests; the wider staging/review/dashboard suite passed 60.
The watcher now follows these two replacement identities. Main publication
remains disabled until the real cohort passes consolidation and validation.

## September 10 consolidation and supervision

Flash Counter completed its corrected assignment. Xira's first corrected run
failed its set case with `unknown_ability`: the fixture selected Flying (printed
ability 1) instead of the activation (printed ability 2). Four foundation cases
passed. A guided retained-draft retry fixed the fixture and produced a candidate.
We also added an audit/abandon guard for running scoped checks, whose temporary
catalogs must finish restoring before an editor audits its grant.

The watcher merged both candidates into batch `97e656b3b1c431f3ec0ffcf2` at
`consolidation-1` under the retained state directory. A local Astra/low worker
reviews the merge and prepares the sealed proposal. Its retained transcript is
`~/.vizier/optimistic-consolidation-20260910/events.jsonl`. A different reviewer
must evaluate the fresh deterministic validation result before publication.

The trusted publisher adapter now exposes `publish` and `verify-publication`.
Both require the legacy database, repository, shared ledger and expected main.
It checks the exact handoff, reserves the legacy writer boundary during the
bounded push, and reuses the existing publisher's locks and immutable receipts.
Earlier legacy publication leases/turns take precedence. Eight tests covered
real test-remote pushes, stale evidence, competing writers and crash recovery.

The supervisor supports an opt-in `optimistic` config with `database`, `worktree`,
`executor_commit`, `owner`, and `manage_ready`. Ready-work management advances
retained stages as well as handling failures. Its probe keeps staging progress
separate from legacy progress and checks the workflow pin. Thirty-eight combined
publisher, supervisor, audit and dashboard tests passed.

Full conversion still requires the real batch's final validation/review and
publication, settlement or recorded migration of the existing A/B/C generations,
and verified new intake under the shared fleet budget. Schema-changing packets
still need the existing compatibility authority; this canary does not waive it.

We installed the supervisor update after its legacy repair turn finished. Its
dispatcher now runs from `/Users/vishvananda/vizier-optimistic-supervisor-20260910`
at `f19592b8f16e46db844115fd715051995aeced84`, with the same persistent thread and
state. Its first new turn claimed the optimistic batch. The config enables
`manage_ready`; the probe confirmed the remote workflow pin and no poll error.
We preserved the three legacy recovery commits through tested cherry-picks.
The resumed B repair is running; A and C still await its shared claims.

The local consolidator sealed `7d15d928d1f7622943a453599511d25c69b8f06e`
after 105 focused tests. It removed duplicate targeted-draw parsing and repaired
artifact roundtrips. It reported a missing Flash Counter negative-targeting
fixture requiring a scope extension. The supervisor owns that recorded repair
before final validation. We have not published the canary.

Finish A6/B4/C3 under their existing authority, then hold new legacy generations.
Legacy retirement and deferral APIs do not transfer unfinished work into staging;
the new-cohort reservation rejects legacy assignment history. Use a checked
stop-after-generation boundary rather than deleting claims or abandoning their
schema evidence. New untouched cards can then enter the optimistic intake path.

The generation boundary and publication settlement adapters are implemented.
`card-agent-lane-drain.py request` records an exact authority/lane/generation;
it lets current repairs publish but rejects later admissions. Its 63 targeted
tests passed. It is not effective on the old running executor until a drained
upgrade installs the enforcement code.

`card-agent-optimistic.py settle` verifies the durable shared publication receipt,
releases only delivered staging reservations, and advances future assignment
bases. Original assignments and historical proofs remain unchanged. Its 45
staging/publication regression tests passed. Settlement does not release legacy
ownership. The repair supervisor keeps published-but-unsettled batches pending.

The supervisor's additive scope repair is merged into the switch-over branch.
It preserves the original frozen batch and adds a recorded successor containing
only the missing paired compliance witnesses. The live validator still uses its
old pin; upgrade only after it finishes, then amend and validate the successor.

## Remaining unattended intake boundary

Reuse catalog packet generation for new cohorts rather than assembling job JSON
by hand. A checked intake plan binds source snapshots, accepted base, exact jobs,
card/cohort limits and approval. Apply excludes every legacy Oracle assignment
history, records the spend and reservation intent before staging admission, and
can resume the exact partial admission after a crash. Retries never refund that
budget. Start with one next cohort after the preceding cohort settles.

Before automated dispatch, count legacy and optimistic work together. A shared
resource ledger on Ralph must cover model/Astra, validation and integration
slots. Both legacy admission and new starts must consult it within the legacy
writer transaction. Include local reviews and supervisor consolidation; do not
double-count a supervisor doing the consolidation itself. A timestamp expiring
is not evidence that a process stopped. Retain uncertain ownership until checked
process cleanup, and retain the existing build-cache locks.

These intake and resource adapters are in development. They are not yet a live
fleet limit. The current canary remains explicitly bounded while A/B/C drain.

## September 10 live generation boundary

The supervisor installed the checked legacy upgrade at `3f7d73cc3` after a
drain, then recorded stop boundaries for A6/B4/C3. Those generations may still
repair and publish. B's retained fifth attempt corrects six test-code lint
errors from independent validation; A/C still await its shared claims.

The scope successor `68f7318b91b7bf3c81ad3072` sealed proposal `034dca3c8` with
the Flash Counter negative fixture. Nine compiler tests and three scoped LEG
cases passed. Full validation is still blocked by the
[catalog vocabulary transition proof](card-characterization-vocabulary-transition.md),
not by the missing fixture. No canary publication has occurred.

The local dispatcher and idle Ralph staging workflow moved to `93c17d56e` after
repair turn 9 finished. The dispatcher resumed the same persistent thread;
turn 10 is running, with no probe error. The pin includes additive fixture
review scope, settlement management and delivered-cohort dashboard semantics.

Checked catalog intake is implemented and passes 32 tests, including interrupted
admission recovery. The resource ledger, CLI and legacy admission hooks are
implemented: ten new resource tests, 50 mixed regressions and four parent tests
pass. One older scope-proposal error-message expectation also fails on clean
`959906f72`; it was not changed to make this run green. Optimistic resource
acquisition hooks, remote review/supervisor accounting and automatic dispatch
remain unfinished. Do not describe the shared fleet limit as deployed yet.

## September 10 shared execution readiness

The staging suite passes 121 tests. Shared resource acquisition now covers
optimistic editors, validators, diagnostics, local and remote reviews, and the
repair supervisor. Retained-resource recovery passes 22 targeted tests with
the execution adapter. It requires the exact reservation, original host and
owned-process evidence; it does not convert a failed stage into a success.
Remote review results alone cannot release capacity.

These hooks are committed, not enabled fleet-wide. Legacy executors remain at
`3f7d73cc3`; staging is at `030bd852a`. Install a tested descendant on both
admission paths through the checked idle/drained upgrade before enabling the
supervisor's shared reservation configuration. The dispatcher is at
`0663d6851` and reloads configuration between turns.

B's sixth retained attempt is editing after the next independent gate found a
wire-test lint. A/C retain their waiting claims. The supervisor owns this
recovery; do not duplicate its repair or discard the prior candidates.
The vocabulary diagnostic completed, but only proves an additive descriptor
delta, not event/state compatibility. Its acceptance proof remains required.

Before normal dispatch, complete checked moved-main reconciliation and capacity
waiting that does not consume repair attempts. A retained proposal must receive
fresh normalization, validation and review after rebasing; old receipts remain
historical evidence, not acceptance credit for the new target.

These last two adapters are now implemented. `retarget` preserves assignments,
scope and semantic proposals, allows at most four target reconciliations, and
shares retry counts across predecessor batches. The read-only repair probe
recognizes the live canary's exact scope successor; only its later execution
can resolve the predecessor incident. Capacity waits remain visible without
using repair turns, including interrupted supervisor reservations.

The repair watch also records explicit one-turn continuations requested during
an active turn. Its previous wake operation only affected already parked work,
so a supervisor could not arrange its own next turn before finishing. The new
allowance preserves attempts and requires a reason; it is not recovery evidence.
B's sixth candidate has reached independent validation after 22 declared Rust
tests and full workspace Clippy passed locally. Main is still `4f10947ec`.

The combined staging regression run passes 142 tests in 196.8 seconds; the
supervisor regressions pass 52 tests. The idle dispatcher was upgraded to
`f7429111e`, retaining its persistent thread and explicit continuation receipts.
Turn 14 started successfully with no probe error. Legacy and staging executor
upgrades still await their checked boundaries; shared fleet configuration is
not enabled yet. The supervisor has the tested pin and upgrade authority.

### Deterministic driver and crash recovery — September 10

The approved campaign/editor driver is committed through `3dc83e179`. Each
editor runs in an independent retained systemd user unit. Driver restart cannot
kill its editors. The supervisor reads exact driver health and queued assignment
coverage; healthy scheduling waits do not consume repair turns. A failed campaign
tick does not prevent dispatch of already approved work.

Checked crash recovery binds the dispatch intent, registered executable/argv,
host/boot/PID identity, service invocation, original cgroup and resource token.
It requires terminal-unit and empty-cgroup evidence before releasing capacity and
parking the attempt. It neither retries work nor grants acceptance. Missing
registration, ambiguous ownership and unsupported direct-launch crashes remain
blocked for investigation.

A registered systemd launch can also fail atomically while opening the staging
transaction, before resource-token generation or stage start. Checked
`dispatch-recovery --no-resource-acquired` keeps the packet ready and completes
only that launch. It requires the unchanged intent and retry authority, no
attempt directory, no stage-start or resource event, no active exact stage
owner in the legacy ledger, and the same terminal-unit and empty-cgroup proof.
The driver uses this path before filling the released worker slot. A launch
that reached resource acquisition continues to require its exact token.

A launch can also reserve its stage resource and still refuse before its stage
starts, as when an owner pause lands between the reservation and the stage's
pause check. `dispatch-recovery` with that exact token completes it as
not-started. It requires the unchanged intent, packet and retry authority, no
stage start, the one reservation between registration and failure, the worker's
own stopped release in both the staging history and the legacy ledger, an absent
or empty attempt directory, and the same terminal-unit and empty-cgroup proof.
The driver passes that token itself.

A launch that completed normally can still retain its reservation when an
owned group was exiting at the release census. Its transient unit is unloaded
and its result is final, so dispatch recovery cannot apply. Checked
`recover-retained TOKEN --reason` releases that reservation on the owning host
after a fresh census of every recorded and journaled group. It refuses while
the binding launch has not completed and never changes the stage result.

Local targeted validation passed 80 tests with three platform/opt-in skips.
Ralph passed 47 tests, including the real disposable-service test: stopping a
dummy driver preserved its editor, and killing that editor yielded checked
terminal ownership and empty-cgroup proof. The disposable units and test
worktree were cleaned up. No live model or coordinator database was used.

The primary has intentionally paused new legacy leases for the coordinated
upgrade. B attempt 7 remains authorized to heartbeat and finish; A6/B4/C3 retain
their generation stops. Do not resume leasing until both legacy and optimistic
execution paths have the shared resource hooks. Normal campaign service
activation still requires the canary's full validation, review, publication and
settlement. These tests do not establish those acceptance results.

The retained-frontier audit also found 95 unsupported DRK and one FEM identity
with prior job history. Fresh intake intentionally rejects historical identities.
Keep that guard: a separate checked handoff must preserve source jobs,
investigations, candidates, claims and spend. Active ownership stays with the old
workflow until settlement or explicit disposition; candidate transfer cannot
carry old validation credit to a changed baseline.

### Shared accounting deployed, admissions resumed

The primary upgraded both legacy checkouts to `f7429111e` after B7 reached
`received-for-independent-validation`. The checked `shared-fleet-20260910`
manifest preserves the authority chain and generation stops. Backups and the
receipt remain under `ROOT/coordinator/state/shared-upgrade-RJs3uX`.

The primary upgraded idle staging and the idle supervisor dispatcher to
`3dc83e179`, then enabled the supervisor's shared fleet configuration. Turn 17
reserved one model and one Astra slot in the live ledger. The configured limits
remain six models, three Astra workers, two validators and one integration slot.

The existing locked cleanup reclaimed regenerable profiles from idle validator
slots 01/02 and raised free space from 7.6 to 11.7 GiB. It retained reports,
candidate/source artifacts, graph evidence and the epoch target. Startup rejects
the global pause, so the primary resumed admissions before relaunching the lane
parent. The parent is active; B candidate `g6:v1` is validating under
`lane-validator-01-2a3932ead86f4076`. Shared usage shows one validator plus the
supervisor reservation. A6/B4/C3 generation stops remain in place.

The full optimistic suite passed 205 tests in 351.6 seconds with three
platform/opt-in skips. The retained-frontier inventory and intake regressions
passed 18 tests. Inventory commits through `7a8b00e14` preserve historical
ownership and spend references without authorizing transfers or candidate reuse.
The normal campaign service, retained-frontier transfer, canary acceptance and
legacy publication/settlement still require completion.

The live inventory found 100 non-verified DRK/FEM identities with retained
history: 76 investigation-only and 24 associated with owned lane epochs/builds.
It proposed no candidate reuse. Evidence digest:
`796d886933615b7c37664c5accc95ed225b9259654152500a88f08c33a452967`.
This includes non-verified parsed identities, unlike the earlier unsupported-only
96-card count. The primary removed the disposable inventory checkout after the
read-only run. Transfer planning must bind this evidence again before any write.

### September 10 integration evidence and dispatcher upgrade

B candidate `g6:v1` passed independent validation at 13:46 UTC. Integration
build 9 passed both focused checks and characterization. The semantic reviewer
requested a performance report from the exact integrated tree; build 10 stopped
with that finding. The prior report measured another executable tree. Preserve
both reports and the review; the next step is checked exact-target capture and
re-review, without changing the allocator or repeating the unchanged build.

After supervisor turn 20 finished and released its resource reservation, the
primary upgraded the idle dispatcher to `6518995ee`. The hourly start ceiling is
now 12 instead of 6. Shared concurrency limits and recorded incident allowances
remain unchanged. Turn 21 started with a reservation bound to the new executor.
The dashboard uses that pinned checkout and exposes rate waits; both probes
report no error. Legacy and staging executors retain their existing pins.

The [retained investigation handoff](card-optimistic-cutover.md#retained-investigation-transfer) now
has checked preparation, dual-ledger admission and crash replay. Deploy its
legacy lease guards on both executors before a live handoff. Foundation-only
routes remain parked for a checked adapter. These implementation tests do not
establish canary acceptance, historical migration or campaign activation.

The current-base audit found no eligible consumer packets among the 76
investigation-only identities. All 76 are unsupported DRK cards; their retained
history spans 122 jobs. The remaining 24 identities still have active owners.
Staging accepts typed-foundation packets, but the normal catalog intake only
generates parsed consumers. Full historical cutover therefore also needs fresh
scoped reassessment, checked proposal admission and a Mac Astra editor transport.
Use the existing proposal/path/foundation checks for those grants. Preserve the
old investigations as evidence, and keep unresolved foundations visible.

### Staging proof upgrade and remaining handoff

After supervisor turn 21 finished and released its resource, the primary backed
up the idle staging database to `proof-upgrade-cXU9mr/staging-before.sqlite`
under the staging state directory. SQLite integrity checking passed. The primary
paused staging, upgraded its clean executor to `9bd70768a`, checked the new
`prepare-vocabulary` command, and resumed admissions. Supervisor turn 22 is
running with that staging pin; the dispatcher remains `6518995ee`.

The normal legacy controller admitted replacement
`repair-e1c9f431759653b8572504a4fdb425ce` after B's evidence-only review finding.
Its Mac worker is editing and testing. Preserve that attempt and its claims;
A6 and C3 wait on those claims. Both legacy executors remain `f7429111e`.
Do not capture the previous B target or upgrade an active editor's checkout.

The primary is adding declared-workload capture before exact-target review to
avoid another implementation attempt for missing integrated performance evidence.
The [historical reassessment adapter](card-optimistic-cutover.md#reassessment-and-current-base-grants) validates
fresh grants against the current base. Its trusted decision transport and
dual-ledger grant admission still need completion before the 76 investigations
can enter the new queue. Canary acceptance, legacy publication and settlement,
and normal campaign activation remain open.

### Exact source verified; legacy executors upgraded

The supervisor installed the scope-witness fix on idle staging at `cf9ce75c2`,
with an integrity-checked backup under `scope-link-upgrade-SLFXDb`. Preparation
attempt 3 completed event 62; source verification passed. Proposal `034dca3c8`
now has normalized source `72691bdf5`, tree `0acf1b90d`. Retain
`successor-proof-source-20260910-3/prepared.json`, digest
`bc9f7f33bb66569ca7ccf07641f3cc82dff7625de17129a4b5217744b5fc6051`.
Attempts 1 and 2 remain in history. The second failed because noninteractive SSH
omitted `~/.cargo/bin`; the existing toolchain already had the Wasm target.
Checked remote commands need an explicit toolchain PATH.

B's next editor finished `needs_review` with a valid 35-file retained draft.
Its eleven failed witnesses share one fixture-admission error: the synthetic
Flyer has Flying text but lacks keyword metadata. Continue that draft through
the checked terminal-retry route, preserving its eight spent test invocations.
Do not recreate the implementation, weaken compiler admission, or fabricate a
lane pause to satisfy the retry helper.

After the editor and supervisor turn 22 finished, the primary paused admissions,
verified quiescence, and stopped the idle parent/listeners. Both legacy executors
now use `761ce775c3fbf836e309be1ab9a5d66b5de75e90`. The checked manifest and
integrity-checked SQLite backup are under
`ROOT/coordinator/state/prototype-upgrade-kjRW5Q`. This installs historical lease
guards and declared exact-target performance capture. It preserves authority
`lanes-live-r15-3fef295e`, generation stops, claims and recorded spend.

The pre-review patch passed 28 combined tests and a final seven-test focused run.
Ralph passed eight upgrade tests and seven capture tests on the installed pin.
The broader lane run passed 386 tests; it started before the final pre-review
patch, whose dedicated tests provide that patch's evidence. Locked cleanup
removed only slot 01's regenerable debug profile and restored 9.47 GiB free.

Admissions and all three Mac listeners have resumed. The recreated transient
parent is active with invocation `a1ac40574c3d4c63b2918e1d853eaec3`.
Supervisor turn 23 uses the new fleet pin; staging retains `cf9ce75c2` and the
dispatcher retains `6518995ee`. Full compatibility proof and canary acceptance,
legacy settlement, historical reassessment transport/admission, and normal
campaign activation remain open.

### Historical pilot executor and first decision

The [authenticated admission adapter](card-optimistic-cutover.md#authenticated-reassessment-admission)
is committed at `ee20a19cb`. A clean pinned Ralph run passed 72 tests covering
admission, transfer, publication, settlement, decision transport and the Mac
runner. Separate detached `vizier-reassessment-executor-ee20a19cb` checkouts on
both hosts preserve the active legacy executors.

The primary recomputed the complete four-card pilot at base `4f10947ec`, tree
`907b3cfac`, with plan digest
`a44fa88a29d4477522dda3d1f20a8f0dd7596b539693e2b123eabb5f859d41f0`.
One explicitly budgeted read-only decision, attempt
`58d825e7b6274e6d81ce7f72d96281e1`, is registered and running on the Mac.
Its shared background model/Astra reservation and private receipts are retained
under `.vizier/drk-destroy-reassessment-pilot-20260910/ee20a19cb` on both hosts.
No implementation grant has been admitted. Keep this executor pin for decision
delivery and admission; do not relabel its plan after a workflow upgrade.

Supervisor turn 24 deployed staging-only `1b15cd655` through a checked idle
upgrade. Fresh vocabulary export event 68 and resource release 69 bind verified
source `72691bdf5`; all 24 cases were additive with no removed or changed
semantics, native operations or capabilities. This is diagnostic evidence, not
compatibility acceptance. Exact-source graph, indexes, trace and old-catalog
evidence remain open, followed by independent validation, review and publication.

The decision subsequently completed `park`, with no transport error, recorded
usage and confirmed resource release. The model identified Miracle Worker's
missing attachment-controller predicate and did not establish a complete new
foundation grant. All four cards remain in their retained lineage; no grants or
delivery credit were created. The consumed attempt stays consumed. This proves
the real decision/receipt/cleanup route, not successful implementation admission.
Select a separate complete lineage for that next acceptance check rather than
automatically retrying this semantic outcome.

### Retained continuation and historical pilot

Supervisor turn 23 completed a checked legacy upgrade to `f45c11c6b` on both
hosts. Its terminal-budget fix recognizes the actual exhausted-replan boundary
from retained planning evidence, not from a pause string alone. Event 16034
authorized one continuation of B's existing 35-file draft without resetting
history, claims or spent tests. Attempt `a302bc3274bb4b1b80f7c82b665673d4` is
editing; A6 and C3 still wait for B's claims. The parent and three Mac listeners
are active. Generation stops remain in place.

Supervisor turn 24 is working on the remaining canary gate. The prepared source
is verified, but old-source compatibility evidence cannot establish acceptance
for the new source. Normal campaign activation remains gated on actual canary
validation, independent review and publication.

Historical reassessment used a durable decision transport (`5e4c77154`) and
a Mac runner (`686817960`). They retained attempt budgets, usage, process-stop
evidence and resumable delivery receipts.
The wrapper passed 43 combined tests and a 17-test follow-up. The first planned
pilot contains Exorcist, Savaen Elves, Merfolk Assassin and Miracle Worker,
covering two complete retained investigations. It has not started or received
new implementation grants. Checked grant admission and shared-reservation
settlement were the remaining implementation work at that checkpoint.

### Hidden Path decision and current cutover boundary

Hidden Path's separate complete singleton lineage produced a validated fresh
compiler assignment in decision `487e6a9b9bfb4c658f52b55e93a01185`. Its usage and
confirmed resource release are retained. Plan `adea544f7` uses the same immutable
`ee20a19cb` executors and base `4f10947ec`. Read-only admission preparation held
on `compiler_static_tests.rs`, owned by retained job
`workset-edit-06936febe38e80a7c7607b6a`. No implementation was admitted and no
claim was removed. Keep the decision for checked handoff after compatible live
executor deployment and ownership clearance.

Dashboard `92a32e200` is deployed in its own detached checkout. It shows these
decisions separately from implementation credit, including terminal status,
runtime, recorded usage and resource cleanup. Forty Python tests and three
JavaScript tests passed; the live endpoint shows both terminal receipts.

Supervisor turn 25 completed the remaining exact-source exports: graph 75,
indexes 81, trace 85 and old-catalog 89, with checked releases 76/82/86/90.
All eight Rust probes passed. Turn 26 is composing and checking those exports;
compatibility acceptance and publication remain open.

B's candidate `e14fed575` passed editor witnesses but failed independent codec
characterization: eight of 24 old cases changed event-chain hashes and normalized
state. Publication normalization completed normally; its generated-file listing
was not the rejection. Read-only diagnosis points to payment emission order in
`mana.rs`, within B's existing grant. Automatic retained retry `f84adb7d` is
active. Preserve the old-event compatibility requirement, A6/C3 claims and the
current generation stops. Full switch-over is not complete.

## Releasing the retired route's abandoned cards

Staging never admitted a card any old job named. Five guards enforce that: the intake exclusion list, claim
conflicts, the apply-time history check, the legacy fence, and the fence's standing check. While both routes ran this
kept them off each other's cards. With the old route retired it stranded every card that route had parked: 127 cards
across DRK, FEM, ICE and LEG on 2026-09-19, none of them delivered and none in a staging packet.

`card_agent_legacy_release` is the explicit migration the fence asked for. One owner-approved event in the legacy
database names the exact jobs that no longer own their cards, and the five guards read it. Nothing of the old route is
deleted or rewritten. A job is releasable only in a state the old route could never finish (`investigated`,
`needs_review`, `needs_foundation`, `superseded`, `failed`, `retired`, `split`, `queued`, `verified-candidate`); a
card that any delivered, reviewed or leased job names stays with the old route, a verified card is never a fresh
source, live work on the old route refuses the release, and an owner name is used once.
`scripts/card-agent-legacy-release.py plan SET...` reads only; `apply APPROVAL.json` records the event.

The old route's retained work is not carried over. Of the released jobs, five held verified candidates (seven cards)
and nine held draft checkpoints, all about 1,300 commits behind main and bound to closed grants under other job
identities. Every staging candidate is finished by the packet reviewer in any case, so these cards are admitted as
fresh capability packets.

## Deterministic normalization in the integrator turn, September 23

The integrator's one model turn per batch ran 160 to 195 minutes, and part of
it was the same mechanical repair every batch. Each of these moves out of the
turn into a deterministic step, with a record the reviewer sees.

### A set's evidence rows survive the pre-merge

`fixtures/cardpacks/sets/<SET>-playtest.evidence` is generated, but not whole:
publication regenerates a card's rows only once the supported catalog holds
the card, and a packet's rows for its own cards enter the tree only through
its candidate. The pre-merge kept the merged side's copy of every generated
file, so a batch whose packets each added rows to one set's file lost the
other packets' rows, and the model restored them by hand: batch 0c3ab9e7
("Normalization found a missing Swamp Mosquito observation row in the ALL
aggregate evidence file. The executor's merge kept the target copy of that
generated file"), 0054367c ("The merged 10E evidence was missing rows from
several packets, so I restored their union") and a1d40b98 ("The shared 10E
evidence file lost several packets' assigned rows during automatic merge
resolution"), where a header mistake in the hand restore cost a further
normalization run.

`card_agent_seed_merge` now merges these files by row key
(`card_evidence.merge_rows`): a row either side holds is kept in the
generator's order, a row one side changed or removed follows that side, and
the same key changed to two hashes stays a conflict. The result must parse as
the aggregate it replaces. The batch note names each file under
`evidence_rows_unioned`, and the reviewer reads the merged file in the
proposal. Because the executor stops at the first real clash and the model
used to merge the rest with `git merge --no-ff`, the note now carries
`continue_command`, which merges the remaining candidates under the same
rules and opens the next clash.

The rows then had to survive normalization. A set's pack holds the members
of `fixtures/cards/supported-playtest.jsonl` and its evidence is generated
from that pack, while the supported pack refuses a verified card without
evidence, so a card a packet verified was in neither and
`update-publication-artifacts.sh` stopped at "verified card ... has no
aggregate evidence". Each of the three batches broke the cycle by hand
(0c3ab9e7: "That refresh removes rows for newly verified cards until the
shared catalog contains them, while the catalog build requires those rows
first"; a1d40b98: "I'll seed the supported source with the new Oracle IDs so
the pinned set update can generate evidence for those printings").
`supported_cards.py seed` now lists every verified compiled card the source
lacks before the set packs are built, in `update-publication-artifacts.sh`;
the supported pack is then assembled from the records as before, so which
printing was seeded does not matter.

Rehearsed on a1d40b98's eight candidates against its target `c3500c691`, on
Ralph: the old pre-merge merged four candidates, opened one and kept 0 of
the 52 rows the candidates added to the 10E file; the new one kept 49 in the
same five candidates (the other 3 rows sit in the three candidates still
pending behind the open clash, which `continue_command` merges), header
first and `parse_aggregate` clean. The pre-merge itself took 40.5 s and
19.7 s, in that order, on the same warm host. Publication preparation on
that merged tree then failed at "verified card Quicksand has no aggregate
evidence" after 392 s, as the batches did; with the seed it prepared in
451 s, listing the 14 cards the merged packets verified and generating
their rows in 10E and the reprint sets, and the bench board keys were
refreshed for all six boards under the justification below.

### The bench boards' rules keys move with the pack

`the_bench_boards_keys_are_what_they_were` pins the rules key of six bench
boards so that a faster key must compute the same thing. The boards are built
from `fixtures/cards/supported-playtest.jsonl`, so every verified card batch
renumbers the definitions and moves every key, and the model rewrote the
constant in its turn: 0c3ab9e7 ("the added rules vocabulary changes the pack
identity used in those keys, so I'm updating that baseline to the values the
gate measured"), 0054367c ("Refresh bench board keys and register generic
cancel names"), a1d40b98 ("the benchmark boards' shared supported cardpack
identity, which changed when the new verified cards were added") and the
operator by hand in `3031155545`.

The record is now the generated fixture `fixtures/bench/board-keys.txt`, read
by the test through `include_str!`. `scripts/bench_board_keys.py` refreshes it
in publication preparation, after the supported pack is regenerated, and only
with a proof that the pack alone moved the keys: the current code, run on the
target's pack (`cargo run -p vizier-magic --all-features --example
bench_board_keys -- PACK`), must compute the target's recorded keys. When it
does not, the tree changed what the key reads and the refresh refuses with the
gate's own message; a person explains the change and records the keys with
`--record` in the same commit, as before. The test therefore still catches an
unintended key change: a batch that changes the hashing or the rules
vocabulary fails normalization-0 in minutes instead of validation-3, and a
card-only batch never sees the test. The refresh record (every moved board,
both packs' digests, the justification) is in `publication-preparation.json`
and, when a refresh happened, in the normalization receipt step that review
receives; the fixture change is in the normalization commit the reviewer
reads. A generated fixture rather than a rewritten constant because
normalization may change generated paths only, and a Rust source change would
send the tree back through the narrow checks.

### The architecture census stays a judgment

`refresh-census` already runs in `update-publication-artifacts.sh`, so the
middle-tier census itself is refreshed deterministically; the model's work was
the findings the check raised on the refreshed census. In the retained batches
they were not false positives to record: in a1d40b98 the "two new static
effect variants used by only one card" were card-specific compiler output
that the model routed through the shared static-rule path instead ("Use
shared static rule effect for spell restrictions"), which is the debt the
check exists to stop; in 0054367c the three findings were generic
`Cancel*` variant names matched to the newly verified card Cancel, the model
first recorded them as debt, the characterization baseline refused that, and
it renamed the variants by behavior. A single-consumer finding is sometimes
genuine, so `refresh-census` does not record findings on its own and the
model keeps that judgment.

### Resuming the full preflight from its failed stage

`--checks full` runs build-admission, normalization-0/1/2 and validation-0..3
from the start each time. The twelve retained full runs of the three batches
on September 23 (wall seconds from each run's `timeline.jsonl`):

| Batch, run | n-0 | n-2 | v-0 | v-3 | Total | Stopped by |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| 0c3ab9e7, 1 | | | | | 36 | proposal check: protected proof instrumentation changed |
| 0c3ab9e7, 2 | 468 | | | | 492 | normalization-0: evidence rows lost in the merge |
| 0c3ab9e7, 3 | 325 | | | | 349 | normalization-0: reprint evidence order |
| 0c3ab9e7, 4 | 492 | 371 | 701 | 914 | 2,688 | validation-3: bench board keys |
| 0c3ab9e7, 5 | 461 | 211 | 871 | 1,792 | 3,503 | passed |
| 0054367c, 1 | | | | | 180 | integrator authority call |
| 0054367c, 2 | 545 | 334 | 734 | 1,793 | 3,663 | passed |
| a1d40b98, 1 | 174 | | | | 199 | normalization-0: hand-restored evidence header |
| a1d40b98, 2 | 174 | 279 | 66 | | 609 | validation-0: two single-consumer variants |
| a1d40b98, 3 | 253 | 120 | 173 | | 716 | validation-0: one failing case |
| a1d40b98, 4 | 157 | 77 | 140 | 1,282 | 1,734 | validation-3: four conformance cases |
| a1d40b98, 5 | 169 | 105 | 211 | 1,010 | 1,719 | passed |

normalization-1 and validation-1/2 take under seven seconds together. The
inputs a stage reads, and so the fingerprint that would let a rerun skip it,
are: build-admission, the host's cache state (not a tree function; 0.3 s);
normalization-0, the whole tree plus the executor's generators, toolchain and
generation-cache contract, because publication rebuilds compiler tools and
regenerates the protocol and client transcripts from `crates/`;
normalization-2, the tree normalization-0 committed, the target commit and
the characterization helper; validation-0, that tree, the manifest and the
adapter's build inputs; validation-3, that tree and the target, and never
skipped on a changed tree. Every one of these keys is the committed tree at
the stage's start, and the model's repair between two runs always changed
that tree: in the twelve runs every rerun followed a commit to `crates/`,
`fixtures/` or `compliance/`, which every stage reads. An exact-input resume
would have skipped no stage in any of them. What did shorten reruns is
reuse inside a stage keyed on the actual inputs of each output: the
generation cache took normalization-0 from 461 to 157 s between the runtimes
of 0c3ab9e7 and a1d40b98, and the retained base probe took normalization-2
from 279 to 77 s within a1d40b98. The deterministic repairs above remove
reruns instead: a1d40b98's first run and 0c3ab9e7's second and fourth were
the evidence rows and the bench keys.

So no stage is skipped yet. Each normalization stage now binds the commit
and tree it started from in the timeline, as the validation stages already
did, so the next batches show directly whether a rerun ever starts from a
tree a completed stage has seen. A skip needs that measurement first, then a
receipt contract: a skipped stage must carry its earlier run's log, commit
and timing into the normalization receipt the attestation and adoption
verify, and a same-turn rerun is the only case where the tree can match. The
whole-run case is already covered: the coordinator adopts a completed
preflight whose exact commit, tree, command, environment and toolchain
match instead of running normalization and the gate again.

## Stopping the integrator worker during a turn, September 24

A worker turn owns one fleet reservation (`integration`, `model`,
`validator`) through the round's `turn-resource.json` and journals every
process group it starts in `turn-resource.groups.jsonl`. The reservation is
released only against the wrapper's final census of those groups, and a
record whose wrapper never wrote that census stays `running`: the coordinator
reports `waiting-for-integrator` and no TTL frees it.

On September 24 a runtime switch restarted the worker unit while Sol was
mid-turn on batch e917eca0. With `KillMode=control-group`, systemd's SIGTERM
sweep reached the wrapper's own `ps`, so the stop handler raised a plain
`CalledProcessError`; the wrapper classified that as a finished turn, released
the reservation, and its polling loop then started a second attempt with a new
token. The 90-second stop timeout SIGKILLed that attempt between its `codex
exec` group's `started` row and its `finished` row, and left a `running`
record no tool could release.

Two things changed. A stop is now one request for the whole process
(`card_agent_process.stop_signals`): SIGTERM or SIGINT stops every live owned
group on any thread, including the preflight executor's builds, unwinds the
main thread once, and the turn's record is written `retained` with the same
final census a normal end takes, whatever error carried the stop. After the
request, `owned` reserves nothing, `run_agent` starts no model turn and the
worker's `run` loop exits with status `stopped`. A `ps` a signal sweep kills is
retried. The unit should still give the wrapper the room to do this:
`KillMode=mixed`, so systemd's SIGTERM reaches only the wrapper and the wrapper
stops its own tree, with `TimeoutStopSec` raised from the 90-second default to
about five minutes; the whole control group is still SIGKILLed at that limit.

Second, `recover` can release a killed `running` record. The retained path is
unchanged: the wrapper's own final inventory must match the journal, every
group must be stopped by a fresh census, and the recovering checkout must be
the record's exact clean executor pin. A `running` record is releasable when
the owning wrapper is dead on the same boot, every group the token journaled
(finished or not) is stopped by a fresh census, and a host-wide census of
command lines and working directories names neither the token, the round
directory nor the batch id in any process other than the recovering command
and its own ancestors. That census is recorded in the release proof, together
with `--reason`, which `--apply` requires on this path. Because the pin whose
stop killed the turn is by definition no longer the one running, this path
also accepts a clean checkout whose commit has the record's executor as a git
ancestor; the retained and finished paths keep the exact binding. The
worker's `held` reply names the command to run for the record's phase.

```sh
python3 scripts/card-agent-optimistic-integrator-local.py recover \
  --config ~/.vizier/staging-integrator-worker-config.json --record ROUND/turn-resource.json
python3 scripts/card-agent-optimistic-integrator-local.py recover \
  --config ~/.vizier/staging-integrator-worker-config.json --record ROUND/turn-resource.json \
  --apply --reason 'unit stop SIGKILLed the wrapper mid-turn; no live process names the turn'
```

Run both with the worker unit stopped; the first is read-only and prints
`recoverable` with `recovery: killed-running` or the exact reason it is held.
## Cases-only batches integrate without a model

Added 2026-09-23. Measured that day, the integrator's model turn was about 96%
of a batch's time, and for a batch of compiled-card evidence packets the turn
did nothing a script could not: the candidates changed only
`compliance/cases/sets/**`, `fixtures/card-support/**` and the set's
`fixtures/cardpacks/sets/<SET>-playtest.evidence`, the pre-merge rules settled
them, and the model ran the preflight and wrote the report. The owner's
decision was to skip that turn where it is unnecessary; packet review keeps
its model.

`card_agent_validation_publication.CASES_ONLY_PATHS` defines the allowance
beside `GENERATED_PATHS`. A batch takes the no-model path
(`card_agent_integrator_cases_only`) at its first integration decision when
every candidate's diff from its review base lies inside the allowance (read
from Git, not from the candidate's `changed_paths` or its job id), the manifest
carries no scope amendment and continues no unverified checkpoint, and, for a
retargeted batch, the prior integration changed only allowance and generated
paths. Otherwise the batch goes to the model as before. The
`integration-path-chosen` event records the choice and its reason.

The coordinator then, within its tick: aborts the plain merge `prepare` left
open and merges every candidate with the pre-merge rules, sending a real clash
to the model with the conflict as feedback as today; carries each candidate's
rows of the set's aggregate evidence back into the merged tree with the
aggregate's selected-update rule, because the pre-merge keeps main's copy of
that generated file and publication requires a verified card's rows rather
than regenerating them (the first rehearsal failed exactly there, as the live
model turn on `a1d40b98` had); opens an integration
request with `executor: coordinator`, which the worker's `next` skips; and
under a preflight-stage fleet lease (validator and integration slots, no model
slot) registers itself as the preflight producer, runs `--checks narrow` then
`--checks full` in the batch worktree from its own runtime, builds the report
the proposal contract requires (`target` is HEAD after normalization,
`manifest_digest`, `obligations` copied, one fixed resolution per overlap
stating that the overlap is generated evidence publication regenerates,
`remaining_duplication: []`), runs `--checks final`, signs and retains the
evidence bundle, uploads it through the ordinary adoption ingest and hands the
report to `accept`, the body of `submit`. The attestation, the producer's
reservation and the adoption record are bound to the same request, head,
target and manifest digest a worker's would be, so validation adoption, the
handoff proof and publication run unchanged. The seal records
`integration-sealed-without-model` beside `consolidation-sealed`, with the
producer, preflight digest and timings.

Any failing step (a clash, a failing narrow or full check, a report `accept`
rejects) closes the coordinator's round and calls
`request(..., 'merge', feedback)` with the failure as feedback, recorded as
`integration-no-model-fell-back`; the model's round starts from the merged
tree. With `parallel_lanes` a cases-only lane batch is dissolved instead and
its packets join the next model batch
([needs the model](#a-cases-only-batch-that-needs-the-model-joins-the-model-lane)).
Main moving is not a failure: a round that finds its target is no longer
main when it starts, after its narrow check, or in its full check seals the
merged tree for retarget (`integration-sealed-for-retarget`, since 2026-10-17
for any move; before that only the other lane's publications, below) and the
next tick retargets it onto the new main for another no-model round. A
coordinator round a later tick finds open retries a capacity hold, blocks
while its lease still names owned processes until the operator recovers the
reservation and unblocks, and otherwise falls back the same way; one that had
not reserved its lease yet is retargeted when main moved, like a waiting worker
request ([withdrawn rounds](#rounds-nobody-started-are-retargeted-not-run)).

Freezing composes a batch by kind (`compose`, since 2026-09-24). At freeze
time every reviewed packet's candidate is classified with the verdict the path
itself uses (`card_agent_integrator_cases_only.classify`, the one function
behind `is_cases_only` and `ineligible`), so a packet frozen as cases-only is
one the path admits. When at least `min_cases_only_batch` cases-only packets
are reviewed, the batch is the oldest of them alone, up to
`cases_only_batch_size`, frozen without the partial-batch wait. Otherwise the
model batch takes the oldest packets up to `batch_size` as before, and the few
cases-only packets ride along as harvest packets always did. Neither kind
starves the other: a kind whose oldest packet has waited longer than
`max_kind_wait_seconds` and has been passed over by a composed batch since its
review (a retarget of the same batch passes nobody over) gets the next batch, the older packet's kind when both have. Within a kind the
order stays oldest first, and the frozen batch meets every existing rule:
base compatibility, retarget, scope amendments and the retained settled
batches. The `batch-composed` history row records the kind, the reason, both
kinds' counts and the waiting-longest packet of each kind with its age and
the batches that passed it over; the dashboard shows the kind on the batch.

The integrator configuration (`integrator-config.<sha9>.json`, read by
`card_agent_optimistic_integrator.configuration`) names these limits beside
`batch_size`, `min_wait_seconds`, `max_rounds`, `max_step_failures` and
`interval_seconds`; an existing file without them keeps working on the
defaults.

| Setting | Default | Range | Meaning |
|---|---:|---|---|
| `batch_size` | 4 (128 live) | 1 to `MAX_MODEL_PACKETS` (128) | Model-needing packets in a model batch |
| `min_cases_only_batch` | 2 | 1 to `cases_only_batch_size` | Reviewed cases-only packets that make a batch of their own |
| `cases_only_batch_size` | 12 | 1 to `staging.MAX_BATCH_PACKETS` (128) | Packets in a cases-only batch |
| `max_kind_wait_seconds` | 10800 | 0 to 604800 | Longest a kind's oldest packet waits behind the other kind |

A model turn consolidated at most eight packets until 2026-10-21; since then
it takes up to the manifest's bound, 128
([whole-backlog batches](#whole-backlog-batches)).

## A cases-only lane beside the model lane

Added 2026-09-24. Over the preceding 24 hours seven batches settled; a model
round took 60 to 170 minutes and a no-model cases-only round 35 to 45. The
reviewed backlog was 49 template packets, 6 foundations and 1 harvest packet,
and every template packet waited behind one two-hour model batch because only
one batch could be open. The owner decided to pipeline, starting with one
cases-only batch running beside one model batch.

With `parallel_lanes: true` the coordinator keeps at most one open batch in
each of two lanes. The model lane is today's path. The cases-only lane holds
batches the coordinator integrates itself. `batch-composed` records the lane;
a retarget or scope successor inherits the lane of the first batch in its
lineage, and a batch composed without a lane, before the setting, is in the
model lane. The setting defaults to false, and then nothing below applies.

**Composition.** Each free lane is filled from its own kind. The cases-only
lane freezes the oldest reviewed cases-only packets, up to
`cases_only_batch_size`, once `min_cases_only_batch` are reviewed or the
oldest has waited `max_kind_wait_seconds`. The model lane takes model packets
only, under `batch_size` and `min_wait_seconds` as before; cases-only packets
no longer ride along, because their own lane is faster. The anti-starvation
rule stays in the model lane: when the oldest cases-only packet has waited
longer than `max_kind_wait_seconds` and a batch has passed it over, which
happens only when the cases-only lane is blocked or held, the model lane
freezes a cases-only batch and integrates it without a model, as the serial
integrator would have. A packet whose cases-only lane batch fell back is model
work until a new review or candidate
([needs the model](#a-cases-only-batch-that-needs-the-model-joins-the-model-lane)).

**Service.** `run` runs one loop per lane, each in its own thread under the
unit's run lock. A lane's tick holds that lane's lock for its whole step and
the operation lock, which the worker's `submit` and `checkpoint` also take,
for every state change. A coordinator round releases the operation lock only
while its narrow, full and final checks run, so its 40 minutes hold neither
the worker's submission nor the other lane's steps; the lane lock still keeps
a second tick of the same lane out. The model lane writes `integrator.json`
and the cases-only lane `integrator-cases-only.json`. The worker's `next`
returns the oldest open worker request of either lane. Until 2026-10-22 a
cases-only batch whose no-model round fell back to the model waited there
behind the model lane's turn, since both need the one `integration` slot; now
the batch is dissolved and its packets join the next model batch, and a
cases-only lane request reaches the worker only when a worker claimed it first
([needs the model](#a-cases-only-batch-that-needs-the-model-joins-the-model-lane)).

**Target movement.** Both lanes freeze against current main, and the batch
that publishes first moves main under the other.

1. A round keeps working on its frozen target when the move is the other
   lane's doing. `preflight-context` names `moved_by_siblings`: the chain of
   other-lane batches with `publication-completed`, each carrying main from
   its manifest target to its receipt commit, from the request's target to
   the observed main. `current_target` accepts that move; any other move, a
   push to main, still asks the model for a checkpoint. Without this, every
   cases-only publication during a model turn would force a checkpoint and a
   second model round.
2. A coordinator round that finds such a move before its full check (when it
   starts, or after the narrow check) stops. It seals the merged tree with its
   report and no preflight, recorded as `integration-sealed-for-retarget`, so
   the next tick can retarget it; that seal is never adopted or published.
3. After a seal, `step_validate` sees main moved and retargets as before,
   naming the sibling batches in the reason. The coordinator merges the prior
   commit and then the candidates into the successor with the pre-merge rules,
   so two batches that each added rows to one set's evidence file keep both
   sides' rows. A cases-only lineage then takes another no-model round. A model
   lineage whose prior receipt was sealed (not a checkpoint) takes a
   revalidation round: a coordinator round, with narrow, full and final checks,
   a signed preflight and `accept`, that seals the prior reviewed report with
   its target and manifest digest rebound (`integration-path-chosen` path
   `no-model-revalidation`). The pre-merge keeps main's accepted Rust test
   selection, a generated file, so a narrow check that fails only because the
   selection lacks tests the prior commit or a candidate accepted is followed
   by one coordinator commit that accepts them, and narrow runs again; a
   removed, declared or never-accepted test stays the model's. It keeps main's
   middle-tier census too, so an architecture finding is first met by one
   coordinator commit that regenerates the census, kept only when the
   architecture check then passes and the census is the only file it changed.
   A merge clash
   or a failed check of a model
   lineage goes to the model with the failure as feedback; a cases-only
   lineage's dissolves for the model lane instead (below); a checkpointed
   successor goes to the model as before.
4. The model lane publishes first. While the model lane's batch is past its
   seal and not blocked, the cases-only lane composes nothing, starts no
   round, and a cases-only batch waits at `validated-handoff`; a round that
   would finish then would be retargeted anyway. Past its seal means `review-required`,
   `validating`, `validated-handoff`, or the successor of a sealed retarget
   before any model round. Without this rule, a model batch revalidating after
   a retarget could be retargeted again by each cases-only publication, 40
   minutes each time. No lane publishes while another batch's publication is
   complete but unsettled, because settlement requires its delivery to be
   main's tip.
5. A round nobody has started does not keep its frozen target: when main
   moves under a batch whose integration request the worker has not claimed,
   by either lane's publication or a push to main, the next tick retargets
   it at once ([withdrawn rounds](#rounds-nobody-started-are-retargeted-not-run)).
   A model batch waiting for the worker when the cases-only lane publishes
   therefore runs its round on the published main and needs no revalidation
   round afterwards.

### Rounds nobody started are retargeted, not run

Added 2026-10-17, after lineage a1f14cf324/ee6dbd18f3 ran two whole rounds
against a target the operator had already advanced past: a landing moved main
while the batch's integration request waited for the worker, nothing in the
coordinator looked at main for a waiting request, and the round was superseded
only at its submission (`main advanced from X before the repair was submitted`),
a checkpoint, a retarget and a second round, about an hour of worker time per
lane for each landing.

A round that is running finishes: superseding it costs the same at its
submission, and the checkpoint keeps its work. A round nobody has claimed is
retargeted at the next tick instead (`card_agent_integrator_pending_retarget`,
from `step_integrate` for a waiting worker request and from `resume` for a
coordinator round that had not reserved its lease). The claim is the turn's
fleet reservation, `integration-resource-reserved` in the staging history,
which `acquire` records for the worker's turn and the unit's own round, now
for an unmetered worker turn too (a standalone preflight-stage lease in
offline staging still writes nothing); the check compares the batch's target with observed
main, as `step_validate` and `step_publish` do, so it needs no `advance-base`
and also answers the other lane's publication. The retarget is the ordinary
one: the predecessor becomes `target-superseded`, its request is withdrawn
(`integration-request-withdrawn`, naming the batch, the round, the stale
target, the new main and the successor; `open_request` reads it, and the
worker's `next` offers only active batches, so a worker that fetched the
request before the tick is refused at its reservation), and the successor's
`target_reconciliation` names the round under `prior_request` and copies what
the predecessor carried: `prior_commit` and `prior_checkpoint_digest` or
`prior_receipt_digest` with `carried` (the batch and target that work was
made on), the predecessor's own sealed proposal when it was reopened, or
`prior_commit: null` for a batch with no retained work. `require_history`
checks that the withdrawn round was open, unclaimed and unsubmitted and that
the carried work is exactly the predecessor's. Prepared on the new main, the
successor asks the withdrawn request's cause and feedback again (a withdrawn
repair round keeps its validation findings; a withdrawn checkpoint
continuation keeps the checkpoint, through any number of moves), takes the
no-model path when it qualifies, and revalidates a carried sealed proposal
only when the withdrawn round was the revalidation. The conversion drift
predictor runs first, dissolving the batch as at any retarget, and a paused
staging holds the retarget as it holds the submit-time one. The dashboard
shows the withdrawal in the batch timeline.

`auto_seal`, the serial path's clean-forward-merge seal, seals without a
preflight. With `adopt_preflight`, live since history event 1965, `adopt`
needs the signed preflight and fails on the missing key, so a sealed batch
retargeted there would block after three step failures. No sealed retarget
has happened live since adoption: the eight most recent retargets all
continued checkpoints. The revalidation round replaces `auto_seal` in
parallel mode only; the serial path is unchanged.

**Proofs.** The handoff, publication and settlement proofs need no change. To
them a sibling's publication is a main publication like any other: the
retarget records the previous and new target with their ancestry, and the
successor seals with its own signed preflight, which adoption and the handoff
check as they check any batch's. A model batch is normally retargeted once,
and a cases-only batch at most once per model publication, so lineages stay
far below `MAX_LINEAGE_BATCHES`. Three things did change. `current_target` is
now lane-aware; it is an authority check before submission, not a proof. The
active batch is now looked up by the request's id in `require_request` and
checkpoint retention, because two batches may be active. The pre-merge now
also merges a retargeted batch's prior commit, and records a candidate that
commit already holds as merged instead of failing on an empty merge.

**Resources.** The fleet has a `cases_only` resource (1). A cases-only lane
round reserves a validator and that slot, and its lease names the model
`coordinator-cases-only-lane`; the counts derive from the lease intent, so a
reservation releases the same way whatever the setting says later. The model
lane keeps `integration`: a worker turn holds its own model slot
([`integration_model`](#the-integrators-model-slot)), validator and
integration, and a model-lane coordinator round holds validator and
integration. With the live validator bound of two, the two lanes' builds fill
it and a third heavy build waits. Worktrees, preflight evidence and turn
records are per batch; the generation cache the coordinator's worktrees share
is content-addressed with atomic writes.

| Setting | Default | Range | Meaning |
|---|---:|---|---|
| `parallel_lanes` | false | boolean; requires `require_preflight` and `adopt_preflight` | Run a cases-only lane beside the model lane |

An executor older than this change fails every fleet reservation while a
`cases_only` slot is reserved, because it does not know the key; executors
from this change on count a key they do not know. So every process that
reserves from the shared ledger (driver, coordinator, integrator worker and
the repair supervisor's pin) must run this change or a descendant before the
lanes are turned on; editors and reviewers already running on an older pin
only release, which is safe.

To turn the lanes on, set `"parallel_lanes": true` in the coordinator's
integrator configuration and restart the coordinator unit while no
coordinator round is running. To turn them off, wait until the cases-only
lane has no active batch, then set the value to false and restart; the serial
tick refuses two active batches with an explicit error.

### A cases-only batch that needs the model joins the model lane

Added 2026-10-22. Cases-only batch 7f362b9e56, retargeted as bde3c580b7 and
then 302d275849, fell back after a foundation published: "evidence rows could
not be carried into the merged aggregate: evidence profile changed; refresh
the shared baseline before selected-card merges". Its model round held the
cases-only lane for hours on the one model worker, and two reviewed template
conversions waited behind it. Since [whole-backlog batches](#whole-backlog-batches)
the model lane takes everything reviewed, with an integrator that may edit
anything and drop a packet, so the owner decided that packets which need the
model go to the next model batch.

With `parallel_lanes`, a cases-only lane batch whose no-model path falls back
is not given to the model. The cause may be a merge or evidence-carry failure,
a failed narrow, full or final check, a report `accept` refuses, a failed
retarget seal or an interrupted round. In one transaction with its fallback
rows (`integration-no-model-fell-back`, and the `integration-submitted` that
closes the coordinator's round) the coordinator
(`card_agent_integrator_needs_model`):

- dissolves the batch through the ordinary dissolution
  (`card_agent_optimistic_release.dissolve_in`), with cause `needs-model`,
  approved by `staging-integrator` and releasing nobody;
- returns every member to `reviewed` with its candidate and review;
- withdraws an open integration request (`integration-request-withdrawn`,
  naming the dissolution): when `accept` refuses the coordinator's report it
  has already opened a worker request;
- records `packet-needs-model` for each member, naming the job, the batch,
  the round, the stage, the fallback error and the candidate commit. When the
  fallback names the packets that caused it (`jobs`: the candidates the
  pre-merge left clashing, or the one whose evidence rows could not be
  carried), only those are marked and the rest stay in the cases-only lane.
  Cases-only batch 0a9ada9278 fell back on 2026-10-28 at one corpus packet's
  playtest-evidence clash after three template conversions had merged
  cleanly, and all four went to a model batch behind a running round.

The cases-only lane composes again at its next tick. A worker request a worker
has already claimed is not withdrawn; it runs to its submission, as at a
retarget, and that batch falls back as before.

A mark stands while its packet is `reviewed` with the candidate the mark
names and no `packet-reviewed` row is newer. A new review or another candidate
clears it, and integration releases the packet. The lanes' composer reads a
standing mark as model work: the cases-only lane never composes the packet
again, and the model lane takes it, counted toward `batch_size` unless it
rides along as a harvest packet. `batch-composed` lists the marked packets
under `needs_model`, and the waiting-longest and passed-over counts follow
the same verdict. Admission capacity still counts the packet toward the lane
its kind predicts ([admission capacity](#admission-capacity-by-lane)). The
same packets frozen again onto an unchanged main would derive the dissolved
batch's manifest and identity, so `freeze` then adds `refreezes`, naming that
batch.

The model batch then takes the ordinary path. When every member's diff is
cases-only it tries the no-model path first and falls back to a model round
in the model lane, like any model-lane batch. Without `parallel_lanes`, and
for a model-lane batch, nothing changes.

## Admission capacity by lane

Added 2026-10-17. Staging admission was bounded by one number:
`staging_config.capacity` (`set-capacity`, 2 to 64) against every unreleased
packet. The bound exists to stop an unlimited merge backlog while integration
catches up, and on October 17 it had stopped the wrong backlog: about fifty
reviewed Sol typed foundations (`corpus-fnd-*`), each a multi-hour model
round that drains three to six packets, held the count at 64 for days, and
every admission that would have landed cards cheaply was held at
`staging-capacity`: the campaign's class sweep (65 cards proved and ready,
`admitted: 0`), the compiled-card riders (`corpus-ev-*`) and the template
conversions. Those packets integrate on the cases-only lane, twelve to a
batch in about an hour, beside the model lane; its queue was empty. Cards
published a day fell 217, 154, 82, 46, 13 as riders dried up while foundation
batches continued. The slow integration the bound protects is the model
lane's, so the bound now applies to the model lane's packets.

Admission counts each unreleased packet toward the lane it is expected to
integrate on, predicted from its kind (`card_agent_optimistic.lane`), and
bounds the two lanes separately: `capacity` (2 to 64, and since 2026-10-21 up
to 256, two whole-backlog batches; `set-capacity`)
bounds the model lane and the constant `CASES_ONLY_CAPACITY` (192) bounds the
cases-only lane. The integrator chooses the real path on the reviewed
candidate's diff (`card_agent_integrator_cases_only.classify`, above), which
admission cannot see, so the job's kind stands in for it: class packets
(`template_generation`), compiled-card `-ev-` riders and `template`
conversions are cases-only, because their editors run no model or write only
cases; typed foundations, open-grant capability packets (`corpus-cap-*`),
`template-unit`, `text-form` and `definition` migrations and discovery fixes
(whose proof case is under `compliance/cases/foundation`, outside the
allowance) are model-lane. A packet predicted cases-only whose candidate
turns out to need the model still integrates there; it only counted against
the larger bound. So does a packet whose cases-only lane batch fell back
([needs the model](#a-cases-only-batch-that-needs-the-model-joins-the-model-lane)).
The cases-only bound is three times the model lane's maximum because its
batches are twelve wide and hourly; it still stops an unbounded backlog if
that lane stalls.

The hold names both lanes: `Held('staging-capacity')` carries `lane`, the full
lane's `retained`, `requested` and `capacity`, and `lanes` with the same three
counts for each lane. `status` and the dashboard's **Staging capacity** lane
show each lane's retained count beside its bound. The capability planner
receives the room per lane when a cohort is planned (`lanes`, recorded in the
intake manifest like `slots`, so `apply` recomputes the same selection) and
leaves a full lane's packets out: intake admits a cohort as one transaction,
so one foundation chosen beside class packets while the model lane is full
would have held them all. When every admissible packet waits on a full lane
the campaign reports `staging-capacity`, not `pool-empty`. The migration
planner holds each kind by its own lane, so a full model lane holds
`template-unit`, `text-form` and `definition` packets while conversions keep
planning, and
`admit_in_transaction`'s refusal names the lane and its counts.

## The integrator's model slot

Added 2026-10-17. The fleet's `model` limit was the lease authority's
`workers` setting (6), and the integrator worker's turn reserved one of those
slots beside the editors and packet reviews. Nothing kept one free for it:
the driver's dispatcher bounds its own launches by `max_workers`, and editor
hosts claim placed packets within their per-kind bounds. From 14:00 to 14:17
UTC five editors and one packet review held all six slots, and the
integrator's round sat at `intended` behind a hold that said only "shared
fleet capacity or prior ownership is retained". The operator lowered
`max_workers` to 5 to free one. The repair supervisor starved the same way
on 2026-09-20 and was given its own `supervisor` resource.

The integrator now has its own slot as well. `workers` is still the fleet's
whole model budget: `integration_model` (limit 1) is the integrator's share
and `model` is the rest (`card_agent_fleet_resources.shared_model_slots`,
`workers` less one and at least one). A worker turn reserves
`integration_model`, `validator` and `integration`, plus `astra` for an Astra
model, instead of `model`. Editors, reviews, reassessments, legacy leases and
every other `model` reserver share five slots at `workers` 6 and cannot take
the sixth. One slot is enough because every model turn of either lane also
holds the single `integration` slot. The coordinator's no-model rounds are
unchanged: a model-lane round holds `validator` and `integration`, and the
cases-only lane's preflight lease holds `validator` and `cases_only`.

The dispatcher splits its launches the same way. Of `max_workers`, model work
(reviews and Luna, foundation and migration editors) takes at most
`shared_model_slots(max_workers)`, and the review and editor bounds divide
that pool (`class_limits`' `model`). No-model work, native reviews and class
editors, still counts against the whole worker count. At `max_workers` 6 a
deep backlog runs four reviewers and one editor, and an ordinary backlog two
reviewers and three editors. Without this bound the sixth launch would only
be held by the fleet and closed again on every tick.

A hold now names its cause. `card_agent_integrator_resources.acquire`
reports a paused staging queue, paused coordinator leasing, the round's
earlier token that is still active, or the short resources with their use and
limit, for example `shared fleet capacity is short of integration 1/1 (in
use/limit); no model turn was started`. Stage holds
(`card_agent_optimistic_resources.acquire`) and refused reservations name
their short resources the same way (`fleet.shortages`, `fleet.describe`).

A turn reserved before this change holds `model` in place of
`integration_model` (`fleet.LEGACY_INTEGRATOR_MODEL`). `require_parent`, the
retry after a lost response and `release` accept either shape, so checked
recovery of a killed wrapper from a descendant pin still releases it.
Executors since 2026-09-24 count a key they do not know, so an older reader
counts `integration_model` without failing. An older executor still bounds
`model` at `workers`, so editors and reviews could again reach six while any
reserving process runs the old pin. Move the driver, the coordinator, the
integrator worker, the editor hosts and the repair supervisor's fleet pin
together. `workers` stays 6, and the driver's `max_workers` can return to 6.

## Whole-backlog batches

Added 2026-10-21. An operator merge of 62 reviewed packets succeeded in about
a day, with the agent free to fix, renumber colliding allocations, split
files, port packets to main's representation and drop what it could not
integrate, and the full gate as its exit criterion. The owner directed the
staging integrator to work the same way: no guardrails beyond the correctness
gates, a 12-hour turn, and batches that take everything pending when they
start.

**Size.** `MAX_BATCH_PACKETS` and `MAX_MODEL_PACKETS` are 128, and so are
the focused-validation inputs (`card_agent_tools.BATCH_PACKETS`) and the
test inventory's trusted jobs. The handoff reads up to 32 MiB of JSON and
200,000 history rows for a batch, publication finds each packet's canary
fence by job rather than in the newest 1000 fence rows, and a scope
amendment's union grant may hold 512 paths a packet. The review scope keeps
the review contract's 32 entries and names directories past it. The worker
allows `timeout_seconds` up to 43200; its `next` call waits up to 600 s and
`preflight-context`, which proves every frozen candidate, 180 s plus 20 s a
packet.

**Composition.** No new rule: the deployed configuration sets `batch_size`
128 and `min_wait_seconds` 14400, so the model lane takes every reviewed
model packet, foundations included under `parallel_lanes`, and a partial
batch waits while editors run until the oldest packet it would hold is four
hours old. The serial composer's `max_foundations` still applies when it is
set lower. The model lane's admission `capacity` bounds every retained model
packet, so a batch reaches 128 only once the operator raises it (`set-capacity`,
now up to 256).

**Authority.** The integrator's [authority](agents/integrator.md#authority)
covers any product code, tests, fixtures and design pages, renumbering,
splitting, porting and its own cargo runs. A serialized boundary no packet
claims is opened by its change and held to that boundary's
[admission rules](serialized-boundary-admission.md#fence-handoff-and-publication).
Narrow, full and executor validation, PlayerView compliance, the `PROTECTED`
gate files and test-loss refusal, the characterization trace rule and the
exhaustiveness rule are unchanged.

**Drops.** The integrator replies `{"dropped": [{"job_id", "reason"}]}` for
packets it cannot integrate, keeping at least one
(`card_agent_integrator_drop`, in-turn `--checks drop`). The submission
re-scopes the batch in one transaction: a successor manifest without them
under a `packet_drop` amendment (the lineage transition
`consolidation-packets-dropped`, checked by `require_history`), the
predecessor `drop-superseded`, each dropped packet `parked` with its candidate
cleared, its reservations kept and a `packet-dropped` row naming the reason
and candidate. The next tick prepares the successor from the submitted commit
and resumes the session; its handoff, publication and settlement cover the
kept packets only. A dropped packet holds its families until an operator runs
`retry editor`, `supersede` or `release-parked`; the driver does not continue
it as a provider-stopped editor.

## Consolidated supporting flows

This document owns the current optimistic executor design. The earlier focused
documents remain as historical detail, but they no longer define separate
active systems.

### Campaign ledger

A campaign's events stay in the legacy coordinator's `events` table. Its state
lives in one `optimistic_campaign_ledger` row per owner prefix: the approval
event and digest, cards charged, cohort count, the latest intent and whether it
is open, and the last event folded. An approval, intent, completion or
withdrawal is validated against that row when it is appended, with the checks a
full replay makes, and the row changes in the same transaction. A tick reads
the row and the campaign's highest event id. Events written past the row are
folded with the same checks, so a write that bypasses the ledger and breaks an
invariant still stops the campaign. A campaign without a row is replayed once,
on its first tick. The hold on any unclosed intake intent reads two partial
indexes instead of retained manifests.
`card-agent-optimistic-campaign.py --database STAGING --legacy LEGACY audit PREFIX`
replays the whole history and exits 1 unless the ledger matches; ticks never
replay. On a synthetic coordinator with 1,000 cohorts and 180 KB manifests, a
held tick fell from about 10 CPU seconds to about 0.02. The 16,000-card and
1,000-cohort approval bounds existed to cap that replay. They are now sanity
limits of 64,000 cards and 8,000 cohorts, so one campaign can cover the whole
corpus of about 32,000 cards.

### Reassessment and current-base grants

Retained investigations are reassessed against the accepted base with exact
source, tree, authority, and historical-spend bindings. The result proposes
fresh assignments without authorizing admission. See the archived
[reassessment design](card-optimistic-cutover.md#reassessment-and-current-base-grants) for the original proof
construction.

### Authenticated reassessment admission

Only a registered, terminal, independently stopped decision attempt may cross
into staging. Admission preserves the exact proposal, resource receipt,
ownership fence, and current authority. The prior
[admission design](card-optimistic-cutover.md#authenticated-reassessment-admission) records the full
failure matrix.

### Trusted local reassessment transport

The standalone Mac reassessment wrapper was removed with the reviewed-packet
cutover. Packet review now performs the decision and any permitted foundation
edits in one worktree and one model turn. Final handoff verification accepts
both ordinary retained candidates and checked editor-draft escalations as the
reviewer's immutable seed, with the exact seed digest and history order bound
to the completed packet-review receipt.

### Cross-policy migration

An executor-policy change may retain only quiescent, older-generation path
claims. It revalidates the proposal on the new executor and requires explicit
current-authority approval without renewing model or card budgets. See the
archived [migration design](card-optimistic-cutover.md#cross-policy-migration).

### Retained investigation transfer

Transfer moves the approved lineage into the optimistic coordinator without
rewriting legacy jobs, attempts, claims, or spend. Its original contract is
preserved in the archived
[retained-transfer design](card-optimistic-cutover.md#retained-investigation-transfer).

### Idle cache recovery

Cache recovery removes only recorded idle build-cache paths after checking
process ownership and active pipeline state. It remains an operational
recovery path, described historically in
[cache cleanup](card-optimistic-cutover.md#idle-cache-recovery).
