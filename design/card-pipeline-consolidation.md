# Card pipeline and documentation consolidation

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

Updated: 2026-09-15

This plan records the September 14 audit of the card agent pipeline under
`scripts/` and the card design documents, and records what was merged, deleted
or marked superseded. Engine, compiler and evidence findings are in the
[card and engine consolidation plan](card-engine-consolidation.md).

D1 through D8 completed on September 15. The five largest Python entry points
retain seven-line compatibility launchers for existing command paths.
`card-agent-tested-workflow.py` remains as the common startup guard that binds
every deployed role to a validated workflow receipt and executor commit.

## Scope

| Area | Size |
|---|---|
| `scripts/card_agent_*.py` library modules | 264 files, 49,667 lines |
| `scripts/card-agent-*.py` and `.sh` entry points | 88 files, 22,086 lines |
| `scripts/tests/test_card_agent_*.py` | 294 files, 63,511 lines |
| `design/card-*.md`, `global-card-queue.md`, `luna-card-workers.md` | 47 documents |

The shared library exists and is used: `card_agent_store` has 136 importers,
`card_agent_review` 69, `card_agent_process` 53, `card_agent_epoch_checkpoint`
53, `card_agent_contract` 42. The problem is drift around it, not its absence.

## Findings

### P1. Helpers re-rolled beside the library

| Helper | Local copies | Library owner | Notes |
|---|---|---|---|
| `git(...)` | 26 files | `card_agent_process.bounded_run` | three signatures; bytes or str return; `card_agent_publish.py:59` alone sets `protocol.ext.allow=never` and a timeout |
| `digest(value)` | 16 files | `card_agent_review.digest`, `card_agent_store.sha256` | five different semantics |
| `canonical_json`, `canonical`, `pretty_json` | 20 files | `card_agent_store.canonical_json` | `pretty_json` identical in seven entry points |
| `sha256(path)` | 7 identical copies | `card_agent_store.sha256` | |
| raw `subprocess.run` or `check_output` | 82 files | `bounded_run` (32 users) | `card_agent_policy_evidence.py:13` has no timeout |
| raw `sqlite3.connect` | 31 files | `card_agent_store.connect` (110 users) | |
| `fcntl.flock` loops | 16 files | none | no shared context manager |
| `ROOT = Path(__file__).resolve().parents[1]` | 64 files | none | |
| `context(job)`, `configuration(value)`, `snapshot(db, ...)` | 11, 6, 7 files | none | three optimistic modules parse the same configuration shape |

Byte-identical copy-paste is small (26 groups, about 205 lines). The cost is
divergent conventions for the same operation.

### P2. Incident-named one-off modules

Script families by prefix after `card_agent_`:

| Family | Files | Lines | Shape |
|---|---|---:|---|
| optimistic | 39 | 8,413 | one pipeline plus seven `reassessment_*`, three `proof_*`, three `vocabulary_*`, two `transfer*` |
| lane | 31 | 6,486 | four `*_admission`, four `lane_retirement*`, three `lane_*_retry` |
| workset | 17 | 2,148 | `workset_retry`, `workset_retry_recovery`, `workset_recheck` |
| integrator | 16 | 2,309 | three `integrator_baseline*` |
| repair | 13 | 2,358 | supervisor plus five follow-ups |
| dashboard | 11 | 1,619 | five different `read()` signatures |
| catalog | 9 | 1,776 | `identity` and `identity_compare`, `proof`, `correspondence` |
| singletons | about 55 | about 9,000 | |

The variants are not stages of one flow. Docstrings name the incident that
produced each: "Rebind one unissued candidate retry after an executor-upgrade
preparation failure", "Recheck a retained intake approval after an
admission-tooling fix", "The sole read-only reviewer exception to a retained
lane pause". The four `lane_*_admission` modules (1,072 lines) each implement
"admit approved sources at a lane boundary" with a `boundary()` function and
share under 30% of their lines. Confirmed near-clones:
`integration_maintenance_contract.py` and `reconciliation_patch_contract.py`
(identical `parse_result`, `preserve_result`, `preserve_result_for_job`;
`parse_job` differs by prefix string); `lane_retirement_dispatch.py` and
`reconciliation_dispatch.py` (14 of about 40 lines differ);
`epoch_performance.can_resume` equals `lane_owner_evidence.can_resume`.

### P3. Entry points hold the logic

`card-agent-coordinator.py` is 2,875 lines, `-canary.py` 1,736, `-epoch.py`
1,363, `-tools.py` 1,320, `-global.py` 1,320, `-refresh.py` 1,297,
`-epoch-build.py` 1,120, `-runner.py` 1,000. Because hyphenated names cannot be
imported, 37 sites load them through `importlib.import_module` or
`spec_from_file_location`, and more than 40 sites shell out to a sibling
script by path. Successive executor generations coexist: `-prototype.py`,
`-runner.py`, `-cohort.py`, `-epoch.py`, `-refresh.py`, `-global.py` and
`-canary.py` precede the current `-optimistic*.py`, which
[card-optimistic-integration.md](card-optimistic-cutover.md) says rejects
the legacy coordinator database.

