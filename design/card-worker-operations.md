# Card worker operations

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

The [card-lane handoff](player-view-card-lane-handoff.md) defines
repinning, preservation of candidate receipts and PlayerView admission.
The card pipeline publishes to Vizier main.

## Placement

| Work | Profile | Host |
|---|---|---|
| Parsed cards, compiler clusters, reviewed leaf foundations | Luna / max | Ralph |
| Foundation or epoch semantic review | Astra / xhigh | This Mac |
| Scoped epoch repair assignment | Astra / xhigh, read-only | This Mac |
| Reviewed structural repair | Astra / xhigh | This Mac |
| Measured optimization | Astra / xhigh | This Mac |
| Independent native validation and integration gates | No model | Ralph |

`scripts/card_agent_profiles.py` owns these choices. Card jobs may add
`execution_profile: astra-implement` or `astra-optimize`; no field means
`luna-edit`. The Mac operator may run the Astra roles through Claude Code
instead; see [model backends](card-agent-backends.md). The normal worker cannot lease Astra jobs. The local bridge has
three shared Astra slots, within the twelve-editor cap. An unavailable Mac leaves that
work waiting; it does not change models or hosts.

Keep one writable SQLite coordinator on Ralph. The local worker leases through
SSH, fetches the immutable Git base, executes in a detached local worktree,
and returns digest-checked bundles and reports. It neither copies SQLite nor
writes main. Codex tool shells inherit no environment; the SSH supervisor does
not pass its agent socket, queue authority or database location to the child.
The Codex sandbox is not a container-level confidentiality boundary. Use the
isolated-container executor before accepting untrusted task authors.

Keep `inherit=none`, but supply the tool PATH through
`card_agent_sandbox.py`. On Ralph, an empty PATH made Codex select its bundled
`bwrap`; Ubuntu's AppArmor profile covers `/usr/bin/bwrap` instead. Do not
disable AppArmor or network isolation to work around this. Run the token-free
`python3 scripts/card_agent_sandbox.py preflight` on each executor host before
admission. Worker startup and model launch perform this check; an operational
exit pauses leasing and stops the pool before its retry/split phase.

Model checks use their disposable worktree's `target` directory, regardless
of an inherited `CARGO_TARGET_DIR`. The supervisor probes writing and locking
that directory before model launch. Trusted executor and validator checks keep
their separate shared caches; do not grant models write access to those caches.
Attempt cleanup removes the model build directory with its worktree. These
model builds start cold; optimize cache reuse through a separate model-owned
slot if measurements justify it.

### Disk admission and cleanup

Startup requires 10 GiB free on each destination filesystem; new jobs require
8 GiB. On low space, admission attempts one cache cleanup, measures free space
again, and fails only if the reserve remains unmet. This does not retry or
reset a card's implementation budget.

The canary checks its validator slot root at startup. Set
`VIZIER_CARD_CACHE_ROOTS` to that absolute root in the supervisor environment
for job-level cleanup too (use the host path separator for several roots).
Verification strips this setting before running nested tests. The cleaner
examines at most two registered slots, oldest use first, taking each
existing `slot.lock` without waiting. It removes only `debug`, `fast`,
`verify-checks` and `verify-minimal` beneath `slot-NN/worktree/target`, stopping once space
meets the reserve. Release builds, sources, logs, receipts and bundles remain.
The slot lock protects active checks; recently released caches can be reclaimed
under pressure. Active, unregistered and symlinked caches remain. Legacy caches require
an operator check or a normal verification run to register them.

Admission logs a `capacity-cleanup-retry` record with the removed paths, errors
and remaining bytes. Rebuilding restores removed cache contents. A cleanup
error does not suppress the final space check or start a retry loop.

The integration cache may use a dedicated temporary filesystem through
`VIZIER_CARD_AGENT_EPOCH_TARGET_DIR`. Stop and drain the parent before moving
an existing cache or changing this setting. Check executable mounts, available
memory and space on both filesystems; a tmpfs cache consumes RAM and does not
remove the coordinator filesystem's admission reserve. Keep SQLite, bundles,
reviews and logs on durable storage. A reboot may discard this cache: rebuild
it, never reconstruct queue acceptance from it.

On September 9 UTC, the paused Ralph parent retained its integration release
cache at `/tmp/vizier-lanes-build-cache-OA5l611y/epoch-target`. Idle integration
debug outputs, validator native/Wasm release caches and five untracked npm
dependency caches were reclaimed after checking queue quiescence, slot locks
and artifact references. The manual release-cache cleanup is not a broader
automatic deletion policy. Events `idle-cache-cleanup-intended` and
`idle-cache-cleanup-completed` retain the exact targets. No game data or
candidate evidence was removed.

## Concurrency and rollout

