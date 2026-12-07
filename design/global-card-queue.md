# Global Card Queue and Rolling Integration

Status: active

Implementation follow-on: [Rolling card publication](card-independent-lanes.md)
adds the trusted main publisher, bounded continuous batches and next-batch
editing beside consolidation. Keep the active canary pinned until cutover.

Updated: 2026-09-05

Parents: [Scaled Luna Card Workers](luna-card-workers.md),
[Rules and Card Development Process](rules-development-process.md),
[Rust Build-Time Optimization](build-time-optimization.md), and
[Arabian Nights and Antiquities Delivery](early-expansions.md)

Launch gate: the [Ralph launch audit](card-independent-lanes.md) found
real-process promotion defects, incomplete evidence checks, disk pressure,
and terminal-work reconciliation requirements. Its checklist supersedes the
earlier readiness claims below. Keep the live queue stopped until those fixes
and the reviewed ARN/ATQ rebase pass.

## Decision

Use one durable queue for card work across sets. Track a card by Oracle identity
and track a shared mechanic by capability identity. Set codes remain useful for
source selection, progress reports, fairness, and release milestones. They do
not define worker queues or long-lived integration branches.

The coordinator stores authoritative workflow state in one local SQLite
database. Files hold immutable large artifacts such as Git bundles, logs, and
test reports; database rows record their paths and digests. JSON job and result
documents remain stable interchange formats for isolated workers, but the
coordinator does not infer live state by scanning those files.

Promote work through bounded integration epochs. Each epoch pins one green
base, admits a coherent set of foundation and card candidates, refreshes
publication artifacts once, runs the production gate once, and produces one
delivery commit. Workers never rebase their own work and never push.

A new delivery commit does not trigger a Luna rebase for every waiting
candidate. The coordinator marks only direct semantic dependents stale. It
replays unaffected candidates with deterministic tooling when the promotion
queue selects them. A dedicated Luna refresh worker handles the smaller class
that needs source adaptation. The coordinator retires a candidate after two
refresh generations instead of carrying a permanent rebase backlog.

The current Dark run keeps its pinned branch and queue until its next safe
cohort boundary. Do not migrate a live edit or validation attempt. Stop new
leases, let active workers reach terminal states, and reclaim dead leases before
cutover. After the Arabian Nights and Antiquities work reaches `main`, promote
the coherent Dark cohort and review the ARN/ATQ delivery retrospective before
freezing the global workflow. Apply supported improvements to the coordinator,
prompt, tools, or gates, then rebase the Dark integration branch once and run
the production gate. Adopt the resulting commit as the first global epoch
base. Preserve immutable candidate bundles without rebasing the workers that
created them.

If Dark finishes before that boundary arrives, archive its queue as historical
evidence and start the global queue from a fresh inventory. Import terminal
attempts, metrics, and reviewed capability knowledge; no compatibility layer
needs to keep the old coordinator writable.

## Why one queue

Set-local queues leave model slots idle when the remaining cards in one set
all claim the same compiler or runtime owner. A global planner can fill those
slots with cards from another set while one worker holds that owner. It can
also recognize that one capability candidate unlocks consumers in several
sets.

The queue uses these scheduling dimensions:

- Oracle identity grants exclusive ownership of a card implementation;
- capability and serialized-boundary claims prevent duplicate rules work;
- exact source-path claims reduce textual conflicts;
- set membership supports milestone reporting and completion bonuses; and
- age prevents a large or difficult set from starving behind easy work.

The planner chooses a weighted independent set of jobs. Weight combines cards
unlocked, age, set-completion value, route cost, validation cost, and overlap
risk. It may leave a model slot empty when all remaining jobs share a claimed
semantic owner. It should fill the slot from another set when a conflict-free
job exists.

## Terms

**Job** identifies one durable unit of intent. Investigation, foundation, card
consumer, validation, refresh, and promotion jobs use the same lifecycle and
attempt history.

**Candidate** is one immutable implementation bundle produced at an exact Git
base. A refresh creates a new candidate generation for the same job. It does
not mutate the prior candidate.

**Capability revision** identifies the reviewed meaning of one compiler,
typed-rule, runtime, fixture, or serialized contract. Its digest covers the
declared owner files and representation metadata, not the complete repository
tree.

**Integration epoch** starts from one retained green base and ends at one
fully gated delivery commit. The epoch owns a short-lived integration branch.

**Selected horizon** contains the candidates chosen for the current and next
epoch. The coordinator can investigate farther ahead, but it should not create
code candidates faster than the promotion path can consume them.

## Data and control flow

```text
set inventories
      |
      v
global investigation backlog --> reviewed capability map
      |                                  |
      +--------------------+-------------+
                           v
                  capability-aware planner
                           |
          isolated Luna attempts + fixed validators
                           |
                 immutable candidate bundles
                           |
                    epoch intake freeze
                           |
        foundation order -> card replay/refresh -> cohort gate
                           |
                    one delivery commit
                           |
              next green base + stale classifier
```

One coordinator process owns queue transitions and integration decisions.
Model workers, validation slots, and the publication runner communicate through
leased jobs. A process crash can lose disposable worktree state, but it cannot
lose the job, attempt, lease history, or candidate digest.

## SQLite as the source of truth

The Dark prototype already stores waves, jobs, claims, dependencies, leases,
results, candidates, and verification reports in SQLite. Several runner and
phase states still live in `state.json`, checkpoint JSON, directory names, and
file discovery. Consolidate those live facts into the database before adding
global scheduling.

### Storage boundary

Keep these facts in SQLite:

- sets, source snapshots, Oracle identities, and printing membership;
- capabilities, revisions, owners, and dependency edges;
- jobs, attempts, candidate generations, and supersession edges;
- leases, heartbeats, exit classifications, and retry budgets;
- validation requests and results;
- epochs, intake selections, ordered integration nodes, and promotions;
- artifact metadata with content digest, media type, size, and storage URI;
- state-transition events and an outbound status-mirror queue; and
- operator decisions with reason, actor, and timestamp.

Keep these immutable payloads outside the database:

- Git bundles;
- bounded stdout and stderr logs;
- rendered prompts and model transcripts;
- large verification, timing, and publication reports; and
- disposable worktrees and build caches.

Use content-addressed paths under the state directory. Insert the artifact row
in the same coordinator transaction that advances the owning attempt. The
coordinator checks the file digest before it commits the transition. Cleanup
may remove disposable worktrees, but it retains candidate bundles and reports
until the configured audit horizon expires.

### Schema direction

Migrate from the current `waves` and single-row-per-job shape toward these
tables:

