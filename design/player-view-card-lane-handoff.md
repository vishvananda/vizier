# PlayerView admission on the unified card pipeline

Status: active

The card pipeline uses the unified engine and PlayerView implementation.
The backend gate ends when the batch merges to Vizier main. The hosted
service pins a commit and owns product validation and publication.

## Card worker handoff

Card packets own compiler lowering, typed behavior and printed-card
compliance. Shared PlayerView owners implement recipient export, redaction,
wire decode, action binding, payment and independent reconstruction. Route
failed coverage for a shared shape to its foundation owner. Consult the
[card worker requirements](agents/card-worker.md#playerview-admission-on-the-unified-base)
for the paired compliance and independent-root proof.

When repinning a running workflow, drain active work before changing the
source and workflow revisions. Preserve accepted candidate receipts and
revalidate older-base work through the normal refresh mechanism. Bind each
receipt to the checked source, artifact and case selection.

## Repair and validation cadence

Verify targeted changes together by shared owner and reuse passing checks
when their inputs are identical. For a new mechanic, exercise both recipients
through native and serialized PlayerView compliance, including private
choices, declined paths and stale handles where applicable. Reconstruct
independent roots for new continuations and verify that the issued action
resumes the production rules. See the [contracts](player-view-cutover.md)
and [integration procedure](agents/integrator.md).

Keep backend correctness, payment, privacy and replay in the backend gate.
Use the [independent bot lane](bot-test-lane.md) for bot strategy and search.
The hosted service verifies its deployment against the matching artifacts.