Use `card-agent-pipeline.py` to run the edit drain with candidate validation.
It starts validation as candidates arrive, using one launcher and two fixed
validator slots. It joins both pools and checks for the final candidate before
the canary freezes an epoch. Keep model build directories separate from the
trusted validation caches.

After a completed edit, the executor audits the exact grant and packages an
unverified commit/bundle; it does not repeat the model's scoped check. Model
check status remains advisory and grants no verification credit. On September
8, the source-duration correction's intermediate local check spent 163.1
seconds compiling the same scoped test/adapter targets again (37.86 + 71 +
54.24 seconds), with only 0.001 seconds waiting for the shared lock.

Ralph still reconstructs the exact bundle, checks provenance and authority,
runs scoped Rust/compliance/card-evidence/Oracle checks, and retains the
foundation publication and full gate. Scoped checks must leave the candidate's
HEAD, tree, index and files unchanged; regenerating a different support or
evidence shard fails instead of crediting the original bundle. The same guard
runs before the passed receipt, after any disposable publication is restored.
Semantic review and the integration production gate remain separate requirements.

Compiler/foundation `check` refreshes the pinned canonical source first, exposing
only assigned Oracle rows while building and running the compliance adapter.
The helper restores the original catalog bytes and permissions before promotion
or audit, including after check failure; parent-directory tampering instead
fails closed without writing through the changed directory. This prepares newly compilable named cards;
it grants no behavior credit and does not publish support/evidence or aggregates.
Foundation prompts should retain canonical named-card witnesses, not replace
them with local definitions when the base catalog predates the new capability.
`case-check` and `check` parse each assigned set case with the compliance lexer
and require a named catalog instance in state (including ordered zones) or a
named cast. Case titles, comments and local `@` definitions do not count.
Supporting fixtures remain allowed. This preflight catches missing card
witnesses before Rust compilation; review still checks the behavioral proof.

Implementation editors run `case-check`, declared `test`, `check` and `audit`,
then submit unverified work. `performance_workloads` names independent-validator
obligations. Full workspace lint, release benchmarks and production gates belong
to independent validation/integration unless the contract assigns editor
investigation or reproduction. Astra optimization retains its baseline/after
measurement requirements. The September 8 R2 editor reported 210 seconds for
workspace Clippy and 157 seconds for its release benchmark build. These are
observed build times; no savings are measured here.
OpenAI's [Astra testing guidance](https://developers.openai.com/api/docs/guides/latest-model#testing-and-verification)
recommends completing required checks and limiting repeats or broader tests to
new changes, failures or unresolved concerns.

Both launchers stop sibling process groups after a worker exits with an
operational failure. They retain bounded retries for recorded edit/check
failures. An operational validation failure pauses admission; it must not
consume a semantic retry. The canary retains its failure and recovery gates.

Hold four editor slots until the two-epoch canary passes its native gates and
Astra/xhigh review. Then try eight when enough claim-disjoint jobs are runnable;
compare accepted cards per hour, candidate wait time, review backlog, retries
and resource pressure. Try twelve after another complete cycle improves
throughput. Keep two validators during these comparisons. The three local Astra
slots permit independent repairs or a repair beside review; they do not permit
two writers for one epoch or shared semantic owner.

`card_agent_resources.py` owns the fixed model-slot limits. Mixed initial
prefill reserves three of twelve slots for Astra, leaving at most nine Luna
editors; the configured six-Luna pool is unchanged. Adding a third listener
requires the normal quiescent executor rollout, not a live pin update. This
capacity change grants no additional attempts, checks, repairs or reviews.

During a retained repair wait, the canary can stage admitted, claim-disjoint
Luna jobs and at most two additional Astra implementation jobs from the accepted
base for the next epoch. Astra staging records exact job digests under the same
canary, reserves repair capacity, and stays inside the three-Astra and two-epoch
horizon limits. A staged Astra assignment must have no previous dispatch;
replacement jobs retain their reviewed one-shot floor. This grants no retry.
The current frozen intake does not change. One validation launcher checks
candidates as they arrive. Editors join before integration continues. Failure
closes the staging scope; normal failed-canary fencing revokes remaining remote
leases. Older-base jobs require normal replay/refresh; they are not eligible
for this staging path. Build/review overlap remains Luna-only.

Roll workflow code at a quiescent boundary. Pause claims, let active work finish,
save a verified queue/artifact backup and advance the dedicated executor pins.
Resume with the same source base and retained candidates. Do not change an
active model's tools, rerun successful edits or reset another worker's tree.

### Roll forward after an externally integrated repair

Use `card-agent-baseline.py` when the owner has merged a rejected epoch's
repair into a separately validated baseline. Pause and drain the queue, then
back up SQLite and its artifacts before preparing the receipt:

```sh
python3 scripts/card-agent-baseline.py prepare DB \
  --epoch-id EPOCH --candidate-id CANDIDATE --target-commit EXACT_BASE \
  --gate-report PRODUCTION_REPORT --repo REPO --output REVIEW.json
```