| Table | Purpose |
|---|---|
| `sources` | Pinned Oracle and rules snapshots with digests. |
| `card_identities` | Canonical Oracle ID and implementation status. |
| `card_sets` | Many-to-many printing and set membership. |
| `capabilities` | Stable semantic key and current revision. |
| `capability_revisions` | Owner paths, contract digest, tests, and predecessor. |
| `jobs` | Durable intent, route, priority, set tags, and current state. |
| `job_dependencies` | Card, capability, and scheduling prerequisites. |
| `claims` | Oracle, semantic, source, serialization, and path ownership. |
| `job_supersessions` | Reviewed terminal-job replacements, prior-state digest, and successors. |
| `attempts` | One model or deterministic attempt with its lease and outcome. |
| `candidates` | Immutable base, generation, commit, bundle digest, and status. |
| `candidate_dependencies` | Exact capability revisions consumed by a candidate. |
| `validations` | Validator lease, gate inventory, result digest, and timing. |
| `epochs` | Green base, cutoff, integration head, gate, and delivery commit. |
| `epoch_candidates` | Selection, integration order, replay result, and disposition. |
| `workflow_findings` | Measured process finding, decision, owner, and adopted version. |
| `workflow_review_sets` | Set scope covered by each immutable workflow review. |
| `workflow_reconciliations` | Dark rebase commits, measurements, evidence, and finding comparison. |
| `artifacts` | Metadata for content-addressed files. |
| `events` | Append-only transition audit. |
| `outbox` | Idempotent status updates for a remote projection. |

Store job and result envelopes as canonical JSON columns during the first
migration. Promote fields into relational columns only when the scheduler or a
constraint queries them. This keeps the worker protocol stable and avoids a
large schema rewrite.

Use `BEGIN IMMEDIATE` for lease and state-transition transactions, foreign
keys for ownership, WAL mode for local readers, and a schema migration table.
Every state transition checks the prior state and active lease in its `UPDATE`
predicate. Append the matching event in the same transaction.

### ARN/ATQ retrospective gate

Treat the main worker's final ARN/ATQ review as an input to epoch zero. The
review should provide its start and end commits, route and card counts, timing
reports, failed or repeated checks, merge repairs, manual interventions, and
architecture findings. It should also identify duplicated work, missed reuse,
hot owners, validation waste, and changes that reduced build or test cost.
Its `measurements.throughput` value records `verified_cards`,
`elapsed_seconds`, and `manual_intervention_seconds` under the fixed
`queue-start-to-green-delivery-v1` timing scope. The clock starts immediately
before coordinator setup and ends when the gated delivery is ready for
publication. These values are the retained set-local baseline; derive cards
per hour from them instead of trusting a duplicated rate.

Compare each supported finding with an assumption in this plan:

| Finding class | Required decision |
|---|---|
| Job size or grouping | Adjust mini-batch bounds or planner weights. |
| Shared-owner contention | Change capability claims, owner reservations, or foundation ordering. |
| Missed reuse or card sprawl | Improve the capability map, examples, audit, or consolidation gate. |
| Prompt or helper failure | Version the prompt or bounded tool before the next edit attempt. |
| Build or validation waste | Change gate selection, validator topology, or cache preparation. |
| Rebase or merge repair | Add a staleness dependency or a deterministic replay fixture. |
| Engine structure improvement | Record the new owner and capability revision from `main`. |

Record each finding, evidence artifact, accepted or rejected decision, reason,
and affected workflow version in `workflow_findings`. Suggestions without
measurements may create a follow-up job, but they do not block epoch zero.

Apply accepted workflow changes in an isolated branch and run their focused
tests before the Dark rebase. The rebase then supplies a second check: record
its textual conflicts, absorbed candidates, stale dependencies, gate time, and
manual repair. Update the epoch-zero capability map from the reviewed `main`
tree.

Use this reconciliation order after the ARN/ATQ worker finishes:

1. Inspect the reviewed delivery commit and reproduce any measured bottleneck
   that supports a proposed change.
2. Compare its card throughput, repeated validation, shared-owner edits,
   consolidation repairs, and final architecture with the assumptions and
   thresholds in this plan.
3. Amend the planner, prompts, bounded tools, or gates for each accepted
   finding and run focused tests before moving the Dark branch.
4. Rebase Dark onto that reviewed commit. Compare the observed conflicts,
   absorbed work, and gate cost with the retrospective's predictions.
5. Record new rebase findings, make any bounded correction, and freeze epoch
   zero. Later observations belong to epoch one.

Freeze the accepted prompt, planner, schema, and gate versions for epoch zero.
Further observations target epoch one. This cutoff prevents the retrospective
from turning into an open-ended redesign while the queue waits.

### Migration from the Dark run

1. Stop the old coordinator from issuing leases at a cohort boundary.
2. Let active editors and validators finish. Reclaim a lease only after its
   process has exited or its retained state proves that the process died.
3. Promote the coherent Dark cohort and record its candidate and gate
   inventory.
4. Ingest the ARN/ATQ retrospective, decide each supported workflow change,
   and test accepted changes in isolation.
5. Rebase the integrated cohort once onto the reviewed `main`, then record the
   rebase findings and repeat the affected and production gates.
6. Copy the quiescent queue database and state directory.
7. Run an idempotent migration that imports terminal attempts, reviewed work,
   unresolved jobs, candidate bundles, phase checkpoints, artifact paths, and
   digests. Restart an interrupted editing attempt from a new base instead of
   importing its process state.
8. Compare old status output with SQL views for every job and phase.
9. Run the old and new planners in read-only shadow mode against the copied
   state and compare their selected jobs.
10. Start the new coordinator only after status parity and artifact verification
   pass. Retain the old database as a read-only archive.

This cutover preserves completed work without making the importer responsible
for a running Codex process, a mutable worktree, or an in-flight validation
slot. The old and new coordinators never issue leases at the same time.

## Cloudflare status and control plane

Cloudflare D1 uses SQLite's query model and supports local Wrangler-backed
development, but it remains a remote service with a Worker binding and a
different operational boundary. Keep the local database authoritative while
the workers run on one host.

Use D1 for two narrow roles:

1. an authenticated, read-mostly projection of set progress, active jobs,
   failures, epoch history, and artifact metadata; and
2. an append-only operator inbox for pause, retry, approve, prioritize, and
   enqueue requests.

The local coordinator writes an outbox row with each relevant transition. A
sync process sends it to a Worker endpoint with an idempotency key. The Worker
updates D1 and acknowledges the event. The local coordinator imports operator
requests once and records the remote request ID. Remote commands cannot edit a
live lease or candidate directly.

Do not run two writable copies of the queue. D1 becomes authoritative only if
workers move across hosts and a measured canary proves atomic claims, lease
expiry, request latency, outage recovery, and read-after-write behavior through
one coordinator API. At that point workers should call the API instead of
opening either database. The storage adapter must preserve the same compare-
and-set transitions and event log.

Keep bundles and logs on local disk during the first implementation. A later
R2 mirror can provide disaster recovery and remote inspection. D1 rows store
digests and object keys, not large transcripts or Git bundles.

## Epoch and rebase contract

### Epoch intake

The coordinator freezes intake before integration starts. It records:

- the exact green base and source digests;
- the selected foundation graph and card candidates;
- each candidate's capability revisions and claims;
- deterministic integration order; and
- the allowed aggregate refresh and gate commands.

New candidates target the next epoch after the cutoff. A late candidate cannot
expand a running epoch, even if it looks conflict-free. This bound lets the
integrator finish while workers continue to build the next horizon.

An ordinary epoch contains 16 to 32 Oracle identities. A card-local epoch may
grow to 50 after measurements show that one gate remains reliable. A
foundation-heavy epoch should stay between 8 and 16 identities. The planner
may close earlier to finish a set or land a capability that unlocks queued
work.

### Two kinds of rebase

