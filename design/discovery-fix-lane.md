# Discovery fix lane

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

Owner direction of 2026-10-04; stage 0 lands with
[PlayerView discovery](player-view-discovery.md).

The discovery runner finds recipient and engine faults without decks or bot
search. The branch that built it attaches findings to integration batches, so
the integrator repairs them while it merges card packets. The owner wants a
different shape: fuzzing runs continuously as a deterministic worker, each
finding enters a fix queue with a real compliance case for the actual failure,
and small-model (Luna) editors do the fixes as ordinary packets. This page is
that design and its landing plan. The integrator attachment stays in the tree
but off (`discovery_intake` unset); nothing here enables it.

## What exists after stage 0

- `crates/vizier-magic/examples/player_view_discovery.rs`: bounded, seeded,
  source-bound runner; `--replay CASE.json` repeats a captured boundary.
- `scripts/player-view-discovery.py` (`build`, `run`, `ingest`, `batch`,
  `release`, `replay-batch`) over `card_agent_discovery_run.py` and the
  content-addressed intake `card_agent_discovery_intake.py`: `issues` are
  routing families (stage, error kind, subject, source card), `occurrences`
  are captured cases with checkpoint/view/action/command artifacts and a
  `replayable` flag, `batches` reserve families for one owner.
- The Shandalar source-choice engine repair with its regression.

## Shape

Three roles, each deterministic except the editor's model turn:

1. **Sweep worker (deterministic, alpha).** A systemd timer runs
   `card-agent-discovery-sweep.py` every N minutes with no model: read the
   staging base from ralph, check that commit out in a dedicated alpha
   worktree, `build` the runner once per commit (cached by SHA), `run` a
   bounded sweep whose seed advances per base (`seed = sweep_round`, recorded),
   ship the run directory to ralph and `ingest` it into the intake that lives
   in the staging state directory (`<state>/discovery-intake`), so the driver
   can read it locally. It also replays reserved manifests whose fix packet
   has published (stage 3) and records resolution. Budget findings never queue
   fixes. Sweeps are bounded (games × game-ms, outer deadline) so the timer
   cannot pile up; a sweep on a base that a later base superseded still
   ingests, since cases pin their own source.

2. **Fix queue (driver campaign, ralph).** A `discovery` planner inside the
   existing campaign tick turns pending intake families into fix packets: at
   most `discovery_max_fixes` families in flight, one packet per family,
   admitted through the ordinary intake (`cutover.reservation`, fence, legacy
   owner reservations) with a new job kind `discovery-repair`. The packet
   reserves the family in the intake (`reserve(root, base, job_id, 1)`), so
   the family cannot be queued twice. The job carries: the frozen manifest
   (cases, artifacts, replay command), `cards` = the subject and source cards
   the cases name (their reservations serialize it against card packets
   touching the same cards), a foundation-style open path grant over the
   engine and recipient crates, no serialized-boundary claim, and
   `execution_profile` by omission (Luna). A fix that needs a boundary move
   returns `needs_foundation` naming the family, as any packet does.

3. **Fix editor (Luna, then review and integration as usual).** The prompt
   `card-agent-discovery-repair-prompt-v1.txt` tells the editor to: replay the
   frozen cases with the helper and read the failure; write one minimal
   compliance case (`compliance/cases/foundation/<area>/discovery-<family>.mtg`
   with its `.check`) that fails on the base and passes with the fix — the
   "proper compliance test for the actual failure" the owner asked for, which
   outlives the checkpoint format; repair the shared defect; run replay again
   (all frozen occurrences `passed`); then `check`, `gates`, `audit`. The
   packet's evidence lists the new case id, so the packet review, the
   handoff and publication run it like any foundation case. The retained
   checkpoint replay is evidence for the review, not a gate: formats change
   and old checkpoints go stale; the `.mtg` case is what stays required.

Resolution (stage 3) is owned by the sweep worker, not the model: when a fix
packet publishes, the next sweep on a base containing the publication replays
the frozen manifest with `--resolve-intake`; `passed` resolves the family,
anything else returns it to pending with the replay result attached, and a
family that recurs on a later base reopens as a new occurrence.

## One defect, many cards: what keeps the queue from multiplying

A family is `(stage, error kind, subject, source card)`: identical failures on
one card collapse into one issue, but one engine defect reaching five cards
makes five families, and a queue over families would spawn five fix packets.
The lane dedups in four layers:

1. The queue key is the cause class `(stage, error kind, native stage)`, the
   parts of a family that describe the engine, not the content. At most one
   fix packet is in flight per class, and its frozen manifest carries every
   pending family of the class (bounded, at most eight occurrences across
   distinct cards). Several cards hitting the same wall is the best evidence
   the defect is shared, and the compliance case the editor writes uses the
   corpus's generic cards, so the proof is about the rule.
