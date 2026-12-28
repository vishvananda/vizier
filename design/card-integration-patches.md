# Checked integration patches

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

Progress: reconciliation repair tested locally; live publication pending

The first slice below retains its original limits. The new
[test-maintenance allowance](card-integration-maintenance.md) addresses later
full-gate test failures after those limits are spent; it preserves their history.

Card edits use the cohort's frozen base. A failure introduced when that cohort
meets newer main may require a file that does not exist on the frozen base.
Repair the retained combined tree; do not turn that failure into another card
implementation attempt. See [independent lanes](card-independent-lanes.md).

## First slice: failed reconciliation

Keep one exact subject: lane and generation, epoch, selected candidates and
claims, source and workflow pins, observed main, retained checkpoint and failed
gate artifacts. Bind the complete prior correction and review history. The
existing metadata ticket stays spent.

One Astra/xhigh proposal grants exact paths and required checks. One editor
works on that checkpoint. Preserve the candidate patches and all old attempts;
reject candidate-path overlap, foreign claims, changed authority and changed
observed main. Reserve room for the final review under the existing six-review
limit before admitting work. Do not add automatic replanning or scope renewal.

The first implementation accepts an already-authored exact patch artifact for
that approval, using the same subject and deterministic admission checks.
This validates the repair, checkpoint and publication path before adding a
new editor contract. It is not unattended patch generation; the follow-on
proposal/editor route is required before declaring the automation complete.

Apply a retained patch once. Run its reproducer, candidate focused checks,
artifact generation and characterization. Retain the resulting checkpoint,
obtain the fresh exact-tree review, then run the full gate. A pending review
resumes that checkpoint without reapplying the patch or requesting another
review. A failed check retains its failure and consumes the existing allowance.

The builder commits generated inventory before the approved timing-policy
helper checks its clean tree. One diagnosed workflow-precondition failure may
resume validation from the admitted patch commit: the retained report must
prove that patch application and all preceding checks passed, with only the
clean-tree budget precondition failing. Bind that failed report and log to a
one-use continuation receipt. Preserve the original application, failed build
and review history; rerun validation and require the remaining exact-tree review
and full gate. A card/test failure, changed evidence or second continuation
failure does not qualify. The regression uses the real budget helper against
a generated, dirty inventory rather than mocking its precondition.

Review assembly selects the latest passed characterization artifact by its
verified payload, not its display label. It must still verify the accepted
base, exact source and paired exports. A completed validation checkpoint may
resume the diagnosed stale-proof assembly failure once, retaining both failed
builds and the spent validation continuation. Require the registered checkpoint
inside that failed build, its complete passed stages and interrupted pre-model
review step. Resume at review without rerunning validation; the same remaining
review allowance and production gate apply. Missing or changed proof and any
failed validation check still stop the run.

The normal epoch acceptance and publisher remain responsible for delivery.
Keep the same observed main and `rebase_count=1`; no second rebase, inferred
green base or rewritten receipt is permitted. Post-reconciliation failure
isolation must not test candidate subsets on the old frozen base.

Tests must cover an owner present only on observed main; unchanged candidate
bytes; stale trees, claims and authority; exhausted review budget; apply and
review idempotency; and exact-tree validation through publication. The first
live witness is the inventory test's numeric catalog index. Its fix must keep
all original simultaneous-loss and ownership assertions.

The artifact-first path now runs through the shared read-only Astra executor,
normal lane admission, checkpoint retention and exact-tree review. Focused
tests cover the bridge lifecycle and a review wait followed by gate acceptance,
including unchanged peer-lane state. The required-test list also extends the
expected inventory from exact Rust declarations after those tests pass; it
does not accept every test discovered in a failing gate. The live witness has
eight required tests: the corrected fixture, its expansion regression and six
other tests introduced by observed main but missing from its inventory.

Test-only ownership is proved from the exact source tree, not a `_tests.rs`
filename. In addition to a trailing inline `#[cfg(test)]` module, the pilot
accepts a direct external `crate/src/<module>.rs` only through one unchanged
regular `src/lib.rs` declaration, `#[cfg(test)] mod <module>;`. Alternate
module/path/Cargo references and ambiguous `include!` use are rejected. This
also permits existing `vizier-game-core` external test modules; it does not
grant that crate's production code or broaden foundation authority. The
parent blob and exact declaration remain part of the approved patch proof.

## Follow-on: source catalog publication

LEG/ICE intake currently requires catalogs inside an accepted lane delivery.
Waiting for another old-set card cohort merely to carry those catalogs creates
an unnecessary dependency. Add a catalog-purpose integration subject only
after the repair slice works.

Bind the accepted predecessor and exact catalog change, retain its semantic
review and full gate, and publish through the shared lock and compare-and-swap.
Record a distinct accepted-publication ancestry edge. Source admission may
follow that edge while preserving the lane's original publication receipt; do
not pretend catalog bootstrap was a card implementation or rewrite its build.

Catalog publication spends no card retry or cohort slot. Actual fresh-card
admission still spends its normal generation/cohort reservation and obeys the
shared card limit, source pins and prior Oracle history. The standing packet
policy then replenishes only at accepted, drained publication boundaries.

The artifact-first implementation is `card-agent-catalog-publish.py`. Compose
the authored catalogs on an actually published predecessor; do not change a
running lane's worktree or source pins. Its `inventory` command executes the
exact printing-metadata regression and extends that predecessor's expected
test inventory. Commit generated artifacts before `prepare`, which checks the
clean exact tree and pinned source membership, retains its complete file/blob
inventory in bounded semantic-evidence chunks, and queues the ordinary
read-only Astra review. Invoke the CLI from the clean pinned workflow executor:
preparation advertises the immutable review object in that executor's Git
repository, even when the authoring tree is a separate clone. It does not move
the executor's HEAD or change its files. The printing adapter exception is
exactly the added
`tcgplayer_etched_id` presentation-field classification, not a general runtime
grant. Catalog support cannot declare newly verified cards.

Run the existing full `scripts/verify.sh --report ...` gate on that reviewed
tree with the normal shared build resources, then retain an exact `HEAD`
bundle. `accept` checks the terminal review, required-test receipt, bundle and
complete exact-commit gate. `publish` uses the existing trusted ledger, Git
lock, normal push/CAS and crash recovery. The publication receipt, distinct
catalog ancestry edge and parent-main advance commit together. No epoch,
candidate, delivered-card count, retry allowance or cohort reservation is
created. The lane's original publication receipt remains unchanged.

Catalog review is bound to the parent and exact subject, not the lane's current
generation. B may enter its next cohort while this review runs. Existing active
lanes keep their bases and pins after catalog publication; additive source
admission can consume the accepted descendant only at a later genuinely
published, drained cohort boundary. The existing retirement-lineage restriction
on changed source pins remains. Standing policy activation still requires the
checked additive admission receipt.

There is no automatic catalog rebase or renewed review allowance. If another
publication advances main during review/gating, publication fails closed on
the stale predecessor. Prefer preparing the first catalog during a peer's
editing window. The explicit `settle` command acquires the same Git/ledger lock
and refuses unresolved publication intents or live reviews. It retains all
review/attempt/acceptance evidence, invalidates the settled ticket, and releases
only its own exact reservations. An unstarted review becomes refused; a
terminal review's bytes and counters remain unchanged. Accepted catalog
publication must finish its existing intent rather than being settled.
