"""Approve one exact test-only patch of a failed reconciled checkpoint.

Artifact-first pilot: this module never authors a patch, runs a model, changes
selected candidates, or adopts a new main. Ordinary review/gate/publication
remain mandatory. Git preparation occurs outside the SQLite writer.
"""

from contextlib import closing
import json
from pathlib import Path
import tempfile

import card_agent_epoch_checkpoint as checkpoints
import card_agent_epoch_repair as repair
import card_agent_lanes as lanes
import card_agent_publish as publisher
import card_agent_review as review
import card_agent_store as store
import card_agent_supervisor_contract as supervisor

from card_agent_reconciliation_patch_contract import (
    CONTRACT, POLICY, PROMPT, ENQUEUED, ADMITTED, SPENT, APPLIED, REVIEW, LABEL, STAGE, GUIDANCE,
    context, parse_job, parse_result, preserve_result, preserve_result_for_job, _packet,
)
from card_agent_reconciliation_patch_proof import (
    rows, compact, history, _state, _quiescent, _reconciliation, subject, _test_region, patch_proof, _claims,
)


REVIEW_LIMIT = supervisor.AUTHORITY["max_epoch_reviews"]

def enqueue_fields(saved):
    return {}

def claims(db, patch, owner, saved):
    _claims(db, patch, owner)

def reserve_paths(db, patch, owner, saved, stamp):
    for name in patch["files"]:
        db.execute("INSERT INTO owner_reservations(claim_key,owner,reason,expires_epoch,created_at,updated_at) VALUES(?,?,?,NULL,?,?)",
            ("path:" + name, owner, POLICY + " exact patch review/application", stamp, stamp))

def check_continuations(db, value):
    from card_agent_reconciliation_patch_retry import check_reserved
    from card_agent_reconciliation_review_resume import check_reserved as assembly
    check_reserved(db, value)
    assembly(db, value)

def continuation_proof(db, value, failed_build_id):
    from card_agent_reconciliation_patch_retry import proof
    from card_agent_reconciliation_review_resume import proof as assembly
    return proof(db, value, failed_build_id) is not None or assembly(db, value, failed_build_id) is not None

def prepare_continuation(db, value, checkpoint):
    from card_agent_reconciliation_patch_retry import prepared
    from card_agent_reconciliation_review_resume import prepared as assembly
    return prepared(db, value, checkpoint) or assembly(db, value, checkpoint)

import sys
from card_agent_integration_patch_flow import PatchFlow
_flow = PatchFlow(sys.modules[__name__])
event = _flow.event
plan = _flow.plan
_retain = _flow._retain
enqueue = _flow.enqueue
retained_packet = _flow.retained_packet
_approved = _flow._approved
ticket = _flow.ticket
admit = _flow.admit
checked = _flow.checked
can_resume = _flow.can_resume
prepare_build = _flow.prepare_build
reserve_build = _flow.reserve_build
_building = _flow._building
apply_patch = _flow.apply_patch
_corrected_boundary = _flow._corrected_boundary
review_authorization = _flow.review_authorization
require_enqueue = _flow.require_enqueue
pending_status = _flow.pending_status
