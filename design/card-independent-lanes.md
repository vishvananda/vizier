# Independent card pipelines

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

Progress: schema 20 and initial live lanes deployed; progress and publication
validation remain in progress.

Parent: [Global card queue](global-card-queue.md).
This supersedes the single frozen-batch admission scope in
[rolling publication](card-independent-lanes.md) and [worksets](card-independent-lanes.md).

## Required outcome

Assignment correction v2 allows one replan per independent semantic rejection,
not per epoch. Changed editor feedback cannot reset that allowance; the existing
six-review epoch ceiling remains. Historical v1 packets and receipts stay intact.
Draft handoff checks the matching review and applied supervisor receipt.

Editors implement their assigned replacements on the green base. The coordinator
integrates retained sibling candidates and runs combined validation. Planners
must not require editors to import sibling files outside their grants.

Each lane can plan, admit, edit, validate and repair on its own pinned baseline.
A card or foundation failure pauses that lane or assignment, not the other
lanes. Keep one SQLite database, global card/mechanic ownership, the existing
worker transport and validation tools, and one publisher to `origin/main`.

Separate worker worktrees did not provide this isolation. The old canary has
one `current_base`, requires one frozen epoch, joins editors before admitting
a repair, and revokes the whole queue on failure. Starting another copy of
that coordinator would create competing authority rather than another lane.

## Scope

Start with two lanes, with a configured ceiling of three. Give each lane one
bounded cohort and one speculative next cohort. Keep a global in-flight card
limit so adding lanes cannot multiply the existing 24-card horizon. Preserve
the global model, build-slot and validator limits; a lane does not own another
full set of processes or caches.

Group jobs by shared mechanic and exact ownership, not by expansion or model.
One lane owns a foundation and its consumers. Claim-disjoint jobs from another
set can fill another lane. Keep Astra/xhigh for shared semantic work and its
delegated compatibility decisions; keep Luna/max for admitted consumers and
bounded leaf work.

## Durable state and authority

Add explicit lane records and job/epoch membership to the existing database.
Keep job JSON, source snapshots, candidate bundles, model receipts and attempt
identities unchanged. A lane records its pinned base, active epoch, phase,
pause reason, generation and coordinator ownership. Retain transitions as
events. The dashboard must show each lane's baseline, current job and wait
reason, as well as the aggregate cost and card totals without duplication.

One parent coordinator may schedule several lane controllers. Its authority
protects the database and global resource allocation; it must not imply one
global admission phase. Keep an explicit global emergency pause for operator
requests or compromised infrastructure. Normal semantic failures affect only
their lane. Neither a model nor a lane may grant itself a new budget.

Admission uses a short SQLite transaction to check source, lane generation,
baseline, receipts, dependencies and global claims. Do not wait for disjoint
leases to finish. A conflicting grant waits for that owner or goes back to
Astra for a consolidated assignment. It cannot steal a claim from a live edit.

### Third-lane activation

Expand the existing parent from two lanes to three through a checked bootstrap.
Keep its six model slots, two validators, 24-card horizon and 24-cohort total.
The operator supplies a new lane identity and approves at most eight initial
cards from already published, source-approved inventories. The helper must
check the clean executing workflow commit and its retained upgrade chain.

The admission transaction must compare the current parent/base, source
receipts, card history, claims and remaining capacity against the prepared
manifest. It then changes the lane ceiling from two to three, creates the new
lane's first generation, charges one cohort and admits its disjoint packets.
Replaying that manifest must spend nothing. A peer publication or capacity
change requires a new plan; it must not pause peer work.

The new lane owns its bootstrap receipt. It must not borrow a peer's publication
identity, standing policy or retry allowance. Activate its own bounded packet
policy for later cohorts through the existing policy helper; those admissions
still spend from the same parent-wide total. Retain A and B's original
generations, claims, failures and policy spend.

Before deployment, test normal editor and validator admission with one peer
held and another live, duplicate/concurrent apply, rollback, authority tamper,
publication and capacity races, and the new lane's subsequent refill. Deploy
the workflow through a drained same-parent upgrade. Rehearse against a private
database snapshot before the live bootstrap; keep the publication count
unchanged until the trusted publisher supplies a completion receipt.

A lease belongs to its lane and generation. A lane stop fences only its own
executions and late deliveries. The trusted worker selector must reject a job
from another lane even when a caller supplies its identifier. A controller
restart resumes the recorded phase and attempts; it does not reset them.

## Baselines and publication

1. Pin a lane to an accepted green base when admitting its cohort. Keep active
   editors on that base while another lane publishes.
2. Produce and review the lane's integration candidate on its own branch.
   Record readiness independently of the main publisher's availability.
3. The single publisher selects a ready lane and records the expected main SHA.
   If main advanced, reconcile this complete cohort once against that SHA,
   using deterministic replay for unaffected work and Astra for semantic
   overlap or shared-owner consolidation. Re-run affected proof, exact-tree
   review and the final production gate on the actual delivery tree.
4. Push with the existing compare-and-swap checks and retain the receipt. A
   moved remote ref makes this publication attempt stale; it does not pause
   other lanes or rewrite their baselines.
5. Advance only the published lane at its next admission boundary. Check its
   waiting consumers against the new foundation. Other lanes retain their
   pins until their own publication/admission boundary.

Do not schedule model rebases for each unrelated delivery. Keep bounded
candidate refresh generations and one recorded reconciliation at a time per
cohort. Park a cohort that exhausts its allowance and continue other lanes.
Retain old engine tuples when Astra's compatibility decision requires them.

## Implementation sequence

- **L0: restore.** Correct the missing MTG wire-codec grant, retain both older
  decisions, restart the existing run, and observe multiple real editors.
- **L1: lane state.** Add lane identity, membership, local pause/generation and
  recovery invariants. Migrate legacy history into one lane without changing
  receipts. Test atomic assignment and global ownership conflicts.
- **L2: independent dispatch.** Extract reusable phase operations from the
  monolithic canary loop into lane controllers. Scope intake, repair admission,
  model selection, validation and failure cleanup to the lane. Preserve one
  shared scheduler and global resource bounds.
- **L3: publication.** Separate lane readiness from publication; make the
  existing epoch builder/reconciliation and trusted publisher consume exact
  lane delivery records. Serialize only final integration/publication work.
