"""Exact artifact-first Astra maintenance approval contract."""

from card_agent_patch_contract import PatchContract

CONTRACT = "card-integration-maintenance-job-v2"
POLICY = "integration-maintenance-v2"
PROMPT = "card-agent-integration-maintenance-prompt-v2.txt"
ENQUEUED = "integration-maintenance-enqueued"
ADMITTED = "integration-maintenance-admitted"
SPENT = "integration-maintenance-build-reserved"
APPLIED = "integration-maintenance-applied"
REVIEW = "integration-maintenance-review-enqueued"
LABEL = "integration-maintenance-context"
STAGE = "integration-maintenance"
HISTORY_KEYS = frozenset({"builds", "prior_review_ids", "prior_reviews", "prior_events", "prior_jobs", "prior_attempts"})
GUIDANCE = (
    "Review the exact test-only patch against its retained failed full gate and reviewed checkpoint. "
    "Approve or refuse without editing. Keep candidate bytes, card obligations, compatibility, source "
    "pins, observed main and all historical reviews and spent allowances unchanged. At most four existing "
    "paths are granted: proved Rust cfg(test) regions, web/tests/*.test.ts and web/tests/helpers/*.ts. "
    "No production imports, deleted tests, weakened assertions, skipped checks, verification scripts, "
    "configuration, budgets or tooling edits are authorized. Inspect every changed assertion and prove "
    "that its original behavioral obligation survives. A test-only patch must not hide a runtime defect. "
    "The supplied web-tests selector runs the full web test stage and typecheck; Rust selectors run exact "
    "regressions. Fresh card-focused checks, generated evidence and characterization follow application. "
    "This version permits two maintenance cycles per epoch, one approval/application/final semantic "
    "review each, distinct from the ordinary six and bounded to eight combined reviews. A failed or "
    "refused reservation stays spent. This approval does not approve delivery: the new exact-tree "
    "semantic review and full production gate remain mandatory. Copy the exact subject, patch, paths "
    "and tests; compatibility must be unchanged. Return decision, summary, subject_digest, patch_commit, "
    "paths, tests, compatibility and evidence."
)

_CONTRACT = PatchContract(CONTRACT, POLICY, LABEL, GUIDANCE, "maintenance-patch-", "maintenance-",
                          HISTORY_KEYS, include_maintenance_cycle=True)
context = _CONTRACT.context
subject_items = _CONTRACT.subject_items
parse_job = _CONTRACT.parse_job
parse_result = _CONTRACT.parse_result
preserve_result = _CONTRACT.preserve_result
preserve_result_for_job = _CONTRACT.preserve_result_for_job
_packet = _CONTRACT.packet
