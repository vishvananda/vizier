# Exact-target performance evidence

Status: active

Progress: implemented; deployment and a real capture remain required.

An authorized supervisor may classify a retained semantic review's blocking
findings as missing runtime-performance evidence. This classification does not
turn a semantic defect into acceptance. It buys one independent review of the
unchanged target, with the original review, explicit classification and fresh
measurement supplied together. The independent reviewer can reject the
classification or find the evidence inadequate. Publication still requires the
ordinary semantic and production gates.

The first producer supports only `ptap`. Other workload obligations fail closed.
The classification contract is `card-epoch-performance-classification-v1`:

```json
{
  "contract": "card-epoch-performance-classification-v1",
  "scope": {"authority": "CURRENT_QUEUE_AUTHORITY", "lane_id": "b", "generation": 4},
  "epoch_id": "EPOCH",
  "review_id": "REVIEW",
  "review_digest": "SHA256_OF_CANONICAL_ORIGINAL_REVIEW_RECEIPT",
  "target": "FULL_INTEGRATED_COMMIT",
  "tree": "FULL_INTEGRATED_TREE",
  "approved_by": "AUTHORIZED_SUPERVISOR",
  "reason": "Why these findings require evidence rather than a source repair.",
  "findings": [{
    "finding_digest": "SHA256_OF_CANONICAL_ORIGINAL_BLOCKING_FINDING",
    "decision": "evidence-only/runtime-performance",
    "workloads": ["ptap"]
  }]
}
```

Every blocking finding must appear exactly once. There is no owner filename or
prose matcher. Authority, generation, failed build, retained checkpoint, target,
passed checks, verified selected candidates, original review and claims are
checked before capture and again before attachment. The lane must be paused and
quiescent. A `repairing` lane is eligible only after its exact repair was applied
before the current checkpoint; pending repairs remain ineligible. No lane phase
is rewritten by this adapter.

After deploying committed tooling on the coordinator executor, use the existing
queue authority and a registered validator slot:

The workflow pin must equal the executing checkout's HEAD, with clean tracked
scripts including shared helpers. Merely supplying an older commit containing
matching producer files is insufficient.

```sh
python3 scripts/card-agent-epoch-performance.py \
  --database QUEUE --repo REPO --classification CLASSIFICATION.json \
  --epoch EPOCH --review REVIEW --authority AUTHORITY --lane-id b --generation 4 \
  capture-and-authorize --output FRESH_RETAINED_DIRECTORY --slot VALIDATOR_SLOT \
  --workflow FULL_EXECUTOR_COMMIT
```

The command acquires one existing shared fleet validator reservation and the
slot/cache locks. It creates a detached exact-target worktree and fresh Cargo
target, builds release `runtime-profiling`, copies the executable into retained
storage, and invokes the existing measurement driver with `--quick
--enforce-budgets --workload ptap`. Build timeout is bounded at two hours;
measurement timeout is thirty minutes. Test/performance budgets are unchanged.

The retained receipt contains the source commit/tree, clean status, input and
cardpack hashes, actual declared compatibility versions, committed tooling
hashes, build command/environment, executable digest, logs, machine metadata and
full report. The report must contain input sizes, samples, runtime and process
counters and checked-production equivalence. Measurements are instrumented
release measurements, not uninstrumented timing or a performance-change claim.

After checked child quiescence and drained locks, successful capture removes only
its exact temporary worktree and regenerable build target. The executable,
receipt, logs and report remain immutable by checksum outside the cache. Failed
cleanup retains an explicit cleanup-pending event. Ambiguous process cleanup
retains its fleet token; absence of a process or a report alone never releases
it. Hard crashes require the existing trusted resource recovery boundary, not a
new TTL or automatic release.

If capture completed but attachment lost its lane boundary, preserve the receipt.
The `authorize --capture-digest SHA256` subcommand can retry attachment only at
the same checked boundary. It cannot relabel another tree's report. A completed
capture must have its trusted completion event and released validator ownership.

Once authorized, resume through the normal lane controller. It restores the
unchanged checkpoint, preserves all original review evidence verbatim, and queues
one new exact job. Old reviews, editor attempts, claims, candidate selection and
spend are untouched. A failed new review does not issue another allowance.

## Normal pre-review capture

The epoch review path now captures an explicitly declared `ptap` workload before
assembling its semantic review job. This uses the same producer and artifact
verifier as the evidence-only command, under the existing active integration
build and linked cache lock. It does not reserve another validator or create an
editor assignment. Undeclared workloads do not trigger measurement.

The immutable obligation binds the lane authority, epoch, target commit/tree and
exact selected assignment digests. A durable start event permits one capture for
that obligation. Completed evidence is checked and reused on unchanged review
resume, including after temporary worktree/cache cleanup. Changed targets need
new captures. The review receives this exact-target report alongside the original
candidate-only evidence; no coverage labels are changed.

Incomplete intents fail with an operational recovery-needed report, not an
automatic measurement retry or a semantic repair request. Missing tooling,
changed boundaries, corrupt reports and uncertain child cleanup use the same
operational path. Original jobs, attempts, grants and claims are untouched. The
existing epoch builder/parent owns integration-resource failure handling; this
adapter does not introduce a separate release policy. Recovering an interrupted
capture still requires a checked disposition, not deletion of its intent.

An already authorized evidence-only continuation may reuse its capture only when
its target, authority and exact selected assignments still match. A stale ticket
requires checked disposition and cannot silently suppress the new obligation.

## Remaining routing

This adapter does not intercept automatic repair admission. An already admitted
or leased replacement remains authoritative and blocks capture; do not retire it
or reset lane state merely to use this evidence path. The smallest follow-up is
to route an explicit authority-classified evidence-only decision here before
creating a source repair, for older reviews that predate automatic capture. That
classification routing hook is not implemented here; normal declared-workload
capture now prevents this evidence gap for new exact-target reviews.
