"""Two explicit artifact-first test-maintenance cycles; no card retry renewal."""

import sys
import json
from card_agent_integration_patch_flow import PatchFlow
from card_agent_integration_maintenance_contract import (
    CONTRACT, POLICY, PROMPT, ENQUEUED, ADMITTED, SPENT, APPLIED, REVIEW, LABEL, STAGE,
    GUIDANCE, context, parse_job, parse_result, preserve_result, preserve_result_for_job, _packet,
)
from card_agent_integration_maintenance_proof import (
    MAX_CYCLES, REVIEW_LIMIT, subject, patch_proof, check_continuations, claims, reserve_paths,
)
from card_agent_reconciliation_patch_proof import history


def enqueue_fields(saved):
    return {"cycle": saved["cycle"]}


def continuation_proof(db, value, failed_build_id):
    return False  # A failed maintenance build does not renew its cycle.


def prepare_continuation(db, value, checkpoint):
    return None


def require_prior_approval(db, value):
    row = db.execute("SELECT * FROM jobs WHERE id=?", (value["job_id"],)).fetchone()
    if row is None or _flow._approved(db, parse_job(json.loads(row["job_json"])), row) != value["approval"]:
        raise ValueError("maintenance handoff lost its terminal exact Astra approval")


_flow = PatchFlow(sys.modules[__name__])
event = _flow.event
plan = _flow.plan
enqueue = _flow.enqueue
retained_packet = _flow.retained_packet
ticket = _flow.ticket
admit = _flow.admit
checked = _flow.checked
can_resume = _flow.can_resume
prepare_build = _flow.prepare_build
reserve_build = _flow.reserve_build
apply_patch = _flow.apply_patch
review_authorization = _flow.review_authorization
require_enqueue = _flow.require_enqueue
pending_status = _flow.pending_status