Review the exact snapshot, target ancestry, published card evidence and gate.
Fill `reviewed_by` and `reason`, then run `apply DB REVIEW.json --repo REPO`.
This retires the rejected epoch and releases its selected job's claims. It
does not accept the rejected build or reset attempt, review or lifetime budgets.
The receipt retains the previous rows. It rejects changed snapshots, missing
evidence, active leases and post-gate source changes; existing design Markdown
changes are permitted and recorded.

Create a fresh retrospective and green waves for the new source base. Use
normal reviewed job supersession for candidate-free unfinished assignments,
including a reason for any new-assignment retry allowance. The old retry
counters remain on the old jobs; successor counters do not inherit them.
Pin both executors and run `card-agent-coordinator.py resume-leases DB` before
starting a new bounded canary; starting the canary does not clear a pause.
Keep accepted old
epochs and failed canary reports as history, without counting them as new work.

### Retaining unfinished edits

An abandoned implementation retains a bounded, unverified checkpoint before
its worktree is cleaned. It contains only granted regular files and bounded
diagnostic notes, tied to the exact source, assignment, path grant and attempt.
It is never a candidate or validation receipt.

The normal `retry-terminal` authorization can restore that checkpoint into one
new attempt of the same assignment. The coordinator records the parent and
artifact digest; changed source, grants, files or stale leases fail closed.
The new attempt must rerun focused tests, candidate checks, authority audit and
independent validation. No retry or candidate-lifetime counter is reset. Old
attempts without a checkpoint start normally; do not reconstruct a candidate
from an agent's transcript.

For an existing candidate whose independent validation failed, the owner can
review one same-assignment edit continuation at a paused, authority-free,
quiescent boundary:

```sh
python3 scripts/card-agent-coordinator.py retry DB JOB_ID \
  --resume-candidate JOB_ID:g1 --validation-id JOB_ID:g1:v3 \
  --reason "Explain the diagnosed defect and the bounded correction"
```

Use the exact latest failed candidate and validation IDs, with a reason of at
most 500 characters. The coordinator retains the prior job, candidate, failure
receipt and bounded log notes, then extracts only granted regular files from
the trusted bundle's exact candidate commit. It checks the base, grant, history
and executor pin before recording `candidate-retry-authorized` and performing
the normal retry. The existing unverified draft transport restores those files
and the operator guidance for the immediately next attempt. It carries no
successful checks or validation credit. Verified candidates are ineligible.

One candidate authorization cannot issue another attempt or an automatic editor
retry. A later failed candidate requires a new explicit owner decision. Existing
attempts, failed validations, candidates, counters and lifetime records remain;
the eventual next candidate generation inherits the same assignment's lifetime.
Do not combine this command with `--automatic-limit`, directly mutate job grants,
or replace a pending epoch's admitted repair manifest.

If the diagnosed failure requires an existing Rust test owner outside the grant,
the owner can add `--scope-amendment REVIEW.json` to the same command. This is one
explicit additive test-scope decision per job, not an automatic scope expansion.
The `card-candidate-test-scope-v1` document binds the original job digest, exact
candidate ID/commit/bundle digest and latest failed validation. It also records
`approved_by`, `reason`, 1–4 `added_paths` and `added_evidence` containing only
compiler, roundtrip and runtime test selectors. Each added package needs exact
test evidence; production, codec and timing-policy owners are ineligible.

The coordinator checks existing regular test files at both base and candidate,
free ownership and reservations, and the same paused boundary twice before
requeueing. It preserves all previous paths, requirements, profiles, intake and
history. The original bundle is audited under its original grant before its
unverified checkpoint is bound to the amended assignment. A separate retained
amendment and retry receipt authorize a pending epoch's handoff; its original
repair manifest stays unchanged.

Keep the actionable correction in `--reason` (500 characters); the amendment's
longer reason is audit evidence, not editor guidance. The editor still runs its
focused checks, independent validation still checks the complete candidate, and
the integrated tree still needs semantic review and its full gate. Reducing
irrelevant fixture setup must retain real choices, assertions and replay
coverage. Do not reinterpret CPU measurements as permission to pass a failed
wall-time limit.

### Automatic repair supervision

Foundation validators first audit and check the immutable candidate. Before
the full fast gate, the trusted publisher generates indexes, cardpacks and
client artifacts in that validator's detached tree. The validator permits
only declared generated output paths and retains the binary diff, prepared
tree identity and preparation CPU/wall time with the gate report. It restores
the original candidate after the check, including a failed check. Unexpected
source changes quarantine the slot for inspection.

This preparation does not replace a candidate bundle or publish a card. The
epoch builder still regenerates aggregate artifacts, requests a tree-bound
semantic review and runs the production gate before acceptance. Do not pass
unindexed foundation candidates straight to `verify.sh`, waive index checks,
or grant global generated files to the card editor. Preparation currently
runs per foundation candidate; use its recorded cost to assess later reuse.