2. After a fix publishes, the first sweep on a base containing it replays
   every pending occurrence, not only the reserved ones, before anything new
   is queued. What passes is resolved without a packet; only what still fails
   stays pending, and only then may the class get its next packet.
3. Within a class, a family seen only on bases older than the current one is
   not queued until a sweep on the current base reproduces it; cases pin their
   source, so stale ones are dropped as stale, not fixed.
4. A small global cap on fix packets in flight (two) bounds the residual case
   where two classes share a cause the signature does not show.

Two different error kinds with one cause cannot be proven related before a
fix exists; layer 2 catches that after the fact. A sharper signature in the
runner's `error` (first engine frame or rule id) would sharpen the class key
for free later.

## Stage 1 as built

`scripts/card-agent-discovery-sweep.py` (`card_agent_discovery_sweep.py`) runs
from alpha's pinned runtime under `vizier-discovery-sweep.timer`: state in
a dedicated discovery workspace (worktree, shared cargo target, runs,
`seeds.json`, `sweeps.jsonl`), the base read from ralph's staging status, one
build per base, `games` seeded games whose seeds advance per base, the run
directory rsynced to ralph's `~/vizier-discovery/runs/` and ingested into
`~/vizier-discovery/intake` from ralph's pinned runtime. The intake lives
outside the staging state directory so the state gc never sees it. The unit
is repinned by `switch-alpha.sh` with the other alpha units.

## Why this shape

- Deterministic where it can be: the sweep, the queueing and the resolution
  never spend a model turn, so they run on a timer with bounded cost, and a
  failed sweep is a retry, not an incident.
- The fix is a packet, not integrator work: it gets the editor the owner wants
  to try (Luna), the ordinary review, the ordinary serialized-boundary rules,
  and lands through the same batches as cards. The integrator's rounds stay
  about merging.
- A compliance case per finding keeps the proof in the corpus. Replay of a
  checkpoint is how the editor reproduces; the `.mtg` case is how the tree
  proves it from then on.

## Landing plan

Stage 0 (this landing): merge the discovery branch and the dissolve tool,
receipt, lane, switch at the next batch boundary. Enables nothing.

Stage 1 (built, see above): the sweep worker and its alpha timer; the
intake on ralph. Owner-visible output for now: `sweeps.jsonl` on alpha and the
intake's issues by family, and the dashboard's discovery panel (stage 2).

Stage 2: a read-only discovery panel in the card dashboard over the intake
(pending families by cause class, occurrences, fix packets in flight, the last
sweep per base) so the queue is visible before and after fix packets exist
(owner, 2026-10-04). Built 2026-10-05: `card_agent_dashboard_discovery`
reads the intake, the sweep ledger and staging on the staging host
(`--discovery INTAKE LEDGER`) and publishes families with their occurrence
counts and whether they still reproduce at the current base, sweep totals, and
the fix packets made from each family, without paths. A fix packet is marked
by a `discovery` object in its job, `{"issue": <family id>, ...}`: the panel
lists any staging packet that carries one beside its family, so the marker is
the contract the fix lane's planner writes.

The fix packets, built 2026-10-05 (owner: "implement the next phase so we
start generating fix packets"):

- **Job kind `discovery-repair`** (`card_agent_contract.validate_discovery`).
  It assigns **no card**: the legacy fence admits only unimplemented cards,
  most families name none, and the fault is a rule's. The source cards a
  family names are recorded in the marker for display. Its set code is the
  reserved `XDS`; route B, engine-local; an open grant over every open root;
  no serialized-boundary claim (a boundary fix returns `needs_foundation`);
  Luna, finished by the packet reviewer. Its proof is exactly one declared
  foundation case, `foundation.discovery.<class>` at
  `compliance/cases/foundation/discovery/<class>.mtg`, which the editor
  writes; `check`, the packet review, the packet union and the integrator's
  declared-case conformance run it as they run any declared case, and a
  card-less check promotes nothing. The marker `discovery` carries the
  issue IDs, the cause class, the case, the frozen manifest's path, the
  source cards and the base.
- **Planner** (`card_agent_discovery_planner`), a driver operation beside
  the campaign: `discovery: {"intake": PATH, "max_fixes": N}` in the driver
  config (mirror it in the repair config). Each tick it frees the intake
  reservation of a fix an operator released unpublished, then, below
  `max_fixes` in flight, takes the cause class `(stage, error kind)` with the
  most replayable occurrences that reproduce at the current base and has no
  fix in flight, freezes up to eight occurrences across its families
  (`intake.reserve_issues`, current-base cases and distinct source cards
  first), writes the manifest to `<driver state>/discovery/<job>.json`, and
  admits `discovery-fix-<class>-<base9>` straight into staging with the
  reservation `discovery:<class>`. A class whose fix was released waits for
  the next base. Absent or `max_fixes` 0, nothing is made; holding cohorts
  holds fixes too.
- **Dispatch approval**, added 2026-10-06. A cohort packet is approved by
  the legacy intake that fenced its cards; a fix assigns none, so on
  2026-10-05 the first fix (`discovery-fix-83cdf6dd3446`) had no approval,
  every dispatch tick failed on it, and it was released by hand. The planner
  now records `discovery-approved` in the admitting transaction, bound to
  the job digest, the intake root and the frozen manifest's digest, and
  `dispatch.approved` accepts a fix while that record matches and its intake
  batch is still reserved with the same manifest
  (`card_agent_discovery_planner.approval`). Releasing the fix releases the
  batch, which withdraws the approval. Independently, dispatch and the
  driver's coverage report now skip an unapproved packet (reported as
  `unlaunchable` and `unapproved`) instead of failing the tick, so one bad
  packet no longer stops the queue.