- **L4: visibility and cutover.** Show lanes near the top of the dashboard.
  Exercise the whole driver with deterministic subprocesses, then stop new
  legacy leases, let live attempts finish, back up SQLite and move the retained
  foundation into lane A and disjoint work into lane B. Do not migrate live
  attempts or spend fresh retries to perform the cutover.

Primary code seams: `card_agent_store.py`, `card-agent-canary.py`,
`card_agent_staging.py`, the workset dispatcher/claim/admission helpers,
`card_agent_epoch_repair.py`, `card-agent-bridge.py`, coordinator claims,
`card-agent-epoch.py`, epoch build/reconciliation, `card_agent_rollout.py`,
publisher receipts and dashboard queries. Add focused lane modules instead of
adding another branch of behavior throughout the large coordinator script.
Do not implement SQL text rewriting, hidden connection filtering, cloned
databases or a second model executor to simulate lane isolation.

## Required tests

- Hold lane A in foundation planning, repair, failed validation and parked
  states in separate runs. Lane B must admit jobs, run editors, validate and
  publish in each run. Run C as well before raising the live lane limit.
- Advance main through B while A edits. A's base and receipts remain unchanged;
  A reconciles once when ready, and its delivered tree gets fresh review.
- Reject duplicate Oracle/semantic/path ownership across lanes, unpublished
  cross-lane dependencies, wrong-lane leases and stale generation uploads.
- Stop or crash A while B's editor and validator are active. B's leases and
  results survive. Restart A without a new attempt or repeated model charge.
- Race two ready publications. Only the expected-main winner may push; the
  other remains ready for bounded reconciliation, without a global pause.
- Enforce the shared model, Cargo, validator, disk and in-flight-card limits.
  A waiting heavy gate must not prevent another lane from doing model work.
- Preserve legacy histories, accepted deliveries and retained compatibility
  approvals through migration and rollback. Sum each attempt's cost once.

Do not label this complete based on multiple visible workers alone. Retain a
live example of one blocked lane alongside a successful unrelated delivery.

## Implementation record — September 8

Development stays in `codex/drk-fem-combined-20260907`; live recovery stays on
`codex/card-recovery-20260908`. The live R13 run drained its editors, then paused
when Thelon's replacement needed an omitted compatibility-test grant and its
one replan was already spent. Apprentice Wizard passed independent validation;
Hymn to Tourach retained a candidate with a Clippy failure. Do not reset either
history to prepare lanes.

Implemented and tested locally:

- Schema 20 records lane membership without changing worker envelopes. Lane
  pause, generation fences, source pins, global ownership and the shared
  24-card horizon are explicit database checks.
- Intake, model claims, repair and semantic review use exact lane membership.
  Validator heartbeats and completion also require the exact validation ID;
  reusing a fixed worker slot cannot authorize an older result.
- Intake has a per-lane card budget as well as the shared horizon. Closing
  admission still collects existing reviews and dispatches queued work. An
  exhausted smaller cohort can freeze without waiting for unavailable cards.
- The parent polls lane controllers while sharing Luna processes, validator
  slots and one heavy integration slot. A pending semantic review returns a
  retained checkpoint instead of occupying that slot while waiting for Astra.
- Acceptance holds verified candidates and claims. Only the trusted Git push
  receipt permits promotion and release. A published peer does not change an
  active lane's baseline. Cohort reconciliation is bounded to one recorded
  target and receives fresh final-tree proof.
- Dashboard execution attribution comes from membership records. Older schema
  snapshots remain read-only and omit the lane display.
- The launcher and coordinator share dependency, workset receipt, baseline and
  ownership eligibility. A blocked high-priority job cannot repeatedly consume
  launch slots ahead of a ready peer.
- Adoption has separate plan/prepare and activation boundaries. Preparation
  compares a full SQLite snapshot, assigns explicit complete receipt/job/epoch
  closures and leaves leasing paused. Activation authorizes an exact clean
  script-only executor upgrade under the coordinator lock. It preserves each
  lane's source pin and local pause; it does not authorize publication over a
  moved main branch.

`test_card_agent_lane_runner.py` runs the trusted publication command in a real
subprocess against a disposable Git remote: one lane pauses on a foundation
error, another publishes, and the first retains its original base and
generation. This is a local integration check, not the required live result.

The prepared-cohort entry point is `scripts/card-agent-lanes.py`. It requires an
existing running parent authority and explicit lane membership; it does not
adopt a legacy run. Without `--publish`, accepted cohorts retain their claims
at the ready boundary. Its `--help` documents the required state, slot and
publisher ledger paths. `scripts/card-agent-lane-publish.py` is the trusted
leased publication subprocess, not a model tool.

Remaining operational checks:

- The adoption and activation rehearsal passed against copied R15 history,
  followed by the backed-up live schema 20 cutover below. Next-cohort admission
  must preserve old memberships and use the checked publication boundary
  described below; do not silently drop old members.
- Exercise controller restart and publication receipt recovery. Existing
  `building` records lack durable process-tree ownership. Report an unknown
  owner instead of inferring death from elapsed time or freeing its slot.
  Automatic orphan recovery needs a retained proof that detached gate
  processes have also stopped; model editing and validation may continue.
- Resolve an ambiguous retained Git intent before another publication. A
  remote move before intent creation is safe to reconcile; a move after
  intent creation must not be treated as permission to ignore that intent.
- Retain the blocked-lane/unrelated-delivery example on Ralph. The 175 distinct
  shutdown, dispatch, lane and legacy regression checks passed before cutover;
  run the focused additions before upgrading the active executor again.

## Recovery boundary — September 9 UTC

Thelon's one-use scope amendment adds `state/merkle_hash.rs` and two exact hash
witnesses. Its repair identity, original obligations, compatibility decision
and attempt counters remain unchanged. The original Astra result omitted a
redundant compatibility field; checked host recollection supplied the already
retained decision. Original output, transcript, failure and failed attempt are
preserved with a separate recovery receipt. No second model run was used.

R14 then stopped because another writer advanced `origin/main`. R15 permits
the already-admitted repair and claim-disjoint overlap work to finish on their
pinned base before checking remote main. It still stops before new epoch
preparation, acceptance or publication when main differs. Do not describe that
boundary as an engine failure or reset candidate history to cross it.