The workflow uses two operations with separate authority:

1. **Candidate replay or refresh.** The promotion service reconstructs an
   immutable candidate on the epoch base in a fresh worktree. Luna may adapt
   the candidate only after deterministic replay reports semantic drift.
2. **Epoch integration rebase.** The integration owner rebases the complete,
   gated epoch branch once onto a newer `main` before publication. It repeats
   the affected and production gates. Individual candidates do not follow
   each intermediate `main` commit.

For the current transition, wait for Arabian Nights and Antiquities to land.
At the next Dark cohort boundary, stop new leases and drain active attempts.
Then promote the cohort, analyze the ARN/ATQ retrospective, adopt supported
workflow changes, and perform one Dark integration rebase. Classify and repair
the cohort as a unit, run publication refresh and the production gate, and use
that delivery commit as epoch zero. Import the quiescent Dark state after this
gate passes.

### Staleness classification

After an epoch publishes, compare each waiting candidate's recorded capability
revisions and path claims with the new base. Assign one disposition:

| Disposition | Condition | Action |
|---|---|---|
| `replayable` | No consumed capability revision or granted owner changed. | Keep the candidate immutable. Replay it if selected for intake, then repeat its focused gate. |
| `text-drift` | Owners changed, but declared semantics and serialized contracts did not. | Try one deterministic three-way replay. Queue a Luna refresh only if the patch or focused gate fails. |
| `absorbed` | The new base implements the same capability or card behavior. | Drop the superseded implementation diff and run the card's evidence against the new base. Create a smaller consumer candidate if evidence or promotion shards remain. |
| `semantic-stale` | A consumed capability revision, serialization boundary, event meaning, or fixture contract changed. | Queue one bounded Luna refresh from the newest base. |
| `source-stale` | Oracle text, rulings snapshot, or assigned source digest changed. | Move the job to `needs_review`, retain its claims, and require a fresh local investigation against the newest source before replacement work is admitted. |
| `conflict-review` | Two candidates claim incompatible meanings or duplicate owners. | Stop automatic repair. Replan the shared foundation and supersede both candidates as needed. |

A changed repository commit does not make every candidate stale. The classifier
uses capability revision digests, source digests, claims, and granted paths.
The production gate still checks the combined tree before publication.

### Candidate refresh worker

Add a `candidate-refresh` Luna role with a shorter prompt than the card editor.
Its envelope contains:

- job intent, Oracle clauses, and evidence requirements;
- old candidate bundle and result;
- old and new base commits;
- changed capability and owner summary;
- deterministic replay or focused-gate failure;
- current owner excerpts and ranked reuse examples; and
- the allowed paths and performance workloads.

Use this prompt contract:

```text
Refresh one existing candidate onto the assigned base. Preserve its Oracle
behavior and evidence. Reuse or delete code when the new base already owns the
meaning. Do not add a capability, serialized meaning, public contract, or card
identity dispatch. Use only granted paths and checks.

Return reused, adapted, absorbed, semantic-conflict, needs-review, or refused.
Stop after one informed correction of the same failure.
```

The worker produces a new candidate bundle or a classification. It cannot
resolve a semantic conflict by choosing one side, change compatibility
versions, broaden its claim, update aggregate publication files, commit, or
push.

The trusted runner enforces the Git boundary. Before it commits a candidate,
the worktree head must still equal the assigned base. Independent validation
accepts only one candidate commit with that base as its sole parent. A worker
commit, merge, or rebase therefore fails even when its final tree matches the
declared changed paths.

The deterministic verifier follows every successful refresh. It audits the
path and capability delta, compiles and renders each assigned identity, runs
the exact foundation and set evidence, executes declared performance workloads,
and reconstructs the candidate in a fixed validation slot.

### Bounds that prevent a rebase treadmill

Use all of these bounds:

- Refresh only candidates selected for the next epoch. Investigation drafts
  and unselected jobs wait without code churn.
- Keep at most two epochs of verified candidates. Stop card editors when the
  promotion queue reaches that limit; continue investigation and foundation
  review.
- Allow one deterministic replay and one Luna refresh per candidate in an
  epoch.
- Allow at most two candidate refresh generations across the job's lifetime.
  A third need moves the job to `needs_review` with its claims retained and
  requires a fresh local investigation on the newest base; it does not abort
  unrelated replay, refresh, or validation work.
- Expire a candidate after two completed epochs. Re-materialize the job from
  current intent, evidence, and capability revisions instead of replaying an
  old diff.
- Pin consumers to capability revisions. Mark only direct and transitive
  dependents of a changed revision stale.
- Reserve a hot owner for one foundation epoch. Queue its consumers behind the
  new revision instead of producing candidates against the old owner.
- Freeze foundation revisions at epoch intake. A new foundation goes to the
  next epoch unless the current epoch exists to deliver that foundation.
- Supersede candidate generations in one logical job. Do not create a second
  backlog item for each refresh.
- Delete stale worktrees after retaining their bundle, result, and validation
  evidence.

These limits favor fresh implementation over repeated merge repair. They also
bound model cost when `main` advances often.

## Promotion algorithm

For each epoch:

1. Select reviewed foundation nodes first, then consumers pinned to those
   revisions, then disjoint card-local candidates.
2. Freeze intake and create the short-lived integration branch at the green
   base.
3. Apply foundation candidates in declared order and run each affected
   foundation gate.
4. Classify each card candidate against the resulting head. Replay, refresh,
   absorb, or defer it according to the table above.
5. Run the cohort consolidation audit. Reject duplicate variants, card-shaped
   runtime paths, incomplete clauses, or unowned serialization.
6. Refresh aggregate publication artifacts once.
7. Run `scripts/verify.sh` and every affected reference workload. Use the
   production adapter at this boundary.
8. If `main` advanced, perform one integration rebase and repeat the affected
   checks plus the production gate.
9. Publish one delivery commit, record it as the next green base, and classify
   waiting candidates.
10. Remove epoch worktrees after retaining the integration report and bundle
    inventory.

Two disjoint application orders must produce the same semantic cardpack and
publication tree. A mismatch fails the epoch and identifies an undeclared
dependency.

## Scheduling policy

Keep model and validation concurrency separate. Twelve Luna processes can
feed two or three fixed-path validators if measurements show that count
maximizes completed candidates per hour.

Reserve capacity by work class rather than set:

- up to three admitted independent foundation or compiler owners, with at most
  two simultaneous local Astra executions;
- the remaining slots for parsed or card-local consumers across all sets; and
- a separate validation pool with no model credentials.

The planner increases weight for a nearly complete set, but it retains at least
one slot for the oldest eligible job outside that set. Foundation jobs gain
weight from the number of reviewed consumers they unlock. Jobs that touch a
hot owner incur a conflict penalty.

Investigation can run far ahead because its output is cheap to recheck.
Implementation should stay within the selected horizon. This split keeps Luna
busy without stockpiling diffs that need refresh.

## Failure and recovery

Leases expire through database time and compare-and-set updates. A replacement
worker resumes from the latest durable attempt state. It may reuse an immutable
candidate that already reached the artifact boundary; it starts a new attempt
if the process died during editing.