- **Resource fence**, added 2026-10-06. Every stage that acquires resources
  (editor, review, validation, publication) finds a packet's
  `legacy-canary-fence`; the first approved fix had none, so its editor
  failed at acquisition and held a dispatch slot. The planner now records a
  card-less fence in the admitting transaction (`discovery: true`, the
  driver's legacy coordinator, `cards: []`), backfills one for a live fix
  that lacks it, and `cutover.require` accepts it without a card reservation.
- **Editor**: `card-agent-discovery-repair-prompt-v1.txt` and its goal; the
  helper's `discovery-replay` builds the worktree's runner (source-bound to
  HEAD) and replays every frozen occurrence with the pack it was found with.
  The reviewer's prompt says how to review a card-less fix.
- **Dashboard**: the kind is `Discovery fix · Luna`; the discovery panel
  lists each fix beside its families.

Stage 3, built 2026-10-05: resolution in the sweep worker
(`card_agent_discovery_sweep.resolve`). Before each sweep's games, the worker
asks the staging host for the fix batches whose packet published
(`player-view-discovery.py resolution-plan`: staging's `batch-settled`
records name each fix and the main commit it published). For each one this
base contains, it replays every frozen occurrence with the runner built at
the base, plus up to four occurrences of each other pending family of the
same cause class, and records the outcome (`settle`):

- every frozen occurrence passes: the batch and its families are
  `resolved`;
- any fails: the batch is `returned` and its families go back to `pending`,
  with the replay kept in the intake's `replays` table, so the planner may
  queue the class again at this base;
- sampled occurrences of other families that pass are resolved, and a family
  with none left unresolved closes without a packet (dedup layer 2).

A published fix keeps its class busy in the planner until it settles, so only
what still fails gets the class's next packet. Recurrence is the intake's: a
new occurrence of a resolved family reopens it. The dashboard shows each fix
as in flight, awaiting replay, resolved or returned to the queue. A fix whose
frozen cases are not on the sweep's host is skipped, not settled.

Settled 2026-10-05: fix packets carry no card (the source card is recorded
in the marker only); start with `max_fixes` 2.

Runner faults and stale replays, added 2026-10-07.

- **A runner fault completes.** The second fix (`discovery-fix-0fe301a158bb`,
  payment / InvalidAction) was a fault of the discovery runner, not the
  engine: its payment plan never picked a required sacrifice. The contract
  said to add the case "only if an engine rule was also wrong" while the exit
  sequence always requires the case, so the reviewer refused and the repair
  survived only in a draft. The prompt, goal, job spec and review note now
  say: repair the runner and complete the packet; the declared case is then a
  conformance case of the engine's correct behaviour at that boundary (it
  passes on the base too) and `discovery-replay` is the proof. `refused` is
  only for a fault of neither. `release-failed` also retires a refused
  review, and releases a fenced fix without a legacy reservation.
- **A replay that proves nothing waits for a sweep.** The first published fix
  replayed four checkpoints that no longer loaded (`stale`: another
  foundation in its batch moved the state codec) and was marked `returned`,
  though its class had gone from 28 of 32 failing games to 0. A replay with
  no failure but with stale or over-budget occurrences now leaves the batch
  `awaiting-sweep`, its families still reserved; after a sweep's games on a
  base that contains the fix, the worker settles it
  (`intake.settle_sweep`): the cause class reproduced returns it to the
  queue, a clean sweep of at least 32 games resolves the batch and every
  unresolved occurrence of its families, a shorter one leaves it waiting.
  A batch returned earlier on stale replays alone is reopened the same way.
  A resolved family that recurs reopens as before.

Payment failures replay, added 2026-10-06. The sweep's whole-payment plan is
one function (`plan_payment` in the runner's game support); a payment-stage
failure now records the actor and the actor's view, and `--replay` reruns the
same plan from that view (a declined payment must still offer its decline).
The intake marks a payment case replayable only with its view, so payment
cases captured before this change stay unreplayable and their family waits
for a sweep that reproduces it.