Hymn's candidate continuation failed before model execution because its unused
authorization named an earlier executor. Keep that preparation failure and
candidate. Rebind only at a checked quiescent boundary; an approved workflow
upgrade should carry unused authorizations forward explicitly, not through a
generic claim-time ancestor exception.

## Live cutover — September 9, 02:45 UTC

Both execution checkouts are pinned to `863034cb1`. The parent
`lanes-live-r15-3fef295e` runs `card-agent-lanes.py` without `--publish`.
The rehearsal used a SQLite backup of stopped R15, exercised schema migration,
explicit adoption and activation, and preserved lane A's local pause. The live
schema-19 backup passed `integrity_check` before the same migration. Manifests,
activation proof and backup are retained under Ralph's queue root in
`lane-cutover-9082bHTo/`. No main branch or game backend was changed.

- **A:** epoch 0005 and Thelon's original review/repair chain. Its amended
  attempt found three additional in-flight owners outside the grant. The
  scope allowance is exhausted; it remains paused with all attempts intact.
- **B:** Aeolipile and Apprentice Wizard's verified candidates, plus Hymn's
  exact unused candidate continuation. Its failed attempt 3 never started a
  model; the approved rebind names attempt 4 and the unchanged candidate g1/v2.
  All 36 explicit work, review, source and history memberships were retained.

The first live polling run exposed two migration/process defects. Hymn was
queued with a valid authorization but its workset still carried the earlier
preparation failure's parked status. Materialize only the admission already
authorized by its exact rebind; do not grant another retry. Separately, an
unissued Dust to Dust intake waits for a claim held by the cohort it prevents
from freezing. Once admission is closed and all admitted work and reviews
settle, defer blocked **unissued** intake with its full receipt and membership.
It still consumes this generation's admission budget. Reconsider it only at
an explicit later-cohort reconciliation, not by refilling the same generation.

The dashboard at port 8840 uses the lane-aware snapshot reader. An open lane is
not evidence of progress: retain actual editor, validation and publication
receipts before declaring this increment complete.

### Verified recovery and resumed integration — 03:11 UTC

The exact workset restoration passed its read-only check before changing only
Hymn's parked admission. Attempt 4 ran with Luna/max on executor `863034cb1`,
delivered candidate g2 (`a6133604bee276173b557c3d90ae745e8da840f8`), and passed
independent validation g2/v1 at 03:09:36 UTC. No retry allowance was reset.

Disk admission also exposed an omitted cache profile: Cargo's `fast` profile
inherits `dev`, but cleanup listed only older profiles. The locked cleanup now
includes `fast`, preserves release builds and evidence, and passed 23 resource
and cleanup checks. Both idle fast caches and two debug caches were reclaimed
as needed; none belonged to a live validator. Rebuilding them needs no source
or receipt recovery.

After validation drained, a fresh SQLite backup passed its integrity check.
The checked same-parent upgrade moved both execution checkouts to `ae1c8a289`
without changing lane generations, bases or local pauses. The three Mac Astra
listeners restarted while leasing was paused. Ralph's `vizier-card-lanes-r2`
service now runs with `--publish`. Lane B deferred unissued Dust to Dust intake
with an audit receipt and formed epoch 0006 from Aeolipile, Apprentice Wizard
and Hymn. Focused integration checks are running; this is **not** a publication
receipt yet.

The newly active workflow also records a durable global pause before cleaning
up an infrastructure-failed parent. It keeps the original error and any earlier
operator pause reason, so a dead coordinator cannot leave new leases open.
Its 52 lifecycle regressions pass. External-main publication has 93 publisher,
lane and builder checks, including a real disposable remote advance, fresh
rebase/review/gate receipts, a compare-and-swap race, and post-push recovery.
The exact main observation never becomes an admitted green baseline by itself.

### Bounded fresh-cohort continuation

With publication enabled, a published lane can advance exactly once to the
parent's accepted delivery and open a fresh generation. The transition checks
the completed publisher receipt and settles that lane's jobs, reviews, builds,
refreshes and owned child processes. Peer heartbeats and leases do not invalidate
it; a changed accepted parent base does. Ordinary batch admission still checks
source pins, dependencies, card capacity and global claims.

The parent's retained `target_epochs` also bounds opened cohorts. A durable
initial reservation counts retained unpublished generations, including paused
lanes; each later generation spends one reservation atomically with its base
advance. Failed or empty cohorts do not refund this allowance. On successful
target completion, or exhausted reservations with all nonpaused cohorts settled,
the parent exits normally with leasing paused and authority and lane pauses
retained. A paused cohort can therefore leave fewer successful publications than
the target; it cannot create replacement attempts by restarting the parent.

Only currently eligible, unassigned sources with no prior workset review can
open a new cohort. Old memberships, receipts, parked intake and retry budgets
are never moved or reset. An empty fresh pool records one stable held result
without incrementing the generation. Fresh sources with ownership or dependency
conflicts wait for those conditions to clear instead. Reopening old sources or
changing inventory pins remains a separate explicit reconciliation.

### Deployed continuation and storage hold — 03:46 UTC

Both clean execution checkouts now use `0f3f7ed68`. The globally paused,
quiescent same-parent upgrade has a retained manifest at
`lane-cutover-9082bHTo/workflow-upgrade-0f3f7ed68.json`; the preceding SQLite
backup passed its integrity check. No lane base, membership or card retry
allowance changed. The three local Astra listeners restarted on this version.

Lane B reached a real local Astra/xhigh semantic review while A stayed paused.
Review `review-e462485dc5750a062fd99d194c07fc29` requested a narrow repair:
Hymn's compliance case executes a locally defined substitute instead of the
catalog card. This is a card-witness defect, not evidence of a production rules
failure. Its retained decision must flow through the ordinary repair path.

Ralph's root filesystem continued filling while Vizier was quiescent. Idle
compiler/dependency cache cleanup and relocation of the integration cache to
tmpfs recovered space, but another drop below the 8 GiB admission reserve
stopped `vizier-card-lanes-r3` before a new build or model attempt. The improved
failure path retains the operational report and pauses global leasing with the
actual capacity reason; B's review and candidates remain intact. The retired
rehearsal checkout was removed, not its SQLite backups or audit manifests.
Do not remove unrelated workloads or acceptance evidence to cross this limit.