Blocked implementations can retain an unverified edit checkpoint before
cleanup. One recorded terminal retry may restore its granted files and bounded
notes into a new attempt on the same immutable assignment. The checkpoint
does not carry successful checks forward. It has no candidate status, and its
new attempt must complete the normal checks and independent validation. See
[retained edit operations](card-worker-operations.md#retaining-unfinished-edits).

Record each transition in `events`. An operator retry creates another attempt
row and preserves the prior failure. A transient transport outage may reuse
the retry budget; a semantic failure, invalid handoff, or failed deterministic
gate requires review or an explicit retry.

Completed-epoch classifications are also restart state. Before filling the
implementation horizon, the coordinator reads unconsumed replay, absorption,
and refresh dispositions whose recorded delivery commit is the current base.
It consumes them from SQLite without needing the old staleness-report file.
An exhausted automatic refresh moves its job to `needs_review`, so it remains
visible to an operator without occupying an implementation-horizon slot. A
manual retry can return that same retained request and candidate to the queue;
it does not reset or conceal the automatic retry count.

### Reviewed terminal replacements

Import fresh replacement drafts on the reviewed green base before transferring
ownership. Do not reuse a terminal job ID or run the legacy broad claim release
to unblock the new jobs. Schema 15 adds `job_supersessions` without rewriting
old job envelopes, attempts, or results.

```bash
python3 scripts/card-agent-global.py prepare-supersession "$database" \
  --old-job old-job-id --replacement-job reviewed-new-job-id \
  --output replacement-review.json
```

Repeat either job option for a consolidation or split. The draft pins the old
job state and new envelopes. The reviewer fills `reviewed_by` and `reason`,
checks the successor coverage, and resolves each claim. Assign a retained
claim to a successor that requires it. To retire an obsolete non-Oracle
claim, set `target` to `null` and explain its removal in `release_reason`.
Oracle claims and claims required by the replacement jobs must transfer.

```bash
python3 scripts/card-agent-coordinator.py pause-leases "$database" \
  --reason 'reviewed terminal replacement checkpoint'
python3 scripts/card-agent-coordinator.py quiescence "$database"
python3 scripts/card-agent-global.py apply-supersession "$database" \
  replacement-review.json
```

Wait for quiescence before applying the review. A canary holding queue authority
must finish or pass its abandonment checks first. Application checks the pinned
states, retained bundles, green base, card coverage, and owner reservations in
one transaction. A stale review or failed write leaves the prior claims intact.
The transition retains old payloads and marks superseded candidates ineligible
for epochs. The replacement keeps its proposal state and any transferred claims;
create a fresh shadow plan and use normal activation to schedule it.

Retain the approved review with its registered digest. Repeating that exact
review reports `already-applied`, including after a successor fails; it does
not reset the successor or its retry history. Review a further replacement if
needed. Historical delivery reconciliation is separate: a cohort report does
not prove that a later candidate with the same job ID was deployed.
For reviewed duplicate legacy consumers, use the state tool's
[`prepare-retirement`/`apply-retirement` procedure](dark-retained-candidate-review.md#retirement-procedure).
It records the old delivery and absorbed later generations as separate facts,
preserving bundles and retry history without adding fresh-card throughput.
It cannot transfer retained claims or substitute for the integrated engine gate.

Back up the SQLite database and content-addressed artifact directory together
at epoch boundaries. Verify restore by opening the copied database, checking
foreign keys, hashing retained artifacts, and reconstructing one candidate.

## Build and test plan

### State-store tests

- Migrate a copied Dark queue and prove status parity with the existing tools.
- Race several processes for one job and prove one active lease.
- Kill a worker before and after candidate creation and prove the correct
  resume path.
- Repeat every remote inbox and outbox event and prove idempotent results.
- Run schema migrations twice and restore the database plus artifacts from a
  backup.
- Reject an invalid state transition, stale lease owner, missing artifact, or
  digest mismatch in the transaction that requests it.

### Scheduler and staleness tests

- Build a synthetic queue spanning Dark, Fallen Empires, and Homelands. Prove
  that the planner fills conflict-free slots across set boundaries.
- Change one capability revision and prove that only its dependency closure
  becomes `semantic-stale`.
- Change an unrelated frontend or documentation path and keep all card
  candidates `replayable`.
- Add a capability that absorbs a waiting candidate and prove that the worker
  retains its card evidence without the old implementation diff.
- Exercise text drift, source drift, serialization drift, and duplicate-owner
  conflict fixtures.
- Advance three epochs and prove the generation and expiry limits prevent an
  unbounded refresh queue.
- Run the planner twice over the same database snapshot and require identical
  selection and order.

### Integration tests

- Apply a foundation and consumers from two sets, then reproduce the same tree
  from retained bundles in a clean worktree.
- Apply disjoint candidates in two orders and compare semantic cardpacks,
  evidence shards, and aggregate output.
- Advance `main` during a frozen epoch and prove that the coordinator performs
  one epoch rebase without modifying candidate bundles.
- Fail one refreshed candidate and prove that unrelated nodes still enter a
  later epoch.
- Run one full production gate per completed epoch and preserve its exact
  provenance.

### Performance checks

Record cards per hour, model-slot utilization, validator utilization, queue
p50/p95, refresh rate, superseded-token cost, Git replay time, gate CPU, peak
memory, and cache size. Use `/usr/bin/time -lp` for direct Python, Rust, and
TypeScript test loops on macOS; retired instructions and CPU time provide a
more stable comparison than wall time on a loaded host. Keep wall time for
end-to-end latency and remote model work.

Run a saturation trial with one, two, and three validators. Pick the count that
maximizes verified candidates per hour without exceeding memory or disk
budgets. Do not tie validator count to the number of Luna processes.

## Implementation phases

### Phase 0: absorb the ARN/ATQ review

1. Collect the review, timing reports, immutable commits, and gate evidence.
2. Map each finding to scheduling, claims, prompts, bounded tools, validation,
   consolidation, or engine ownership.
3. Record accepted and rejected decisions with evidence and an implementation
   owner.
4. Implement accepted workflow changes on an isolated branch and run their
   focused tests.
5. Rebase Dark onto the reviewed ARN/ATQ delivery and record whether its
   conflicts, absorbed work, and gate cost confirm the review conclusions.
6. Apply any bounded rebase correction, rerun affected checks, and freeze the
   epoch-zero workflow versions.

Exit: the plan records a disposition for each measured review finding, and the
epoch-zero prompt, planner, schema, tools, and gates include every accepted
change.

Implementation status: the evidence and freeze gate is complete; the actual
ARN/ATQ review remains an external epoch-zero input. The review contract names
an ancestral start/end commit range, both set codes, the required count and
timing categories, and one or more measured findings. Every finding carries a
class, decision, reason, owner, and content-addressed evidence. An accepted
finding also names the workflow version that contains the change.

```sh
python3 scripts/card-agent-retrospective.py ingest "$database" \
  path/to/arn-atq-retrospective.json --require-pending
python3 scripts/card-agent-retrospective.py decide "$database" arn-atq-review \
  finding-id --decision accepted --reason "measured reason" \
  --owner workflow-component --adopted-version component-v2
python3 scripts/card-agent-retrospective.py reconcile "$database" arn-atq-review \
  "$state_dir/dark-rebase-analysis.json"
python3 scripts/card-agent-retrospective.py freeze "$database" arn-atq-review \
  --workflow prompt=v6 --workflow planner=v2 --workflow validator=v2 \
  --output "$state_dir/epoch-zero-retrospective.json"
```

`ingest --require-pending` separates the producing worker's observations from
the integration owner's decisions. `decide` records the independent analysis
once for each finding. After the Dark rebase and production gate, `reconcile`
requires one `confirmed`, `changed`, or `not-observed` result for every review
finding. It retains the old Dark range, actual rebase range, conflicts,
absorptions, stale dependencies, manual repair, and `/usr/bin/time -lp` gate
measurements. `freeze` rejects missing rebase analysis, missing evidence,
pending findings, and accepted changes without an adopted version. It records
the fixed workflow-version set in SQLite. When the ARN/ATQ worker publishes
its review, ingest it here, compare each result with the plan assumptions,
implement accepted changes on this branch, rebase Dark, record the rebase
analysis, and only then freeze epoch zero.
Review set membership is stored relationally with the immutable report digest.
The epoch-zero canary requires both `ARN` and `ATQ`; a review of only one set or
an unrelated workflow cannot satisfy the gate.

### Phase 1: unify local state

1. Add schema migrations, attempts, candidates, validations, epochs, artifacts,
   events, and outbox tables.
2. Move runner and phase status from JSON files into transactional SQLite
   updates. Keep JSON as exported evidence.
3. Add the cohort-boundary drain command and reject migration while any old
   worker or validator owns a live lease.
4. Add the Dark-state importer, parity report, backup, restore, and cleanup
   commands.
5. Run the existing Dark workflow tests against a copied, quiescent queue.

Exit: tools derive every live status and lease from SQLite, and a restored copy
can resume validation without scanning the old state directories.

Implementation status: complete on the workflow branch. `card_agent_store.py`
owns schema creation and transactional attempt, candidate, validation, phase,
event, and outbox records. The runner writes SQLite before exporting
`state.json`; cleanup reads the SQL attempt row. Existing queue commands retain
their job and result envelopes.

A copied Dark `production-v2` queue passed the cutover audit on 2026-09-04.
Migration imported 80 terminal attempts and registered 486 retained artifacts.
The parity pass checked those artifacts, all 80 attempts, and all 92 jobs: 658
checks, zero mismatches. That state had no legacy phase checkpoints. The live
database and state directory were not changed.

The later Ralph `dark-set-v3` run reached a drained cohort boundary on
2026-09-05. Its three published cohort branches contain every one of the 14
worker-produced verified candidates; one additional Dark card was already
verified on the base. The remaining front-loaded implementation jobs are
semantic handoffs, not runnable card-local edits: 56 compiler or parsed jobs
need shared foundation, three typed-foundation jobs need a broader foundation,
21 typed-foundation jobs need semantic review, and one typed-foundation attempt
failed operationally. Nine investigation records also remain for semantic
review.

A relocated copy of that queue exercised the real cutover path. The importer
found 11 obsolete `editing` or `correcting-result` exports whose SQLite jobs
were already terminal and unleased, plus candidate metadata containing Ralph
absolute paths. The importer now records those orphaned exports as recovered
terminal attempt history only when the job is terminal and unleased; a queued
or leased live export still blocks migration. It also resolves a retained
candidate bundle beside its copied `candidate.json` without changing the
legacy envelope. The migrated copy contains 214 attempts, 14 candidates,
1,143 artifacts, 183 jobs, and four phase checkpoints. Its parity report made
1,544 comparisons with zero mismatches, a second migration imported no new
attempts or candidates, and a backup/restore copy passed SQLite integrity,
foreign-key, artifact-digest, and quiescence checks. The Ralph source remains
unchanged until the ARN/ATQ review and epoch-zero rebase authorize the actual
cutover.

The completed cutover and verification-boundary changes passed all 194
card-agent tests in 137.9 seconds wall time, 53.1 seconds user time, and 71.9
seconds system time, retiring 40.65 billion instructions. That is a 5.2%
instruction increase over the retained 38.63-billion baseline while adding
three relocation, orphan-recovery, and verified-progress regressions.

At a Dark cohort boundary, an operator runs this cutover sequence:

```sh
python3 scripts/card-agent-coordinator.py pause-leases "$database" \
  --reason "global queue cutover"
python3 scripts/card-agent-coordinator.py reclaim-expired "$database"
python3 scripts/card-agent-coordinator.py quiescence "$database"
python3 scripts/card-agent-state.py migrate "$database" --state-dir "$state_dir"
python3 scripts/card-agent-state.py parity "$database" --state-dir "$state_dir"
python3 scripts/card-agent-state.py backup "$database" \
  --state-dir "$state_dir" --output "$backup_dir"
python3 scripts/card-agent-coordinator.py resume-leases "$database"
```

`migrate` rejects editing and validation leases plus nonterminal attempt files.
It can run twice without duplicating attempts, candidates, phase records, or
artifacts. `backup` requires a paused, drained queue and records a digest for
the database and each retained artifact. `restore` accepts new database and
state paths, verifies those digests, and rewrites artifact locations in the
restored database. Lease reclamation closes the corresponding attempt,
validation, or refresh record before it requeues work. `quiescence` includes
all three lease classes, so a cutover cannot overlook a stranded validator or
refresh worker.
Editors, validators, and refresh workers renew their owned lease while their
bounded model or verification process runs. Each renewal checks the current
owner and unexpired lease in one transaction. Heartbeat events remain in the
local audit without filling the remote status outbox.
The canary also acquires one database-held lease-authority token from a
quiescent queue. Its child workers inherit that token; a retained set-local
launcher cannot claim work after cutover. Successful completion or explicit
abandonment releases the token only after every worker lease has closed.

### Phase 2: global inventory and planner

1. Import several set inventories into `card_identities` and `card_sets`.
2. Replace wave-wide set ownership with Oracle and capability claims.
3. Add weighted conflict-free selection, fairness, hot-owner reservations, and
   the two-epoch implementation horizon.
4. Run the planner in shadow mode beside the remaining Dark work.

Exit: the planner fills available slots from several sets without duplicate
Oracle or capability ownership and without changing the live Dark queue.

Implementation status: complete in shadow mode on the workflow branch.
`card-agent-global.py` imports printing membership from the pinned Oracle
snapshot, stores reviewed jobs as `proposed`, scores jobs across set boundaries,
and writes an immutable planner report. Planning does not lease work. The
operator activates a reviewed report in one `BEGIN IMMEDIATE` transaction;
activation checks its input digest, acquires every claim, and changes the
selected proposals to `queued`.

Use the command surface in this order:

```sh
python3 scripts/card-agent-global.py inventory "$database" \
  --set-code DRK --set-code FEM --set-code HML
python3 scripts/card-agent-global.py import-drafts "$database" \
  --manifest "$drk_drafts" --manifest "$fem_drafts"
python3 scripts/card-agent-global.py plan "$database" \
  --slots 12 --output "$plan_report"
python3 scripts/card-agent-global.py activate "$database" "$plan_report"
```

`reserve-owner` holds a hot semantic, source, serialization, or path owner for
one named job. `policy` bounds proposed and active work to two epochs by
default. Horizon capacity and selection are counted in Oracle identities, not
jobs, so a multi-card mini-batch consumes one model slot but every card in its
epoch budget. The score records cards and dependent jobs unlocked, proposal
age, set completion and wait time, route and validation cost, plus owner overlap.
Jobs blocked on a non-green base retain their horizon and ownership cost but do
not consume a model slot until they become runnable.
Planner reports keep editor occupancy separate from Oracle-card horizon
occupancy, so an operator can distinguish model saturation from a full
two-epoch candidate buffer.
Selection admits at most three active typed-foundation or compiler-cluster jobs
across successive planner runs. The third Astra job waits for an existing local
slot on the same reviewed base; admission does not add a model or validator slot.
Among equally full conflict-free selections,
it requires a job from the
oldest eligible set outside a unique set-completion leader; it never sacrifices
an otherwise usable model slot to do so.
Tests exercise three-set selection, cross-set Oracle deduplication, fairness,
reservations, horizon pressure, transactional activation, and stale reports.
Rolling startup can drain an exact already-activated mixed cohort with
`--initial-prefill-plan`. Its base, planner report, and job digests are retained
in the canary configuration; existing local Astra listeners share two slots
while one candidate-validator pool drains both models. Fresh Astra identities
receive one dispatch without an invented retry counter; recovery identities keep
their admitted retry floor. A queued Astra job with any prior attempt cannot be
redispatched. Later build-time overlap remains Luna-only.
Selection first maximizes occupied conflict-free editor slots, then applies the
weights to plans with equal occupancy; a high-value foundation job cannot make
an otherwise usable worker sit idle.
If the weighted greedy passes underfill, a target-bounded conflict search finds
a fuller independent set. It removes claims unique to one job and collapses
equivalent or dominated contention sets first, but only when their card count,
foundation-slot cost, fairness class, and score make the replacement safe.
This preserves maximum slot occupancy without turning hundreds of card-local
jobs into a combinatorial scan.

The 2026-09-04 Dark shadow run used a copied `production-v2` queue and the
verified pinned Scryfall snapshot. It indexed 119 DRK, 102 FEM, and 115 HML
Oracle identities, adopted six byte-format-different but semantically identical
legacy jobs, and imported 63 reviewed Dark proposals. The planner correctly
selected no new work because the copied queue's twelve active jobs already
filled the two-epoch horizon; all 63 proposals were retained as
`horizon-full`. Neither the live queue nor its worktrees were changed.

The 2026-09-05 `dark-set-v3` cutover shadow exposed and corrected an inventory
boundary error: `parsed` had been counted as implemented even when set
verification remained pending. Global inventory now records `verified` as a
distinct higher state, counts only verified identities as implemented, and
advances that state only through epoch promotion or reviewed absorption. Set
progress is refreshed in the same transaction. The corrected Dark inventory
contains 15 verified identities, seven parsed-but-pending identities, and 97
unsupported identities; Fallen Empires and Homelands remain at zero verified.

Importing the 73 reviewed Dark drafts into the migrated copy produced no new
proposals because each corresponding legacy job already has terminal attempt
history. The planner therefore stopped with no runnable reviewed proposal. That
is the intended semantic checkpoint: after the ARN/ATQ review and Dark rebase,
review the shared-foundation handoffs against the new owners, absorb completed
work, and propose only the still-needed foundation nodes and their consumers.
Do not reset the terminal set-local jobs merely to fill model slots.

### Phase 3: epochs and staleness

1. Add intake freeze, ordered epoch nodes, capability revision digests, and
   the staleness classifier.
2. Add deterministic candidate replay and absorption checks.
3. Add generation, expiry, and dependency-closure enforcement.
4. Prove a synthetic multi-set epoch through a clean delivery branch.

Exit: one promoted cohort advances the base and creates a bounded, correct set
of replayable and stale candidates.

Implementation status: complete at the coordinator layer. The epoch tool
freezes verified candidates at one base, adds verified implementation
dependencies, orders foundation work first, and rejects intake over the card,
generation, or lifetime bounds. Completion verifies that the delivery commit
descends from the frozen base and contains each selected candidate's blobs.
It then records capability revisions and marks the delivered Oracle identities
implemented.

After a delivery, `classify` compares each waiting candidate with current
source and capability revisions before attempting a clean Git replay. It emits
`source-stale`, `semantic-stale`, `absorbed`, `replayable`, `text-drift`,
`conflict-review`, or `expired`. `replay` consumes the one deterministic replay
allowance for that job and epoch, creates an immutable bundle at the new base,
and returns the result to independent validation.
An unconsumed automatic disposition is classified again when another delivery
advances the base. The new epoch row becomes its current replay or refresh
authority while the older row remains audit evidence. This lets work wait
without refreshing against every intermediate commit.
`absorb` takes no model slot: it checks the candidate's declared evidence on
the new base, records the report and log, retires the redundant candidate and
claims, and marks its Oracle identities implemented.

```sh
python3 scripts/card-agent-epoch.py freeze "$database" \
  --base-commit "$green_base" --workflow prompt=v5 --workflow planner=v1 \
  --output "$epoch_manifest"
python3 scripts/card-agent-epoch.py complete "$database" epoch-0001 \
  --delivery-commit "$delivery_commit"
python3 scripts/card-agent-epoch.py classify "$database" epoch-0001 \
  --new-base "$delivery_commit" --output "$staleness_report"
python3 scripts/card-agent-epoch.py replay "$database" epoch-0001 "$candidate" \
  --new-base "$delivery_commit" --bundle "$replayed_bundle"
python3 scripts/card-agent-epoch.py absorb "$database" epoch-0001 "$candidate" \
  --new-base "$delivery_commit" --report "$absorption_report"
```

The test suite builds candidates in temporary Git repositories. It covers
dependency closure, a three-set delivery commit, source and capability drift,
absorption, text-only conflicts, semantic conflicts, expiry, and single-use
deterministic replay.
Classification also advances the owning job. An expired candidate releases
its claims and returns the same reviewed intent to the proposal pool on the new
base. Source drift or an incompatible claim moves the job to `needs_review`
and retains its claims until a new investigation or foundation decision
supersedes it. Those claims remain visible to the planner and block only
overlapping work, while the review job itself no longer consumes implementation
horizon capacity. Every retained claim is authoritative regardless of job
status: status controls model and horizon capacity, not ownership. Failed,
refused, and review-bound jobs therefore cannot create shadow plans that
activation would reject on the same claim.

### Phase 4: Luna refresh role

1. Add the concise refresh prompt, result contract, helper context, and path
   audit.
2. Exercise all six refresh outcomes on frozen historical candidates.
3. Require fixed-slot verification after `reused` or `adapted`.
4. Measure model cost and compare refresh with clean reimplementation.

Exit: the refresh worker repairs text drift, identifies absorbed work, and
stops on semantic conflict within its retry limits.

Implementation status: the bounded refresh role and deterministic contracts
are complete on the workflow branch. `card-agent-refresh.py` queues only
classified candidates selected for the next epoch. A request gets one lease,
one Luna/max attempt in a detached worktree, the original patch, current owner
excerpts, failure evidence, and the original path and capability grants.

The refresh prompt is shorter than the implementation prompt and accepts six
outcomes: `reused`, `adapted`, `absorbed`, `semantic-conflict`, `needs-review`,
and `refused`. The executor checks the exact result shape, reruns the bounded
card gate and path audit for patch or absorption outcomes, and confirms that
`reused` did not change the deterministic replay. Reused and adapted work
becomes an unverified candidate, so the existing fixed-slot validator must pass
before epoch intake.

```sh
python3 scripts/card-agent-refresh.py enqueue "$database" epoch-0001 "$candidate" \
  --new-base "$green_base" --failure "$failure_report"
python3 scripts/card-agent-refresh.py work-once "$database" \
  --worker refresh-1 --state-dir "$state_dir"
python3 scripts/card-agent-refresh.py status "$database"
```

SQLite enforces one Luna refresh per job and epoch. The candidate lifecycle
enforces two refresh generations and a two-epoch lifetime. Tests drive all six
outcomes, including unchanged replay and adapted-patch candidate creation;
both successful paths return to independent validation. Refresh leasing is
scoped to the selected epoch. One transient executor failure may create a new,
attempt-scoped retained directory; the retry count is durable, so restarting
the launcher cannot reset or exceed that budget. A later coordinator run
resumes unconsumed classifications from the completed epoch and its delivery
commit, not from an ephemeral JSON report. Terminal refresh failure becomes
explicit review work and stops consuming horizon capacity; an operator can
still authorize a further attempt without changing the retained automatic
retry count.
The coordinator selects automatic dispositions by Oracle-identity count up to
the next epoch's capacity. It refreshes only that subset, carries the rest
forward, and backfills a freed slot when replay, refresh, or validation ends in
a terminal result. A failed stale candidate therefore cannot prevent a later
independent candidate from filling the epoch.
An exhausted refresh leaves that candidate failed for review but does not stop
an independent replayable candidate from entering the next epoch. Only a
launcher failure without matching durable failed rows aborts the canary.

### Phase 5: remote projection

1. Add an authenticated Worker endpoint and D1 migrations for the status
   projection and operator inbox.
2. Send local outbox events with idempotency keys and import operator requests.
3. Test local Wrangler D1, remote outage recovery, duplicate delivery, and
   delayed status.
4. Add an operator page for queue, set, capability, epoch, and failure views.

Exit: you can inspect and steer the queue remotely while local SQLite retains
all scheduling and correctness authority.

Implementation status: complete in local Wrangler shadow mode on the workflow
branch. `workers/card-coordinator` owns a separate D1 database, an authenticated
status page, idempotent event ingestion, and an append-only operator inbox.
`card-agent-remote.py` sends the local outbox and a source-head cursor, imports
each request once, applies it in one local SQLite transaction, and acknowledges
the result only after that transaction commits.
The projection includes delivery builds, retrospective findings, the retained
ARN/ATQ review and Dark rebase analysis, and canary comparison status. The
operator page exposes builds, reviews, and canaries as separate filters, so the
required review-to-rebase-to-canary chain is inspectable without opening the
authoritative local database.

Remote actions are deliberately narrow. Pause and resume target the whole
queue. Retry and priority changes target inactive jobs. Owner reservations
target one claim. Approval targets an immutable planner run and repeats its
input-digest, conflict, reservation, and claim checks. The Worker cannot assign
a lease, mutate a candidate, or declare an epoch complete.
Every retry requires an operator reason. A retry of an exhausted refresh
restores the retained candidate and refresh request without resetting its
automatic retry count. Semantic conflicts and source drift remain
`needs_review` until local investigation or foundation replanning produces new
intent; the remote control plane cannot turn either state back into an edit on
an obsolete base.

```sh
scripts/check-card-coordinator-worker.sh
VIZIER_CARD_QUEUE_SYNC_TOKEN=... \
  python3 scripts/card-agent-remote.py sync "$database" \
    --url https://vizier.fyi/card-queue
```

The check uses a temporary local D1 database. It submits the same event and
operator request twice, proves one stored effect, leaves a deliberate source
head gap visible in the cursor, and exercises both authentication boundaries.
Python tests cover an unavailable remote, retry after recovery, duplicate
local import, rejected commands, and a heartbeat with no pending events. Hosted
provisioning remains an operator release step because it creates Cloudflare
state and production secrets.

### Phase 6: unattended multi-set canary

1. Start from the first green base after Dark and Arabian Nights/Antiquities
   consolidation.
2. Queue the remaining Dark work plus a bounded Fallen Empires slice.
3. Review the investigation drafts at the existing semantic authority boundary,
   then let the coordinator plan, edit, validate, refresh, and prepare two
   epochs without conversational supervision.
4. Review and publish the delivery branches, then compare throughput and
   intervention time with the set-local run.

Exit: two epochs complete without duplicate mechanics, unbounded refreshes,
manual worktree cleanup, or per-candidate rebases.

Implementation status: the epoch promotion service and unattended canary
driver have passing coordinator tests. The 2026-09-05
[launch audit](card-independent-lanes.md) found Linux command,
trusted environment, and promotion-scope defects that the mocked build tests
do not cover. Fix those paths and run a model-free Linux rehearsal before the
live two-epoch canary and reviewed ARN/ATQ rebase. The isolated Linux rehearsal
has since passed focused validation, publication, the production gate, and
acceptance of a retained Sunken City patch. This proves the process on a
historical engine baseline, not compatibility with the final ARN/ATQ engine.
`card-agent-epoch-build.py` reconstructs every candidate from its retained
bundle, runs its focused check, verifies a second dependency-valid application
order against the same candidate tree, runs the consolidation check, refreshes
aggregate publication artifacts once, and runs the production gate once. It
records per-stage CPU, memory, and `/usr/bin/time -lp` counters when the host
provides them.

Trusted verification uses a unique `verify.sh --report` path under the
attempt's state directory. Keep those JSON reports and logs outside reusable
targets. The coordinator registers their digests for backup, including failed
validation and epoch bisection. It rejects successful gate exits with missing
or invalid reports. The independent validator also keeps declared performance
reports in the attempt directory instead of overwriting the slot's prior run.

A ready build also retains `delivery.bundle` beside its report and registers
the bundle's digest for the same backup. It contains the complete integration
through publication and any one-time rebase, with the frozen epoch base as its
Git prerequisite. Keeping the candidate bundles alone would lose generated
publication changes if the executor checkout were lost before publication.
Bundle creation or verification failure prevents a ready result. Recovery
requires a checkout containing the frozen base: restore the SQLite/artifact
backup, resolve `delivery_bundle.sha256` through the restored artifact table,
verify the bundle, and fetch its `HEAD` into a new integration branch. The
normal `accept` command still checks the delivered candidate bytes; recovery
does not bypass it. Real Git tests cover both unchanged and advanced main,
off-path executor loss, restored artifact paths, and idempotent acceptance.
Backups also reject an active epoch build or a still-running canary, even when
all editor leases are paused. Finish the run, or use the existing locked
abandonment procedure after a coordinator crash, before taking a backup.

If the named publication base advanced from the frozen base, the service
rebases the complete integration branch once. It then repeats focused checks,
the aggregate refresh, and the production gate. It records but does not chase a
second advance. A failed combined gate triggers at most five subset gates to
isolate a candidate or classify a cross-candidate interaction. Failed branches
and all temporary worktrees are removed; a passing branch remains for review.
Acceptance is a separate idempotent command that rechecks candidate bytes and
updates capability revisions.

```sh
python3 scripts/card-agent-epoch-build.py build "$database" epoch-0001 \
  --worktree "$state_dir/epochs/epoch-0001" \
  --branch card-agent/epoch-0001 \
  --report "$state_dir/epochs/epoch-0001.json" \
  --current-main origin/main
python3 scripts/card-agent-epoch-build.py accept "$database" \
  epoch-0001:build-1
```

`card-agent-canary.py` owns the bounded cycle after semantic review. It fills a
two-epoch horizon from reviewed global proposals, runs up to twelve editors and
two fixed validators by default, freezes and builds each epoch, classifies work against
the new delivery commit, deterministically replays eligible candidates, and
uses two refresh workers for the stale subset. Measure the two-validator
baseline before raising validators to three or refresh workers to four.
It chains the second
epoch from the first delivery without pushing or changing `main`. Passing
integration branches remain for human publication review; temporary worktrees
are removed.
An editor, validator, or refresh that exhausts its retry budget remains a
durable failed row and does not abort unrelated verified work. A launcher error
without a matching terminal row remains systemic and stops the run.
Before acquiring queue authority, the canary checks free space and runs
`scripts/check-tools.sh all` in the analyzed checkout with a two-minute
deadline. The host service must supply the pinned toolchain on `PATH` and
`CHROME_BIN` when needed; the launcher does not change the host environment.
Editor and validator automatic retry counts live on the job row and increment
in the same coordinator transaction that requeues the work. Restarting a
launcher therefore cannot reset either budget; an explicit operator retry is
still available and remains visible in the event history.

The driver intentionally does not approve its own investigation output.
Investigations may drain unattended through `card-agent-phase.py investigate`,
but their draft manifest must be reviewed and imported with
`card-agent-global.py import-drafts` before this command can select it. That is
the one planned semantic exit point, not a request for continuous supervision.

```sh
python3 scripts/card-agent-canary.py run "$database" \
  --review-id arn-atq-review \
  --base-commit "$green_rebased_base" \
  --state-dir "$state_dir" \
  --slot-root "$slot_root" \
  --report "$state_dir/canary/report.json" \
  --publication-ref origin/main \
  --epochs 2 --max-cards 16 \
  --workers 12 --validators 2 --refresh-workers 2
python3 scripts/card-agent-canary-compare.py "$database" "$canary_id" \
  --output "$state_dir/canary/comparison.json"
```

If the coordinator process is killed, pause new leases, reclaim expired worker
leases, verify quiescence, and close the retained top-level run before starting
another canary:

```sh
python3 scripts/card-agent-canary.py abandon "$database" "$canary_id" \
  --state-dir "$state_dir" --reason "coordinator process exited"
```

The abandonment path is protected by the same process lock as `run`. It marks
an in-progress epoch and build failed, removes only their recorded temporary
worktree and branch, and leaves candidate bundles, attempts, validations, and
events intact.

The durable report records the exact workflow versions, epoch branches and
commits, cards per hour, queue latency, editor and validator utilization,
refresh rate, observed model and superseded-token cost, gate instructions,
CPU, memory, and cache size. A stage or evidence-measurement failure marks the
run and its in-progress epoch failed. It never reports success after partial
measurement. It derives manual intervention count and request latency from
applied operator records; any operator request during the run fails the
unattended-canary criterion instead of leaving a hard-coded zero in the report.
The separate comparison command verifies both retained report digests,
requires a publication-ready canary, and stores one immutable pass/fail
comparison in SQLite. Passing requires strictly higher verified cards per hour
and no increase in manual intervention time. Publication review requires this
comparison, not an informal reading of console timing.
Migrated candidates remain eligible for integration and staleness coverage,
but they do not inflate throughput. The report separates delivered, fresh, and
pre-existing card counts; `cards_per_hour` uses only cards whose origin
candidate was created after the canary started. The comparison rejects a run
that merely promotes previously completed work.

The complete card-agent suite passed 191 tests on 2026-09-04 after the final
restart, retry, ownership, saturation, and scheduler-capacity audit. On the
loaded development host it took 176.2 seconds wall time, 68.4 user seconds,
92.5 system seconds, and 38.63 billion retired instructions. The test count is
up 9.8% from the prior 174-test run while retired instructions are up 4.9%.
Use the instruction count as the local regression baseline and reserve wall
time for the live end-to-end canary.

The remaining phase work is the measured live canary. Do not run it from the
current Dark state. Drain at the cohort boundary, ingest and analyze the full
ARN/ATQ review, implement every accepted workflow change, freeze those exact
versions, then establish the first green rebased base. Run the canary only from
that commit. Compare its report with the retained set-local baseline before
publishing either branch.
The first base must equal—not merely descend from—the commit recorded by the
Dark rebase analysis. The canary command also requires a clean coordinator
checkout at that exact commit, ensuring the frozen prompts, planner, schema,
validator, and gate are the code that actually executes. Before acquiring its
lease authority, it re-hashes both the retained ARN/ATQ review and Dark rebase
report against their SQLite artifact digests.

## Acceptance criteria

- One SQLite database supplies all authoritative local job, attempt, lease,
  candidate, validation, epoch, and transition state.
- One Oracle identity and one capability revision have one active owner across
  all sets.
- The planner uses every safe model slot when a conflict-free eligible job
  exists.
- A promoted epoch marks only the dependency closure of changed capabilities
  stale.
- A candidate receives at most one deterministic replay and one Luna refresh
  per epoch, two refresh generations in total, and a two-epoch lifetime.
- Workers never rebase, commit, push, edit aggregate publication files, or
  resolve semantic conflicts.
- The promotion service performs one aggregate refresh and one production gate
  for each published epoch.
- The current Dark branch requires one integration rebase after Arabian Nights
  and Antiquities land, not one rebase per retained candidate.
- The epoch-zero workflow records and tests its response to every measured
  ARN/ATQ review finding before the Dark rebase, then records whether the
  rebase confirms or changes those findings before the freeze.
- The cutover imports no live editing or validation attempt, and the old and
  new coordinators never lease work at the same time.
- Crash recovery preserves leases, attempt history, candidates, and validation
  evidence.
- Queue backups restore with all artifact digests intact.
- D1 mirrors status and accepts idempotent operator requests without becoming
  a second writable scheduler.
- The canary records throughput, CPU, memory, cache, refresh, and model-cost
  evidence and improves verified cards per hour over the set-local baseline.

## Deferred choices

- Move scheduling authority to D1 only after workers need several hosts and a
  remote coordinator can pass the lease and outage canary.
- Mirror candidate bundles and logs to R2 after local backup and restore work.
- Tune epoch sizes, fairness weights, candidate lifetime, and validation slots
  from canary measurements.
- Add more set-specific release policy without splitting the execution queue.

## Cloudflare references

- [D1 local development](https://developers.cloudflare.com/d1/best-practices/local-development/)
- [D1 read replication and Sessions](https://developers.cloudflare.com/d1/best-practices/read-replication/)
- [D1 Wrangler commands](https://developers.cloudflare.com/d1/wrangler-commands/)
