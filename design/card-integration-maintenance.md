# Integration test maintenance

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

Progress: first live maintenance cycle published; unattended authoring remains open

The lane controller must repair integration test failures without reopening
card implementations or requiring a new recovery handler for each error
message. This extends [checked integration patches](card-integration-patches.md).

## Authority and bounds

Keep the ordinary six-review limit and all historical attempts, corrections
and spent continuations. Add a versioned maintenance allowance of two cycles
per frozen epoch. Each cycle permits one Astra/xhigh exact-patch approval, one
patch application and one fresh semantic review. Tag those additional reviews
with their maintenance receipts on the same epoch lineage; the combined limit
is eight. Reserving a cycle consumes it, including refusal or failure.

Bind the latest failed full gate to its previously reviewed source checkpoint,
lane, generation, selected candidates, ownership claims, source pins and
observed main. Verify the registered report, log, source bundle and prior
approval. Do not match a particular diagnostic string or refresh observed main.

Permit at most four test-only paths: proved Rust test regions.
Reject production imports of those files, foreign ownership, candidate-path
overlap, deleted tests and changed production bytes. Keep verification scripts,
test selection, manifests, budgets and production code outside this grant.
Astra must check that the patch preserves the original behavioral assertions.

## Execution and delivery

Use the retained failed tree as the patch's sole parent. Reserve exact paths,
apply the approved patch once, and run its regression checks plus the affected
full test stage, card-focused checks and current characterization. Commit any
generated evidence before retaining the corrected checkpoint. Restarting a
pending review must reuse that checkpoint and review job.

Require the new exact-tree review and full production gate before acceptance.
Keep the existing publisher's source checks, shared lock and main
compare-and-swap. Neither a standalone passing test nor a changed working
directory can turn the old failed gate into a pass.

Release unapplied reservations after proof that their executor terminated.
Release applied reservations after checked publication or fenced abandonment,
with an append-only receipt. Refusal, exhaustion or a broader required change
parks only the affected lane; another disjoint lane can continue.

The first live witness uses an already-authored patch through the shared Astra
approval executor. This is not unattended repair. The next slice must have the
controller request a bounded proposal and isolated editor from the registered
failure, then use the same admission and publication path. Until that slice
and concurrent deliveries pass, the automation goal remains incomplete.

The current implementation starts from a reviewed, reconciled checkpoint
(`rebase_count=1`). Initial frozen-base failures still need a proposal path.
The controller releases applied reservations after trusted publication;
unapplied-reservation cleanup and fenced abandonment remain follow-ups.
Reviewers receive separate bounded subject and history attachments that
reconstruct the same complete snapshot and digest.

On September 9, build 17 passed the full gate and the trusted publisher pushed
`4b7d86cb21440751a6df77d61df92638a40682ea` to main. The controller released all
six applied temporary reservations and started fresh reviews in both lanes.
See the [live record](card-independent-lanes.md#first-maintenance-publication-and-concurrent-refill-september-9-1623-utc).

## Required evidence

- A full-gate web-test failure after six ordinary reviews can enter maintenance
  without changing those reviews or either old continuation receipt.
- Root and web-directory test launches preserve the same assertions. Frozen
  bot-policy fixtures use their pinned catalog; live-game fixtures use current
  module-relative assets.
- Scope, ownership, stale-evidence, duplicate-enqueue and concurrent-reservation
  checks fail closed. An unsuccessful cycle remains spent.
- Resume, exact-tree review, full-gate acceptance and publication work with old
  reconciliation tickets present. Reservation cleanup cannot release a newer
  owner's claim. The peer lane's history and limits remain unchanged.