The continuation additions passed 24 lifecycle checks, 13 continuation/CLI
checks, and the retained older-review-build regression. The investigation
dependency fix passed 129 checks; infrastructure reporting and epoch builds
passed 19. Before these additions, the combined lane suite passed 180 checks.
These are workflow tests, not a successful live card publication. Fresh serial
foundation intake still needs the checked reassessment described in the
[intake audit](card-independent-lanes.md#fresh-source-and-packet-admission).

### Capacity recovery and repair handoff, September 9, 05:19 UTC

The user freed disk space. Ralph now has 25 GiB free on its root filesystem,
and the integration cache remains on tmpfs with 34 GiB free. We resumed global
leasing and restarted `vizier-card-lanes-r3` at 05:05:20 UTC on the unchanged
`0f3f7ed68` executors. A retains its pause, claims and exhausted repair budget.

B restored its retained review checkpoint. Supervisor
`supervise-foundation-v2-50ae53f9c17cc5bb55313b0ba4009c9f` completed at 05:11:25
after 14 Astra/xhigh requests. The controller admitted repair
`repair-aa7ec111cf1f7712aff1c7ef9822aa44` at 05:11:28, and local Astra listener 2
started it at 05:11:36. The repair covers Hymn's catalog-card/runtime witness;
Aeolipile and Apprentice Wizard keep their candidates. The editor reached its
case checks. Independent validation and publication still remain.

Commit `1aa591e5f` adds an early catalog-instance check for assigned card cases.
It uses the compliance parser, allows ordered-zone instances and supporting
fixtures, and catches the missing official-card witness before Rust builds.
Eleven focused tests, 100 workflow tests, 12 canonical-source tests, six
foundation-evidence tests and three retained-evidence tests pass. An audit
found a named instance across the linked cases for all 483 verified support
records in the development checkout. This guard awaits a quiescent executor
upgrade; the running repair keeps its original tool version.

### Failed-candidate routing, September 9, 05:40 UTC

Hymn's repair produced commit `2bfd60e68a997cb956fe5054de5634f25485a040`
after 64 Astra/xhigh requests. Its scoped checks passed. Independent validation
`repair-aa7ec111cf1f7712aff1c7ef9822aa44:g1:v1` then failed on two Clippy
diagnostics in the new runtime test: `needless_pass_by_value` and
`semicolon_if_nothing_returned`. The candidate, validation and diagnostic
artifact `a9a69c3df1c61df453ac07c8a2ce9b604df620ba4d1ff38e61b0ff1aaaa630e6`
remain retained. Neither automatic retry counter had been spent.

The controller incorrectly routed this candidate-bearing failure to the
candidate-free repair planner. That planner correctly rejected it and B
paused. The fix must restore the failed candidate through one counted edit
retry, with the unchanged assignment, claims, lifetime and failed validation.
It must not relax the candidate-free planner or reset the validation counter.
At 05:49 UTC we paused leasing and stopped the idle parent for the workflow
update. No editor, validator, build or publisher was interrupted. The SQLite
backup `lane-cutover-9082bHTo/queue-before-failed-candidate-upgrade-20260909.sqlite`
passed its integrity check. A retains its original pause and exhausted budget.

### Counted retry deployed, September 9, 06:05 UTC

Both clean executors now use `a0339735864ae7a107ca98a3c86b9d3a259c2838`.
The same-parent upgrade receipt is
`lane-cutover-9082bHTo/workflow-upgrade-a03397358.json`. It changes only workflow
scripts and documentation. Seven new retained-retry tests and 35 existing
retry/draft regressions pass; 12 parent/upgrade tests also pass. No engine base,
source pin, accepted card or production deployment changed.

We resumed only B's routing pause and global leasing, then restarted R3.
Retry event 9514 spent its first automatic edit retry; event 9520 issued the
retained draft to attempt
`repair-aa7ec111cf1f7712aff1c7ef9822aa44-b0b353b108fc47aca0183d97b883f052`.
Local Astra/xhigh actually started, called `draft-notes` and received both
Clippy diagnostics. Candidate g1, its failed validation and lifecycle remain
unchanged. The replacement still needs independent validation and publication.

A concurrently started park-only review
`lane-retire-f02b665b6ec354aa2231537a99a4df25`, bound to all 84 retained claims.
This does not resume Thelon or release ownership. A checked retirement and a
separately counted fresh cohort remain prerequisites to reusing the lane.

### Fresh A cohort and B policy evidence, September 9, 10:11 UTC

Astra approved A's park-only disposition at 06:10:51 UTC. We checked the
retained job/attempt process identifiers on both hosts before applying it.
Audit `4c45b0eaf62ee3a8f669252bb01bf79cad24017cead2282b599399eb75caefd4`
records the release of 83 non-Oracle claims and retention of Thelon's Oracle
tombstone. We preserved the attempts, candidates and failed epoch evidence.
A2 became an empty fenced generation; its original cohort charge remains.

Hymn's retry produced `fbe248fbb33faa44fae304ce935e09661a136e73` and passed
independent validation. Semantic reviewer `review-5f208069a30495e4c2d6e6489e413287`
found no blocking card defect, but requested operational-owner evidence for
the six-file test-budget change in its combined tree. B paused after build 4
restored that decision. Retained event 7284 and the September 8 cutover note
contain the earlier owner approval. The next fix must deliver that evidence
to an unchanged-target review without expanding the card editor's grant.

We installed workflow-only commit `79606140e` on both clean executors after a
quiescent backup and upgrade. The backup and manifest are
`lane-cutover-9082bHTo/queue-before-fresh-cohort-upgrade-20260909.sqlite` and
`lane-cutover-9082bHTo/workflow-upgrade-79606140e.json`. At 10:09:55 UTC,
`open_fresh(..., 'A', 2, ...)` opened A3, charged one new cohort and left 21 of
the parent's 24 cohort reservations available. It preserved B's pause.

R3 then queued `workset-batch-467c43b3f6411795f4ba23c8`. Local Astra listener 2
leased it at 10:10:27 to prepare Season of the Witch, Dance of Many, Goblins of
the Flarg and Mana Vortex. This confirms fresh intake can run while B awaits
its separate policy-evidence handoff. The fresh-intake slice passed 119 focused
tests; retirement/reopen passed 37, and retained retry handling passed 44.

### Intake encoding and missing policy evidence, September 9

A3's first review parked its four cards: Season of the Witch needs historical
attack-eligibility state; the other source needs linked copy-token lifecycle
foundations. These are review outcomes, not implemented cards. A still had
eight cohort slots, but preparing Goblin Rock Sled repeatedly failed before
enqueue. The source contained Unicode text: the packet hashed ASCII-escaped
JSON while its artifact writer emitted UTF-8 JSON. No review had been leased.

New source artifacts must use the same canonical bytes as the existing review
digest. Keep the old unregistered staging file and every registered receipt;
do not change existing hashes. Record a deduplicated lane diagnostic when an
enqueue fails so repeated preparation failures are observable.

B's policy-evidence continuation is separate from a card repair. Bind one
additional review to the unchanged frozen target, selected candidates, claims,
passed checkpoint and prior owner-review receipt. Include the exact six-file
policy patch and original owner-approval evidence, without extending the card
editor's grant. Recheck the ticket inside the enqueue transaction. A second
owner-review still stops; an operational failure before enqueue does not grant
unlimited replacement builds.

We drained and stopped R3 before updating either executor. The backup
`lane-cutover-9082bHTo/queue-before-source-policy-upgrade-20260909.sqlite`
passed its integrity check. No editor, validator, builder or publisher was
interrupted; candidate histories and both lane budgets remain intact.

### Both lanes resumed, September 9, 10:31 UTC

Both clean executors use `85b2ed41a6cc7af031e30ae8057d8568fc0f2daf` under
`lane-cutover-9082bHTo/workflow-upgrade-85b2ed41a.json`. The source fix passed
95 focused tests; the evidence continuation passed nine focused tests and its
existing lane, semantic-review, policy and supervisor regressions. Eight
workflow-upgrade tests also passed.

The new evidence ticket is
`745159a1a223ad4abc3646ab2e3f13a41ff2ed93fd3be48919cb305a5e0306a3`.
Its approver is `codex`, acting on the user's unblock request; the original
test-policy approval remains attributed to the actual owner and event 7284.
B build 5 restored its checkpoint and enqueued
`review-5272acb57cd973b68d7025f28383f55c` at 10:30:48 UTC. It did not rerun
the already-passed checks. Acceptance and publication still need to finish.

A enqueued `foundation-review-f5d4098f1ecb070304e6cde1` for Goblin Rock Sled
at 10:30:47 UTC. Local listeners 1 and 3 then leased A and B respectively;
both produced fresh model/tool activity. Global leasing and both lane-local
pauses are clear. The parent service invocation is
`9a08b1d57cbe450dad8f35bd514d472d`. No production deployment, engine baseline
change, source-pin change or change to the user's main worktree accompanied the
upgrade.

### The next handoff: parked intake and automatic repair

A's Goblin Rock Sled review parked the source because it needs all nine
serialized boundaries already allowed by foundation authority v2, while the
packet validator allowed only eight. Commit `691af7070` makes that complete
set representable for Astra typed foundations, with the existing exact
authority and proof checks. Seventy unique focused tests passed. The park
remains retained and spent; the fix does not retry Goblin Rock Sled.

A3 remains open at five of twelve attempted cards. Sequential intake can use
the remaining capacity for distinct unreviewed sources after exact terminal
parks or refusals. It must stop on a planned, admitted, failed or unresolved
foundation decision. Prior packets and receipts remain unchanged; no new
generation or review-budget reset is needed. Seven other source groups were
disjoint from B's active repair at 10:46 UTC.

B's evidence review accepted the timing-policy approval and verified the
24 paired characterization exports. It found a real Oracle round-trip gap:
the source-sacrifice renderer can emit `It deals ...` for two differently
chosen damage targets, but that compiler grammar accepted only `This creature`
or `This artifact`. The existing supervisor automatically admitted repair
`repair-ef50ba98f5896a1a0a9c53c1e413b0a5`; its local Astra editor started at
10:45:49 UTC. It preserves the other two selected candidates.

The characterization helper hash names the trusted workflow helper, not the
older helper inside the pinned engine target. Those hashes legitimately
differ here. Retained source/tree/export evidence verified exactly; future
packets should make the producer/helper distinction explicit. No proof
regeneration was needed solely for that difference.

Commit `b941c1a53` rejects automatic repair planning at six used reviews,
because both repair and survivor quarantine require a next semantic review.
Five remains allowed, and separately authorized owner continuations retain
their existing behavior. Six focused tests passed. B currently uses three
of the ordinary six-review total, including its evidence-only review.

### Sequential intake deployed, September 9, 11:15 UTC

Commit `fdd80f187` allows another distinct foundation decision after every
prior decision in the cohort is an exact collected park or refusal. It keeps
one pending foundation review per lane, two shared, the twelve-card cohort
limit and the twenty-four-card horizon. Planned, admitted, failed or unresolved
decisions stop intake. Existing one-decision packets remain valid, and no
parked source gets a retry. Sixty-eight focused tests passed. A rehearsal
against an isolated live SQLite backup enqueued Blood of the Martyr, advanced
A's reservation from five to six and preserved the old Goblin receipt and B's
active lease. The temporary worktree and database copy were then removed.

Aeolipile's editor completed its five assigned compliance cases, Oracle
round-trip/cardpack checks and final candidate handoff. We drained and stopped
R3 before upgrading both clean executors to `fdd80f187`. Backup
`lane-cutover-9082bHTo/queue-before-sequential-intake-upgrade-20260909.sqlite`
passed its integrity check; the exact upgrade manifest is
`lane-cutover-9082bHTo/workflow-upgrade-fdd80f187.json`. No active attempt was
interrupted, and no engine baseline or source pin changed.

Leasing resumed at 11:14:49 UTC under service invocation
`ac49f84eff06496f9669597051144dd6`. Ralph started independent validation
`repair-ef50ba98f5896a1a0a9c53c1e413b0a5:g1:v1`; local Astra started
`foundation-review-70efb9b2542feaa489d7dedd` for Blood of the Martyr in A3.
Both showed actual process/model activity, not merely pending leases. The
dashboard was restarted with the updated semantic-review labels. Global
leasing and both lane-local pauses are clear; independent validation,
semantic acceptance and publication are not yet complete.

### Recovered planning output and upstream failure, September 9, 12:30 UTC

Both executors now use `e4ba0ec8c36bfc4e0d70f8aa0c755bb949312cc0`.
We drained R3 and retained the integrity-checked backup
`lane-cutover-9082bHTo/queue-before-foundation-output-recovery-20260909.sqlite`
before applying its exact workflow upgrade. Engine base `0cd05d8ac` and
source pins remain unchanged.

A's foundation planner returned a valid original proposal. The old validator
counted appended compatibility metadata against the author-text limit and
spent the remaining execution time on correction. The fixed validator bounds
those fields separately. The recovery helper verified the original result,
transcript, failed state and correction output by hash; it registered the
original proposal without rerunning the model or rewriting the failed attempt.
Seventy-nine focused recovery and admission tests passed.

The shared local Astra/xhigh listener started Blood of Martyr at 12:18 UTC.
It returned `needs_review` after 323 seconds with no patch: the grant omitted
the trigger invocation owners needed to preserve context across suspended
damage evaluation. Workset event 10371 records the terminal park. Its claims
remain held. Follow up with scope-discovery coverage and checked terminal-park
claim release; do not replay this spent source as a fresh card.

B's build 8 passed its gate and semantic review for Aeolipile, Hymn to Tourach
and Apprentice Wizard. Build 9 reconciled onto observed main `87e2b9497`, then
failed its first focused check: main declares `SCENARIO_CREATE_SCHEMA_VERSION`
without a compatibility-ledger owner. The isolated two-file correction
`362b55686` adds that owner and a regression; 35 architecture tests and the
architecture check pass. Main and B's failed history remain unchanged. The
same-observation recovery is under test. It must rerun post-rebase checks,
characterization, exact-tree review and the gate, within B's existing budget.

The deployed builder now reuses a verified accepted-tree gate before its
first reconciliation. It still validates the rebased tree. Twenty-four
observation and builder tests passed, including corrupt-proof and stale-build
rejection.

LEG/ICE catalogs and the first eight disjoint parsed-card assignments are
staged on `codex/queue-source-baseline-20260909`, not main. The staged full
correctness run also reaches the upstream missing-owner failure. Initial
source admission requires a real accepted publication containing those
catalogs. The checked follow-on packet helper filters prior Oracle history
before batching; a standing automatic refill policy remains to implement.

### Terminal settlement and B correction started, September 9, 12:47 UTC

Both clean executors use `10c4ef9611aa2c5c5f7a2aeb4f6d044fdf7fae2b`.
R3 drained with no live attempts, validators, builders or publishers. The
backup `lane-cutover-9082bHTo/queue-before-terminal-settlement-upgrade-20260909.sqlite`
passed its integrity check. We applied the exact upgrade manifest
`lane-cutover-9082bHTo/workflow-upgrade-terminal-settlement-20260909.json`
and restarted the three idle local listeners.

Blood of Martyr's permanent-settlement manifest is
`lane-cutover-9082bHTo/blood-terminal-settlement-20260909.json`, digest
`806f94cafaaf7cafe2312173d3392c899d1282aca73bb32e115716bec122fe98`.
The apply transaction released 81 non-Oracle claims and retained its single
Oracle tombstone, original planned verdict, failed editor result and budgets.
A3 still reserves six attempted cards. Six settlement tests and 21 admission
regressions passed, including future distinct intake and rejection of the
same spent source. The normal coordinator cycle now performs this settlement
for eligible terminal uploads; infrastructure failures and candidate histories
need their existing recovery paths.

B's correction ticket is
`3e35da5d1cce4225314fb0c8c1d81c5a886138fb7118d6d0a84a308188b3c642`.
It retains the four used reviews and grants one corrected-tree review within
the existing six-review ceiling. Ten correction tests and 52 workflow
regressions passed, including wait/resume through normal acceptance.

R3 invocation `053cd50f2911463b9905506300fcc107` started build 10 at
12:46:43 UTC. It restored the accepted predecessor, rebased onto the same
observed `87e2b9497`, applied the two-file correction, and entered focused
validation. Global leasing and B's pause are clear. A has an explicit
temporary hold so fresh foundations cannot acquire the metadata owners during
B's correction. Resume A after B publishes. Acceptance and publication remain
unproven; main and the accepted engine/source baseline are unchanged.

### September 9: corrected-tree gate failure

Astra approved review `review-e1f2511bbdd57dfd6006952dadae5152` for tree
`1564ca9a6adfb15ad765273f0b876068d3024f2c`. Build 11 restored it and ran the
full gate. The new-main inventory test
`simultaneous_production_loss_returns_both_original_stakes` failed at
`valid inventory: Definition`: its fixture treats numeric catalog index 341
as a land. Card additions invalidate that assumption. Retain all settlement
assertions and choose the fixture's card by identity instead.

The restored-reconciliation failure path incorrectly bisects candidates on
the old frozen base, which lacks the failing test. The fix records
`reconciliation-required` with zero subset gates. Ordinary frozen-base
failures still use bounded bisection. The failed exact-tree gate remains
authoritative; this classification neither attributes a card defect nor
permits publication.

A's broad hold was replaced with two owner reservations for
`policy/compatibility-versions.json` and
`scripts/tests/test_card_scale_architecture.py`, owned by
`metadata-correction-epoch-0006`. The retained correction checks passed before
and after reservation, and A3 resumed. Release these reservations when the
correction is settled; leave candidate, attempt and Oracle history unchanged.

The reviewer also questioned why the characterization helper hash differs
from the engine tree. Read-only verification confirmed the proof used the
trusted executor's helper at `10c4ef961`, and all 24 paired exports match.
The exporter template and normalization are unchanged. Future review evidence
should identify and retain that workflow tooling separately from the engine
under review, without reissuing old reviews or weakening proof checks.

### Exact fixture repair started, September 9, 13:48 UTC

Both clean executors now use `743e651cb59969996c32978be8200f2e8267deaa`.
The queue drained without interrupting work. Backup
`lane-cutover-9082bHTo/queue-before-reconciliation-patch-20260909.sqlite`
passed its integrity check; the upgrade manifest is
`lane-cutover-9082bHTo/workflow-upgrade-reconciliation-patch-20260909.json`.
No engine/source baseline, prior attempt or review allowance changed.

The full gate also exposed seven upstream tests absent from the expected
inventory. Running those plus the new catalog-expansion regression caught a
second numeric fixture dependency in game-core's adventure receipts. Exact
patch `d555e51750db1602f26e35a320de2115ec316b19` has the reviewed checkpoint
`9aad1bd83` as its sole parent. Its two test-only edits preserve every original
assertion and use the original named identities. All eight exact Rust tests
pass on tree `5ac68f4fd48e23f3c85adeeeba8292dc3235952f`.

The [checked integration patch](card-integration-patches.md) path passed
bridge, admission, checkpoint wait/resume and gate-acceptance regressions.
Live read-only scope and artifact proofs passed before enqueue. R3 invocation
`8dba1ec4aee245fb92dd3d686be3327f` resumed both lanes; local Astra/xhigh
started `reconcile-patch-f5c6904037ab22d8b0ef97f8ad0387d1` at 13:47:56 UTC.
This is repair approval, not card delivery. The count remains 19 until the
three-card batch completes fresh integration checks, final review and the
production gate, then publishes through the normal checked publisher.

### Approval format recovery and build 12, September 9, 14:09 UTC

Astra approved the fixture patch. Its original `paths` value copied the exact
file-to-blob proof map; the bounded correction returned the required path
array. The validator wrongly treated this equivalent spelling as a changed
decision. Attempt `reconcile-patch-f5c6904037ab22d8b0ef97f8ad0387d1-a11548bd9fbc4b68b85c681ae4b73405`
remains `executor-failed`, with its original output, transcript, usage and
failure retained.

Executor `b10202c5a71995ce85ad9a3a9b1ad197da43edfa` accepts that map only when
every file and blob exactly matches the immutable grant. Changed hashes,
parent proof or paths still fail. Seven recovery tests and the full read-only
live check passed. Recovery manifest
`ece703c02882c910b3c2e8df707660c5fcc6c890d457d49bba92b0393a41cc1d`
and receipt `ec32583aa0bc4212808b2c70140c98d59b98a39b42077a9caff779f153063c4b`
bind the six original artifacts and canonical approval. Recovery changes no
attempt or counter and creates no successful-attempt event or model execution.

Both clean executors were upgraded after a drain and integrity-checked backup
`lane-cutover-9082bHTo/queue-before-review-format-recovery-20260909.sqlite`.
R3 invocation `1b6c2d1c3baa498ab873971407d60cd1` consumed the recovered approval
through normal admission and started build 12 at 14:09:12 UTC. It applied the
patch once, passed all eight exact tests on Ralph, and entered card-focused
checks. Final review, full gate and publication are still pending.

### Resume validation after ordering failure, September 9, 14:29 UTC

Build 12 passed the eight required tests, all three card-focused checks and
artifact/inventory generation. The builder then called the budget-policy
helper before committing its generated inventory. The helper rejected the
dirty tree. Report
`adfc4fdbd1253777c03e764f4e1ba0bdda177b18c83d1b8afb183d6851b8d5be`
retains that failure; no final review or new full gate ran.

Executor `fec2bd21bcc4e9b122a516a92093bdde06c5f054` corrects the order and
allows one validation continuation from the admitted patch. Tests cover the
real clean-tree precondition, rejection of card/test failures, immutable
history, and builder resume through review wait and gate acceptance. We ran
41 focused and existing workflow tests. The live read-only proof matched the
failed report and confirmed five of six reviews used.

Both executors received the fix after a drain and integrity-checked backup
`lane-cutover-9082bHTo/queue-before-clean-tree-continuation-20260909.sqlite`.
R3 invocation `1d99b93c253d4969a8dcf6e584e8a73a` started build 13 at 14:29:09
UTC. It restores patch `d555e5175` without reapplication and reruns validation.
The count remains 19 pending exact-tree review, full gate and publication.

### Current proof selection and final review, September 9, 14:47 UTC

Build 13 passed validation, including characterization with zero changed state
hashes. Review assembly then selected build 10's inherited proof because its
stage-name allowlist omitted `reconciliation-characterization`. Report
`aa13fc4081edb5d490c2d19f3060baab28edd324145996ab21f4a55d086e98ab`
retains the failure. Completed checkpoint
`c8ce50b8d9a8ac1d6c47b4eff13d74dfa8d176d547207c31779ae12eb25afbc7`
binds target `789b1c91fbee14399c292a0f96e3aab844ec5fd7` and tree
`5f889f25636317da5810299c6e2ab7bb5c2ffdba`.

Executor `3383b37a05f983ba87ca7611a2a336dd74b6f982` selects the latest passed
characterization payload and verifies its contract, source and paired proof.
The 15 evidence tests cover renamed stages, stale source and malformed current
evidence. Full live evidence assembly passed against the exact saved target.
Checkpoint-only recovery tests preserve both failures and spent allowances,
then exercise review wait, production gate and acceptance without revalidation.

Both executors received the fix after a drain and integrity-checked backup
`lane-cutover-9082bHTo/queue-before-characterization-selection-20260909.sqlite`.
R3 invocation `561b95fe9aaf457d9373cbc2fac2a341` started build 14 at 14:47:06
UTC. It reached final review `review-e0238899c6364116eda4b8dd8f979cf9`, which a
local Astra worker leased. The count remains 19 until review, gate and
publication complete.

### Full-gate fixture failure, September 9, 15:01 UTC

Astra approved `789b1c91f` in the sixth semantic review. Build 15 passed the
workspace, compliance, client transcript, WASM ABI and TypeScript stages, then
failed four web tests. Report
`0ec97588e373f73fe7df07aef1a5c81acb20f9df7113ea78a992a480f95f0243`
retains the failure. The helper assumed a `web` working directory, while the
gate launches Vitest from the repository root. Running from `web` exposed a
second error: a frozen bot-policy fixture combined its old cardpack hash with
definition IDs from the current catalog. A cwd-only retry would still fail.

Isolated patch `4b7d86cb21440751a6df77d61df92638a40682ea`, sole parent
`789b1c91f`, changes only two web test files. Real-game helpers resolve assets
relative to their module; frozen-policy fixtures retain IDs from their pinned
pack. Original target, skip, cast and policy assertions remain. Both launch
directories pass 425 web tests on the Mac, with the 35 existing conditional
WASM cases skipped. Ralph also passes 425 tests and TypeScript checks. Its
web-test run used 54.76 seconds user CPU, 8.20 seconds system CPU and 5.48
seconds wall time. This is diagnostic evidence, not a replacement gate receipt.

The remaining browser stage also passed on exact `789b1c91f`: 23 Chrome hit
tests and a complete game between two isolated browser contexts. The runner
closed its browser and server children. The source patch is pushed on
`codex/adventure-fixture-path-20260909`; main and the live queue are unchanged.

All six ordinary reviews are spent. Neither prior continuation admits a real
gate failure. Implement the [bounded test-maintenance allowance](card-integration-maintenance.md)
before applying this patch, and retain a fresh exact-tree review and full gate.
Post-publication reservation cleanup is a parallel task. The dashboard remains
at 19 delivered cards; B is paused and A has no disjoint eligible work yet.

### Test maintenance deployed, September 9, 15:59 UTC

Both clean executors now use
`e2881d0f5591db8313f5f9a8fd4d599e5681a93d`. The workflow upgrade retains the
source baseline, six spent ordinary reviews, prior failures and both prior
continuations. We backed up SQLite with an integrity check at
`lane-cutover-9082bHTo/queue-before-test-maintenance-v2-20260909T155300.sqlite`;
the upgrade manifest is `test-maintenance-v2-20260909T155900.json` beside it.

Validation passed 35 legacy patch tests, 29 combined maintenance/publication/
cleanup tests, and four transport tests. Live planning exposed a 140,687-byte
history whose compressed envelope exceeded one evidence item's limit. Two
bounded attachments now reconstruct the identical snapshot and digest. The
failed-stage name and original log tail identify the web errors even though
the old gate report has an empty `failures` array.

R3 invocation `5db799214c204dbb9b9e524f2d27274c` resumed both lanes and global
leasing. The local Astra worker leased
`maintenance-patch-7eb7210d9afc49e2c3094a3b58d4f8a7` at 15:58:50 UTC. It
reviews exact patch `4b7d86cb21440751a6df77d61df92638a40682ea`; approval does
not replace the new semantic review or full gate. The count remains 19.

After trusted publication the controller checks and releases applied
integration reservations before fresh intake. Read-only checks of B's real
metadata and reconciliation receipts found no extraction mismatch. Dark Sphere
and Spitting Slug have disjoint requirement sets and become review-ready after
B releases its claims and reservations. These are not preapproved editor jobs.
The temporary browser-test worktree was removed after its checks; source and
evidence remain retained. Main and source baselines have not changed.

### First maintenance publication and concurrent refill, September 9, 16:23 UTC

Astra approved the exact fixture patch, then build 16 passed web tests,
typecheck, all three card-focused checks, generated evidence and
characterization. Fresh semantic review
`review-80a4a0845ae6aba13345f4bfb77c64e9` approved the target and its paired
characterization proof. Build 17 reused that checkpoint and passed the full
gate in 462.15 seconds. Gate digest:
`25486c9537afc1634f4b9f71afc7caa22da25713736921c36aa320c1ddadef3c`.

The trusted publisher pushed `4b7d86cb21440751a6df77d61df92638a40682ea`
(tree `62226f8a19e2f1adfb3fb1c9becfab6b93911680`) at 16:23:23 UTC. Publication
receipt `659148d979b3e0fb37e07856864adacaf0bdb23268a4edf399e688cdde228d8e`
and accepted build report
`f2cff4173f5c1b7cd420b355014f287bea942fd880866a7c3accd3e5091c3e22` retain
the result. `git ls-remote` confirms the target on `origin/main`. Aeolipile,
Hymn to Tourach and Apprentice Wizard are Closed; the dashboard total is 22.

The next controller tick released all six exact metadata, reconciliation and
maintenance reservations. No owner changed and no unapplied reservation
remained. B advanced to generation 2. Without an operator enqueue, local Astra
workers leased Spitting Slug's foundation review in B2 at 16:23:30 UTC and Dark
Sphere's workset review in A3 at 16:23:33 UTC. Both lanes and global leasing
remain open. This proves publication, cleanup and concurrent refill; sustained
multi-lane deliveries are still required.

Workflow commit `cc37fca63` preserves timestamps when canonical preparation and
restoration would write identical regular-file bytes and mode. It passed 130
regressions and is pushed but not deployed over running jobs. Build 16 spent
240.78 seconds in three focused checks; a repeated default-feature unit-test
compile took 30.96 seconds despite unchanged FEM catalogs. The live speedup
needs measurement. Characterization's separate accepted-base cache is another
follow-up; no probe authority changed.

## Consolidated cohort admission policies

The implementation exposes one admission-policy owner with source, packet,
empty-cohort, and settled-cohort variants. Each variant retains its existing
contract and transaction boundary.

### Fresh source and packet admission

Fresh source admission binds an explicit set and packet selection to the
published parent base, snapshot digest, global ownership state, and remaining
cohort capacity. Packet-only admission reuses already approved source pins and
closes the exact packet even below maximum capacity. Historical detail remains
in [fresh lane intake](card-independent-lanes.md#fresh-source-and-packet-admission).

### Empty cohort admission

An empty planning generation may advance only from its authentic prior
publication after every member and attempt is terminal and no candidate,
claim, workset, epoch, or publication work remains. The old rows and cohort
charge remain immutable. See [empty cohort admission](card-independent-lanes.md#empty-cohort-admission).

### Settled cohort admission

A settled retirement generation may adopt published catalog inventory from an
approved peer lane under the same parent authority. It verifies publication,
source receipts, inventory, and terminal history before opening the next
generation. See [settled cohort admission](card-independent-lanes.md#settled-cohort-admission).