### P4. Dead and test-only scripts

43 files (3,729 lines) have no reference from `scripts/`, `workers/`,
`compliance/`, `AGENTS.md` or `README.md` other than their own tests. No
reference at all: `card_agent_foundation_probe.py`,
`card-agent-integrator-baseline.py`, `card-agent-lane-owner-evidence.py`,
`card-agent-optimistic-dispatch-recovery.py`, `card-agent-tested-workflow.py`,
`card-agent-candidate-rebind.py`. Test-only: `card-agent-prototype.py`,
`card-agent-optimistic-intake.py`, `-fleet-resources.py`, the four
`-lane-{source-admit,packets,expand,adopt}.py`, `-workset-settle.py`,
`-optimistic-{campaign,resource-recovery}.py`. `workers/README.md` references
only `card-agent-remote.py`; the live service units on Ralph are outside the
tree, so each deletion must be checked against `~/.vizier` pins first (see the
worker-pin note in the operator memory).

### P5. Tests import each other as libraries

There is no `scripts/tests` support module. 55 test modules are imported as
fixture providers by other tests: `test_card_agent_optimistic` by 10,
`test_card_agent_lane_publication` by 7, `_optimistic_resources` by 6,
`_worksets` by 5, `_reconciliation_patch` by 5. Helpers named `git` (27
files), `runner` (23), `run` (22), `commit` (18), `snapshot` (17) and `race`
(17) are rewritten per file. 237 `setUp` methods exist. Test modules are
load-bearing library code, and the default runner already skips main-less
modules unless run through `PYTHONPATH=scripts python -m unittest`.

### P6. Design documents without a superseded state

All 47 documents say `active` or `implemented`; none says `superseded`, even
where its own text does.

- Optimistic cluster, eight documents: `card-optimistic-integration.md` is a
  stub pointing to `card-optimistic-cutover.md`; `-reassessment.md`,
  `-reassessment-admission.md`, `-reassessment-local.md`,
  `-reassessment-migration.md`, `-retained-transfer.md` and
  `-cache-cleanup.md` each document one module and have one inbound link.
- Queue lineage: `luna-card-workers.md` (1,275 lines, one inbound link),
  `global-card-queue.md`, `card-queue-publication.md`, `card-worksets.md`,
  then `card-independent-lanes.md`, which states at line 9 that it supersedes
  the earlier admission scope. `card-queue-cutover.md` (1,840 lines) and
  `card-queue-launch-audit.md` are dated operational logs;
  `card-queue-launch-audit.md:13` says the cutover log supersedes it.
- Three governing plans coexist without an index: `card-pipeline-mainline.md`
  (cited by work-catalog item 41), `card-optimistic-cutover.md` and
  `card-independent-lanes.md` do not link each other.
- Validation cluster, eleven documents, all `implemented`:
  `card-build-validation-optimization.md` is the hub;
  `card-validation-{build-slots,preflight-adoption,selection}`,
  `card-oracle-batch-preparation`, `card-packet-union-validation`,
  `card-build-cache-cleanup`, `card-scale-capacity`,
  `card-source-catalog-publication` and `card-lane-fresh-intake` are spokes.
- The lane admission trio `card-empty-cohort-admission.md`,
  `card-settled-cohort-admission.md` and `card-lane-fresh-intake.md` mirrors
  the three `lane_*_admission` modules.

## Work items

Run `PYTHONPATH=scripts python -m unittest` after each item. Items D1, D2 and
D6 have no behaviour risk beyond a raw call gaining a timeout.

### D1. Route helpers through the library

Add `card_agent_process.git(repo, *args, timeout=...)` on `bounded_run` and a
`card_agent_process.flock(path)` context manager; add `card_agent_paths.ROOT`.
Replace the 26 `git` wrappers, 16 `digest`, 20 `canonical_json`, 7 `sha256`
and 16 flock loops with the library owners. Where a caller relied on a
specific digest semantics, keep that semantics as a named library function
rather than a local copy. Give the library `git` a generous default timeout so
untimed callers gain protection without changing outcomes.

### D2. Delete dead entry points

Remove the six unreferenced scripts and, after confirming against the Ralph
service units and worker pins, `card-agent-prototype.py` and the twelve
test-only wrappers, with their tests. Move any fixture a surviving test needs
next to that test.

### D3. Merge clone pairs

Parameterise `integration_maintenance_contract.py` and
`reconciliation_patch_contract.py` by job prefix into one module; merge
`lane_retirement_dispatch.py` into `reconciliation_dispatch.py`; move
`can_resume` to one owner.