The coordinator extends `policy/required-tests.json` with exact library tests
declared in the trusted candidate jobs. It preserves existing test names,
required sentinels and other policy fields. The unchanged gate must execute
the resulting exact inventory; removals, missing declarations and undeclared
additions still fail. Validators retain this derived change with their
publication diff. Epoch builds apply the same extension before review and
gating, including after a rebase and during bisection. Agents do not receive a
grant to rewrite the inventory.

The canary handles a rejected epoch review with the `astra-supervise` profile,
then the existing repair editor, independent validator and fresh reviewer.
No per-finding command is needed. Both executor checkouts must include the
supervisor profile before resuming; a listener on an older revision cannot
lease it. Keep the live canary on its frozen workflow until it stops.

Inspect the bounded task without spending tokens or changing queue state:

```sh
python3 scripts/card-agent-supervisor.py /absolute/coordinator/queue.sqlite epoch-0001
```

Use the dashboard's supervisor role and per-model/per-card costs to follow the
attempt. `supervisor-enqueued`, `supervisor-finished` and the supervisor receipt
on `epoch-repair-admitted` retain the decision chain. A pending planner reuses
its job after restart. A failed/refused/deferred proposal does not launch a new
planner or transfer claims. Inspect its reason; do not reset the budget.
The [authority policy](card-workflow-model-escalation.md#supervisor-authority)
lists the scope and the deferred-cohort limitation.

### Resume an approved contract escalation

During implementation, run `case-check`, then `test` to debug the declared Rust
evidence. `test` accepts only exact assigned names, runs under the build-slot
lock, reports failures across tests/packages, and has an eight-pass budget.
It neither generates promotion evidence nor marks a candidate valid. Run
`check` after these tests pass; its separate three-pass budget and the trusted
executor/independent validation remain mandatory. Counters are retained together.

If the old fail-fast check loop exhausted a terminal attempt, first fix the
workflow at a paused boundary, then use the normal operator command:

```sh
python3 scripts/card-agent-coordinator.py retry-terminal DB JOB_ID \
  --reason "Explain the corrected process defect and why this attempt can now finish"
```

This allows one terminal retry per job, only on a paused, quiescent queue and
without a candidate. It records the reason and complete prior job row before
requeueing the same assignment. It does not reset automatic retry counts,
scope-amendment limits, candidate lifetime, or review budgets.

For card-engine foundation/compatibility failures, the canary now requests an
Astra/xhigh decision under `card-foundation-authority-v1`. No human approval
file is needed. The supervisor records the strategy and exact proof; admission
retains an `approved_by: astra:<job-id>` receipt. Old scope refusals get one
versioned successor without changing their attempts or the epoch review cap.
See [delegated decisions](card-workflow-model-escalation.md#delegated-foundation-decisions).
The manual procedure below remains available for work outside that delegation.

Keep the queue paused. Prepare a complete `card-epoch-repair-v1` manifest using
the retained candidate's cards, claims, required paths and evidence. Give the
replacement its green base, exact shared-owner paths, Astra implementation
profile, foundation witnesses, compiler/runtime tests and serialization proof.
Put the owner's compatibility decision in its `contract_spec`.

An owner approval file has these fields:

```json
{
  "manifest_sha256": "SHA-256 of the exact repair manifest file",
  "approved_by": "integration owner",
  "reason": "Approved scope and why it is needed",
  "supervisor_job_id": "retained owner-review supervisor ID",
  "serialized_boundaries": ["sorted", "exact", "claims"],
  "compatibility_decision": "Reserved versions/tags and old-data behavior"
}
```

Admit through the normal command, then restart the canary. Do not edit job
status, counters or candidate history in SQLite:

```sh
python3 scripts/card-agent-epoch-repair.py admit /absolute/queue.sqlite \
  /absolute/repair.json --owner-approval /absolute/approval.json
```

If the repair also needs updated executor scripts, record that upgrade before
restarting. Back up the quiescent queue first, fetch the exact new commit into
both executor checkouts, verify they are clean, and use:

```sh
python3 scripts/card-agent-workflow-upgrade.py /absolute/queue.sqlite CANARY_ID \
  --new-commit EXACT_EXECUTOR_SHA --output /absolute/workflow-upgrade.json \
  --approved-by OWNER --reason 'Scoped workflow repair; source pins unchanged'
```

Restart with the new `--workflow-commit` and the original source/config pins.
The owner command records authority; it does not move either checkout, start
a model, or approve a card. The existing local Astra listener, validator,
independent review and production gate finish the admitted repair.

Owner-approved admission may hand off exact overlapping file claims from a
terminal editor that produced no candidate. It retains the prior job/result
digests and transfers only those files; semantic and Oracle claims remain.
Active jobs, reservations and jobs with candidates still block admission.
An independently checked, delegated Astra repair may also defer a queued
implementation that has never leased or produced an attempt, result or
candidate. The admission transaction parks that unchanged assignment for
re-review, retains its Oracle and nonoverlapping claims, and transfers only
the conflicting file claims. No model result or retry is invented. Historical
leases, active edits and existing candidates remain nontransferable.
If a quiescent executor upgrade approval needs a further script fix before
restart, supply `--supersedes PREVIOUSLY_APPROVED_SHA` with a new receipt path.
The command retains the previous approval and requires a descendant commit.

If an approved repair stops because its exact grant omitted a required owner,
use one scope amendment. Keep the same job IDs, base, claims, cards and version
decision; add at most twelve paths and preserve evidence. Admission requires
paused leasing and blocked jobs with no candidates, and retains the prior job,
result, failure and retry counters. The same epoch permits only one amendment:

```sh
python3 scripts/card-agent-epoch-repair.py amend /absolute/queue.sqlite \
  /absolute/revised-repair.json --owner-approval /absolute/revised-approval.json \
  --supersedes PREVIOUS_MANIFEST_SHA256
```

Grant `policy/version-migrations.json` with a version-changing artifact repair;
the approval preflight rejects a missing ledger grant before spending tokens.
The sandbox's abandon helper restores file contents without writing the shared
Git index. On a terminal non-patch result, the trusted runner may clear staged
residue only after checking exact base contents, unchanged HEAD and granted
paths. It rejects real edits and reports their status.

## Dashboard

The default view follows assigned cards into the engine: integrated totals,
current executions, phase counts, and bottlenecks ranked by unique card count.
Phase age is the current recorded phase, not cumulative time in old attempts.
Full inventory remains available through Scope; baseline and unassigned cards
are excluded by default. Selecting a phase filters the card ledger without
erasing the other phase totals.

Current optimistic staging is shown separately, without adding duplicate or
unaccepted cards to legacy integration counts. Retired packets and superseded
batches stay in collapsed Diagnostics & history, alongside lane internals,
historical decisions, costs and timing. This is a presentation change only;
no queue history or ownership is removed. Integration is not a claim of
production deployment.

From this worktree:

```sh
bash scripts/card-agent-dashboard.sh
```

Open <http://localhost:8840/> or the `LAN:` URL printed on startup. This reads
the current DRK/FEM coordinator over SSH
without installing code or migrating it. Stop with Ctrl-C. To inspect another
coordinator, pass `--database /absolute/remote/queue.sqlite`. For a local queue:

```sh
python3 scripts/card-agent-dashboard.py --database /absolute/local/queue.sqlite
```

The current local preview runs outside the terminal as the transient launchd
service `fyi.vizier.card-dashboard`. Stop it with
`launchctl remove fyi.vizier.card-dashboard` before starting another server on
port 8840. Logs are in `~/.vizier/card-dashboard.log` and
`~/.vizier/card-dashboard-errors.log`. No login-startup plist was installed.

The UI uses pinned, integrity-checked Chart.js 4.5.1 from jsDelivr. Only the
chart library is requested from the CDN; queue data is served locally. The
server binds dual-stack `::` where supported (otherwise IPv4 `0.0.0.0`),
accepts GET only and exposes no arbitrary file route.
It has no login: use a trusted LAN, not a public port forward. Use
`--bind 127.0.0.1` for local-only access. The Host allowlist includes discovered
local IP addresses; `--allow-host name.local` adds a specific LAN hostname.
IPv6 URLs use brackets, for example `http://[2001:db8::1]:8840/`.
It refreshes a consistent read transaction at most every fifteen seconds and
retains the last snapshot if Ralph disconnects. The snapshot is gzip-encoded for
clients that accept it. With `--snapshot-cache /absolute/path.json.gz` the
server saves each snapshot there and, after a restart, serves the saved one
with a notice until its first live read completes.

The unfiltered **Running now** panel sits above the metrics. It shows live
editor/reviewer/supervisor attempts, independent validation, and epoch builds,
including the model, stage, true execution start, ticking elapsed time and last
recorded heartbeat. Reserved leases without an attempt have an unknown start;
finished attempts never supply a later job's runtime. The coordinator's latest
run and stop reason remain visible even when no worker is executing. Build stages
are labeled as last recorded, not guessed current commands. Heartbeats establish
liveness only; long elapsed time still warrants inspection of the retained log.

Track unique cards by phase, filtered set/role/status, closure distributions,
completion dates, observed phase-hours, active and expired leases, retries,
worker median/p95 attempt durations, dependency blockers, failed validations,
epoch status and build failures. Select a card or job for its detailed records.
Reviews without assigned cards appear in the job ledger, not card counts.

Definitions:

- Closed means `promoted` to an integration branch, not deployed to production.
- Baseline means already verified or historically delivered. It does not add
  a fresh closure or a point on the throughput chart.
- Each Oracle identity counts once, even across sets and retries.
- Card closure spans its first recorded job through its current promotion.
  Multi-card job durations are shared batch measurements, not per-card CPU.
- Worker durations count each attempt once. Validation is a separate worker
  type, not part of the model's thinking time.
- Old queues without event/attempt history show unknown timings. A later
  `updated_at` is not a valid substitute for a promotion timestamp.
- Imported file mtimes are observations, not attempt start/end times. The
  viewer excludes them from duration samples even after SQLite migration.
- Inventory scope is the selected coordinator, not the entire MTG catalog.

## Start a local Astra worker

First reconcile and freeze the audited backend baseline. Install the same
committed workflow in dedicated clean checkouts on both hosts. Do not replace
the retained Dark executor or migrate its terminal jobs into a fresh run.
The existing coordinator initializer owns schema creation/migration; the SSH
bridge's preflight rejects an older schema instead of upgrading it silently.

```sh
python3 scripts/card-agent-local-worker.py \
  --checkout /path/to/workflow-checkout \
  --database /path/to/queue.sqlite \
  --artifacts /path/to/artifacts \
  --state-dir /Users/vishvananda/.vizier/card-worker-attempts \
  --preflight
```

Remove `--preflight` and add `--once` for the first job. `--drain --max-jobs 4`
runs at most four jobs, stopping when none are available. The default ceiling
is one job. A local lock and the remote lease prevent overlapping Astra runs.
Missing heartbeats stop the local child. Expired or reassigned leases reject
late results; retained local output can be examined without claiming success.

Preflight checks host placement, tools, capacity, clean source and identical
workflow commits. It explicitly does **not** claim to test model availability.
The installed local CLI was separately probed successfully with
`gpt-6-astra` / `xhigh` on 2026-09-07. No model substitution is permitted.

The wrapper retains Codex goals for implementation jobs and the existing
focused checks/audit. Local receipts are not verification reports: Ralph's
fixed-path independent validator must pass before promotion.

## Semantic reviews and escalation

### Token usage and estimated costs

The dashboard shows a queue-wide known-cost subtotal, model breakdown and
per-card totals. An attempt contributes its cost once, including failed,
retired and retried work. Divide shared work among unique assigned Oracle IDs;
foundation and epoch reviews use their reviewed cards or candidate IDs. Keep
workflow reviews without assigned cards as unallocated overhead. Filtering a
card list does not redistribute the hidden cards' share.

Supervisors read only their assigned Codex thread's usage and model metadata.
Receipts retain input, cache-read, cache-write, output and reasoning counts,
the source digest and pricing version. Count cumulative notifications once;
reasoning already belongs to output. A missing request split leaves its cost
unknown because its context-pricing band cannot be established. Usage collection
does not change a job's outcome or replace verification. Card edits update
usage during output and at state boundaries; local Astra updates at heartbeat
and completion. Refresh workers retain usage on completion or failure.

Prices use the September 7, 2026 Standard API table from
[OpenAI pricing](https://developers.openai.com/api/docs/pricing), including
cache writes and the above-272K per-request context rates. These are
API-equivalent estimates, not actual subscription charges. They exclude host
compute, tool fees and the integration supervisor's conversation. Keep the
rate version with each receipt; a future price change must not reprice history.
Old CLI records without cache-write counters treat that component as zero.

Local staging integrators are also included in the dashboard's staging and
model subtotals. The dashboard reads only threads assigned by retained local
batch records or their opening execution events. It deduplicates resumed
threads across rounds and successor batches, then uses the shared per-request
usage parser for model changes, cached tokens and context pricing. Completed
rollouts are cached until their file changes; running sessions refresh with the
dashboard. Missing rollouts or request splits remain explicit partial coverage.
This read-only collection does not restart workers or rewrite queue receipts.
Sol's existing rates were checked against the
[official model page](https://developers.openai.com/api/docs/models/gpt-5.6-sol)
on September 14, 2026; no historical rate change was needed.

Recover retained runs on their original execution host:

```sh
python3 scripts/card-agent-usage.py export /absolute/queue.sqlite \
  --attempt-root /absolute/retained/attempts --output /absolute/new-usage.json
python3 scripts/card-agent-usage.py import /absolute/queue.sqlite /absolute/new-usage.json
```

Export reads exact thread IDs from the supplied attempt roots. Import checks
attempt/job identity, rejects double allocation of a thread, retains the
sanitized receipt as an artifact, and preserves terminal status and timestamps.
Re-importing the same receipt is a no-op. Transfer Mac receipts to Ralph before
importing; the dashboard never reads model transcripts or credentials.
Unavailable historical usage remains explicit in coverage counts.

Use `card-semantic-review-job-v1` for a subsystem or epoch, without inventing a
card identity. `scripts/card_agent_review.py` defines the bounded schema:
immutable base commit, subject, repository scope, questions, digested retained
evidence, lineage and a stable failure fingerprint. The evidence content is
copied into the local attempt, not included in the short prompt template.

The trusted `card-agent-bridge.py` accepts one JSON request on stdin. Operations
are `preflight`, `enqueue-review`, `claim`, `heartbeat`, `put`, `finish`, `fail`.
`enqueue-review` takes `wave_id` and `job`; it creates a normal coordinator job
with kind `semantic-review`. Duplicate subject/base/failure work is rejected;
two reviews exhaust a lineage's budget. A third requires an owner decision,
not a renamed retry. The operator must preserve lineage when splitting work.

After owner approval, attach `owner_authorization` to that enqueue request:
`approved_by`, `reason`, and `prior_review_ids` (the sorted, complete list for
the lineage). The bridge records the decision and exact job digest in one
transaction. This authorizes one additional review. Reusing the old history
fails after that enqueue; all earlier jobs and receipts remain unchanged.
Only the trusted supervisor calls this endpoint. The isolated model receives
neither SSH authority nor permission to approve its own extra review.

For a standalone bounded review:

```sh
python3 scripts/card-agent-review.py run review-job.json \
  --state-dir /absolute/new-review-attempt
python3 scripts/card-agent-review.py gate review-job.json \
  /absolute/new-review-attempt/review.json --target EXACT_COMMIT
```

The gate binds approval to the exact commit/tree, task/evidence digest and
policy. Blocking findings or changed evidence invalidate it. The integration
builder now queues this gate before the full combined-epoch check, including
a second review if publication rebases the tree. The canary reviews verified
foundations before each consumer scheduling pass. A reviewed result never
marks a candidate verified. Standalone manual scheduling still requires the
integration owner to enforce the same boundary.

Run the local executor with `--follow-canary --max-jobs 20` to join the active
canary's lease authority. It waits when no canary is running; it cannot acquire
or replace the queue authority. Omit `--once`/`--drain` so idle periods do not
stop it. This is a bounded canary allocation, not an unlimited restart policy.
Use a foreground supervisor or a launchd plist with `RunAtLoad=true` and
`KeepAlive=false`. Do not use `launchctl submit` for bounded model runs: it
restarts successful exits and resets the per-process job limit.
The Mac must stay awake and connected. Pending reviews survive restarts, retain
their Git targets under `refs/card-agent/reviews/`, and time out after 30 minutes
without switching models. Before asking for an epoch review, the builder
retains its commit, bundle, candidate list, and exact stage evidence. Rebuilding
that frozen epoch restores this checkpoint, not the original candidates; time
spent waiting never consumes another review round. Changed trees require a
new reviewed boundary. Refused/stale reviews keep their findings for an owner
decision. Acceptance also checks the retained delivery receipt: an older
`ready` report without approval cannot bypass this policy. Already accepted
historical deliveries remain historical records.

For a tools-only update, pass separate exact pins to `card-agent-canary.py run`:
`--base-commit SOURCE_SHA --workflow-commit EXECUTOR_SHA`. Run the script from
the clean executor checkout, with that same revision on both hosts. Its history
must contain the reviewed source base. The frozen retrospective and green proof
still name SOURCE_SHA; changing tools does not certify another engine tree.
Omitting `--workflow-commit` keeps the original HEAD-equals-source requirement.

Restart a failed two-epoch canary with its original source pin and review ID.
The coordinator verifies the retained accepted prefix, exact review receipts,
report digests and delivery ancestry before restoring the current base. It
reuses completed builds and spends only the remaining epoch allowance. Recovery
reports omit comparable queue-to-delivery throughput. Failed or refused frozen
epochs require explicit disposition; a restart cannot grant a new lineage.

For a diagnosed focused-check failure before semantic review, use
`--retry-failed-build EPOCH:build-N --retry-reason "diagnosis and repair"`.
This keeps the frozen intake and creates another build attempt. It names the
latest failed build, so a second failure requires another owner decision.
The option rejects epochs that reached semantic review and failures in later
gates. The canary records the reason and executor pin in its config and report.

A publication failure caused by missing foundation links has a separate,
reviewed recovery: add `--evidence-repair FILE` to the exact-build retry.
The `card-foundation-evidence-repair-v1` JSON names the epoch, source base,
failed build, reviewer, reason, and every frozen candidate ID/commit. Each
card maps to existing `foundation_cases` and a rationale. It cannot replace
candidates, change their code, or bypass an existing semantic review. The
builder retains the receipt as a hashed artifact and reruns the linked cases
before publication, semantic review, and the production gate. Do not reuse a
receipt after another build fails.

For new work, the author selects relevant existing foundation IDs in each
card's support shard. Empty planner evidence means discovery is needed, not
that foundation proof is optional. The focused helper runs these cases with
the canonical case and rejects missing links before starting a build. If no
existing foundation fits, escalate instead of linking unrelated tests.

During cross-set integration, keep promotions set-specific but pass pending
case IDs from the entire applied prefix to corpus validation. Filter out cases
already in the generated trackers after publication or rebase. Do not grant
pending status to unrelated files found in the worktree. The final publication
gate must validate the corpus without pending exceptions.

A failed canary pauses claims, revokes its outstanding leases, and releases
queue authority. The Mac stops the child when its next heartbeat is rejected.
Artifacts already uploaded and local results remain retained; stale attempts
cannot mutate a replacement lease, even when its worker name is unchanged.
Resume only after examining the retained failure and restarting the bounded
supervisors. A same-base, same-workflow canary restart resumes its pending epoch
before freezing another one. A changed base, workflow, or smaller card limit
requires an owner decision; it must not silently spend another epoch of the
candidate's lifetime. SIGKILL recovery still uses the explicit `abandon` command after
quiescence; never abandon an active executor.

Schema 16 preserves failed canary-to-epoch links and permits a subsequent run
to resume the same epoch. A partial unique index still allows only one active
canary link per epoch. Upgrade only a paused, drained queue, after taking a
backup with the previous tools. The original Dark queue remains untouched.

Routing recommendations live in `card_agent_profiles.escalation`:

- Ownership/lifetime, nested runtimes, private information, duplicate owners
  or semantic conflicts → Astra review before implementation.
- One informed Luna repair that still fails semantically → Astra review.
- Reproduced performance regression → Astra optimization.
- Public/persisted contract or unreserved tag → integration-owner decision.
- Outage, timeout, toolchain, disk, missing snapshot or zero tests → operations.

Structural repair keeps the existing card job contract, exact grants and
candidate validator. Truly card-independent repair still needs the subsystem
implementation contract from the design; do not attach a fake card to bypass
this limitation. Astra candidate refresh is deliberately rejected by the
Luna-only refresh runner pending a reviewed local repair handoff.

## Remaining launch work

This increment supplies explicit routing, short role prompts, exact-tree
review receipts, the local executor/SSH bridge, and read-only metrics. It does
not enable autonomous escalation or claim to close the whole launch audit.
Before unattended work:

1. Rebase onto the combined audited backend; update exact compiled owner,
   Oracle, compliance and performance-harness context against that revision.
2. Exercise the wired review checkpoints across both hosts, including immutable
   repair/supersession and descendant rechecks after a blocking finding.
3. Persist cumulative usage/tool budgets across repair lineages, enforce them
   during streamed execution, and complete the generic subsystem repair path.
   Current executors enforce wall deadlines and bounded job counts only.
4. Add the new timing/counters/heap/checked workload modes to the validator
   after rebasing; do not run every benchmark mode as one instrumented timing.
5. Run the Tetravus/Shahrazad and optimization acceptance exercises, then the
   two-epoch canary, including interruption/reconnect and candidate validation
   across the two physical hosts.

Tests use temporary databases, real subprocess/Git worktrees, and deterministic
fake reviewers. They do not edit the live Dark queue or require paid model
calls. Run `python3 -m unittest discover -s scripts/tests -p 'test_card_agent_*.py'`;
use `/usr/bin/time -lp` on this Mac when comparing CPU/build-loop changes.

## Validation of this slice

The combined-branch restart and schema-16 update passes all 276 workflow tests
in 147.118 seconds on the Mac. It includes the full canary entry-point restart,
preserved database migration, active-owner uniqueness and reviewer display tests.

The recovery update passed all 273 card-workflow tests in 157.711 seconds on
the Mac. Earlier, the 267-test suite passed on Ralph in 25.532 seconds
(10.15 user CPU, 7.92 system CPU). These are different revisions, not a
performance comparison.
These include a real subprocess review, detached-worktree cleanup, lease and
artifact rejection, exact-tree approval, old metadata and read-only SQLite.
The restart test times out three build attempts through the real queued review
boundary and confirms one review job and one consolidation/publication pass.
The canary timeout test starts a Mac lease, closes the failed canary, and checks
paused claims, released authority, retained review work and rejected late replies.
The full suite emitted existing unclosed-SQLite resource warnings; those are
not counted as a clean resource-leak audit.

The local model/effort probe succeeded. The dashboard read the live retained
Dark database over SSH and passed an initial Chrome layout/console check.
This is not the two-host card candidate/promotion canary, which remains pending.

Historical throughput may retain null elapsed/attention time with an explicit
`timing_limitations` explanation. The comparison then records `not-comparable`
and exits nonzero; it never substitutes zero or claims a measured improvement.
A known regression still fails. Collect a comparable baseline before accepting
the throughput claim; this does not weaken semantic or production checks.
