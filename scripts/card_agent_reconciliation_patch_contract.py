"""Exact artifact-first Astra reconciliation approval contract."""

from card_agent_patch_contract import PatchContract

CONTRACT = "card-reconciliation-patch-job-v1"
POLICY = "card-reconciliation-patch-v1"
PROMPT = "card-agent-reconciliation-patch-prompt-v1.txt"
ENQUEUED = "reconciliation-patch-enqueued"
ADMITTED = "reconciliation-patch-admitted"
SPENT = "reconciliation-patch-build-reserved"
APPLIED = "reconciliation-patch-applied"
REVIEW = "reconciliation-patch-review-enqueued"
LABEL = "reconciliation-patch-context"
STAGE = "reconciliation-patch"
GUIDANCE = (
    "Review the supplied exact patch of the retained failed reconciled tree, not a card replacement. "
    "Decide approve or refused. Keep the observed main, selected candidate bytes, every original card "
    "obligation, compatibility decision, gate and retry limit unchanged. The pilot permits only existing "
    "delegated Rust owners' inline or proven external cfg(test) modules. Existing vizier-game-core "
    "external test modules are also allowed only through their unchanged, unambiguous cfg(test) parent; "
    "no game-core production-owner grant is implied. Production code cannot change. Verify that the "
    "patch fixes the retained failure without deleting or weakening original behavior assertions, hiding "
    "a runtime defect, or waiving a check. Require the supplied exact reproduction and regression tests. "
    "After those exact tests execute successfully, the trusted expected-test inventory may add only their "
    "approved identities; removal, skipped-test and full-gate checks remain unchanged. "
    "Approval grants one application plus fresh focused checks, artifact generation, characterization, "
    "one final exact-tree review within the existing six-review cap, and the full production gate. "
    "It does not approve publication or renew any spent metadata, card or review ticket. Return exactly "
    "decision, summary, subject_digest, patch_commit, paths, tests, compatibility and evidence. Copy the "
    "supplied binding, paths and tests verbatim; compatibility must be unchanged."
)

_CONTRACT = PatchContract(CONTRACT, POLICY, LABEL, GUIDANCE, "reconcile-patch-", "reconcile-")
context = _CONTRACT.context
parse_job = _CONTRACT.parse_job
parse_result = _CONTRACT.parse_result
preserve_result = _CONTRACT.preserve_result
preserve_result_for_job = _CONTRACT.preserve_result_for_job
_packet = _CONTRACT.packet