### D4. Collapse incident families

Reduce the four `lane_*_admission` modules to one with an admission-policy
enum, and the seven `optimistic_reassessment_*` modules to contract plus
transport. Keep every existing test as a behaviour lock during the merge and
delete duplicates afterwards. Give the dashboard modules one `read()`
signature.

### D5. Make entry points thin

Move the bodies of `card-agent-coordinator.py`, `-canary.py`, `-epoch.py`,
`-tools.py` and `-global.py` into importable `card_agent_*` modules and leave
the hyphenated files as argument parsing and dispatch, as
`card-agent-optimistic.py` already is. Replace the 37 `importlib` loads and
the sibling `subprocess` calls with imports. Do this one entry point per
change; the coordinator last.

### D6. Test support module

Create `scripts/tests/card_agent_fixtures.py` holding the fixture builders now
exported from `test_card_agent_optimistic`, `_lane_publication`,
`_optimistic_resources`, `_worksets` and `_reconciliation_patch`, plus one
shared `git`, `commit`, `snapshot` and `runner` helper. Stop importing test
modules as libraries.

### D7. Documentation

- Add `Status: superseded by <doc>` to `card-queue-publication.md`,
  `card-worksets.md`, `card-optimistic-integration.md` and
  `card-queue-launch-audit.md`; keep the files so links resolve.
- Move `card-queue-cutover.md` and `card-queue-launch-audit.md` under an
  operational-log heading or directory.
- Fold the six small optimistic reassessment, transfer and cache documents into
  `card-optimistic-cutover.md` as sections; fold the three cohort-admission
  documents into `card-independent-lanes.md`.
- Collapse the validation spokes into a completed-work section of
  `card-build-validation-optimization.md`.
- Add one index page naming the current architecture: mainline convergence,
  optimistic executor, independent lanes, and which document owns each. Link
  it from `work.md`.

### D8. Collapse the per-card evidence layer

Moved here from the [engine plan](card-engine-consolidation.md) because every
artifact is a pipeline contract. A verified card today carries about twelve
artifacts: the authored `.mtg` and `.check`, the per-set status record, the
generated coverage block and tracker row, the evidence shard, per-set JSONL
lines, the audit and census entries and a behavior fingerprint. Commit
`e96310fa2` touched three generated files for one case; `bbf67f9f0`
re-baselined all 24 fingerprints for one engine change.

- Generate `compliance/coverage/sets/*.conf`, `comprehensive.conf` and the
  `design/early-expansions/*-tracker.md` files in the runner and gates
  instead of committing them; keep `--check` for the transition.
- Keep the cardpack aggregate `.evidence` as the single evidence source and
  retire `fixtures/card-evidence` once `card_evidence.py` and its readers
  take the aggregate.
- Derive per-set `playtest.jsonl` views from `supported-playtest.jsonl`.
  `unlimited-candidates.jsonl` and `unlimited-playtest.jsonl` coincide only
  because Unlimited is complete; candidates are input and playtest is output,
  so both stay.
- Give a reprint one verification status: `card_set.support_record` should
  inherit `verification_status` and cases from another set's record of the
  same oracle id (27 ids today, for example Icy Manipulator verified in 2ED and
  pending in ICE).
- Reduce `policy/card-scale-behavior.json` and `characterization_tests.rs` to
  command-trace and event-chain hashes; the state hash freezes private layout
  and its stated target, `runtime_card_debt`, is empty. The ten pipeline
  readers of `state_hash` change with it.
Acceptance: adding one verified card touches the `.mtg`, `.check`, one status
record and the cardpack; no other file. Risk: medium; sequence behind the
in-flight epochs and keep the SQLite and receipt contracts unchanged.

Completion removed the committed generated coverage files, set trackers,
per-card evidence shards and per-set playtest views. The runner derives those
views in an isolated output tree, while the aggregate cardpack evidence remains
the single committed evidence source. Reprint support records inherit verified
Oracle evidence, and behavior policy retains only command-trace and event-chain
hashes. Candidate replay performs an Oracle-aware three-way merge of aggregate
evidence; generic and legacy aggregate-free repositories keep their previous
replay behavior.

The complete 302-module workflow lane passed against the combined pipeline and
backend tree. Engine-only batches consume that tested-runtime receipt and do not
run the workflow lane. All active services are cut over together so coordinator,
driver, packet reviewers, integrator and repair supervision execute the same validated
pipeline bytes.

## Reviewed packet flow

Card-local semantic review happens before integration. An implementation
produces a retained `candidate`. The dispatcher stages that candidate's complete
diff as uncommitted work on its original assignment base and gives it to the
`opus-packet-review` lane. The configured reviewer reads the whole packet, fixes findings in the
same worktree, runs the packet's focused checks and exit gates, and returns one
replacement candidate. A findings-only review is not an accepted result.

An implementation `needs_review` result with a retained checkpoint follows the same path:
the controller packages its granted files as an explicitly unverified draft
candidate and queues it for review. This grants no check credit and may omit
required card cases. The reviewer must finish those cases and pass the ordinary focused
checks, exit gates and audit before the packet can become `reviewed`.

An editor that runs out of time follows it too. The small editor is a first pass with a
ninety-minute ceiling under an open grant; when the runner stops it at that ceiling with edits
retained, the controller hands the draft to review as `unfinished` without parking the packet
or asking for another editor attempt. A second crashed or refused attempt is handed over the
same way. An interrupted attempt, or one that retained no edits, parks as before. Every
candidate is finished by the reviewer in any case, so further editor attempts only postponed
that: 47 of the first 65 packets reached review a median of two attempts and 3.2 hours after
their first park.

`needs_foundation` first follows the same retained-checkpoint handoff to review.
The reviewer-editor reassesses the classification and implements reusable
compiler, engine, runtime and foundation-case work when the packet's existing
broad grant permits it. This covers the ordinary case without a separate
decision worker or another implementation attempt.

Optimistic packets grant the checked engine, compiler, fixture, compliance and
web roots up front. The reviewer therefore analyzes and implements ordinary
foundation work in this same turn. There is no reassessment worker, foundation
planning receipt, or second implementation worker. If correctness needs
authority outside those product roots, such as deployment or security policy,
the packet parks for an owner decision with the exact missing authority; it
does not enter another automatic model handoff.

The authority audit reflects that boundary. Its card-worker output list fences
a closed card-local grant out of shared owners like the central rules IR, which
such a grant cannot be asked to reconcile. An open-grant packet holds those
owners deliberately, so its audit admits the central source owners on that
list, keeps the generated and published outputs fenced for every card worker,
and leaves the combined result to the frozen batch's integration proof-source
authority. A shared owner inside the product roots is therefore ordinary
foundation work, not a missing authority to park on.

A template packet, whose cases are generated from admitted foundation templates, does not
enter that lane. Its review is the native, model-free check described under P2 in
[expansion consolidation](expansion-consolidation.md), which accepts the candidate unchanged
and records a native receipt in place of the lane receipt.

The `packet-reviewed` history record binds the implementation candidate digest,
corrected candidate digest, stable review-lane receipt and completed result. Runtime
telemetry separately records the backend, model and host that performed it. The packet then
has status `reviewed`; only that status is eligible for batch freezing. Existing
`candidate` rows require review after cutover and therefore drain without a
database migration or a weaker compatibility path.

When the review binding selects the other host, the database-side controller
reserves the exact candidate and fleet slot before exporting the assignment and
bundle. The trusted reviewer wrapper runs the ordinary packet runner on the
selected host, copies the resulting bundle back, and submits the corrected
candidate plus a stopped-process receipt. The database accepts and releases
that reservation only after checking the original candidate digest, reviewed
bundle, lane receipt, grant and direct-parent commit. A host change therefore
does not change or regenerate packet evidence.

The dispatcher normally reserves one of three packet-worker slots for review
and permits two implementations. While at least two unreviewed packets are
pending or running, it reserves two slots for review and one for implementation.
This drains the inherited backlog without starving new work, then returns
automatically to the two-implementation/one-review steady state. The deployment
binding may assign either role to either model/backend and may move the
coordinator deployment between hosts without changing retained evidence.

The configured integrator merges reviewed candidates, resolves conflicts and duplication, then
audits semantic risks introduced by the combined integration itself. The full
combined validation runs once after that audit. A passing exact-tree gate moves
directly to publication. Validation failures resume the same integration
context; there is no post-validation independent reviewer and no second review
after a packet-review correction. A batch whose packets only add cases skips
the model turn: the coordinator merges, checks and seals it itself and asks the
model only when that fails
([cases-only batches](card-optimistic-cutover.md#cases-only-batches-integrate-without-a-model)).

Derived compliance data is generated from each packet's exact source root. Old
packet bases that predate the separate `comprehensive-source.conf` file use
their tracked `comprehensive.conf` rule inventory, so a current runtime cannot
turn a rule into a failing tested-without-a-case entry on an unchanged base.

## Non-goals

- No SQLite table migration. Existing queued implementations and unreviewed
  candidates retain their rows and continue through the new statuses.
- Lane names identify semantic work. Deployment independently selects backend,
  model, effort and host; those choices are outside semantic receipts and
  tested workflow evidence.
- The old read-only foundation reassessment and follow-on implementation route
  is removed. Packet review owns both decisions and edits inside the open
  product grant. The generic worker has no exclusion filter or retired prompt
  compatibility branch; terminal historical records remain data only.
- The tested-workflow startup guard remains the service entry point.
