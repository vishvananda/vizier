"""One operator-authorized repair/review after a lineage exhausts automation.

Keep the epoch, candidates and prior review jobs. This receipt does not approve
code, serialized contracts, or a publication; all existing gates still apply.
"""

from contextlib import closing
import json

import card_agent_contract as contract
import card_agent_store as store
from card_agent_epoch_checkpoint import artifact
from card_agent_review import digest

EVENT = "epoch-repair-continuation-authorized"


def history(db, epoch_id):
    return sorted(r[0] for r in db.execute(
        "SELECT id FROM jobs WHERE kind='semantic-review' AND "
        "json_extract(job_json,'$.lineage_id')=?", (f"epoch-{epoch_id[:70]}",),
    ))


def retained(db, epoch_id):
    row = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch' "
                     "AND entity_id=? AND event_type=? ORDER BY id DESC LIMIT 1",
                     (epoch_id, EVENT)).fetchone()
    return json.loads(row[0]) if row else None


def permits(db, manifest):
    receipt = retained(db, manifest["epoch_id"])
    if not receipt or receipt["prior_review_ids"] != history(db, manifest["epoch_id"]):
        return False
    from card_agent_epoch_repair import event
    boundary = event(db, manifest["epoch_id"], "review-boundary-retained")
    return (boundary is not None
            and json.loads(boundary["payload_json"])["digest"] == receipt["boundary_digest"]
            and all(receipt[k] == manifest[k] for k in ("epoch_id", "failed_build_id", "review_id")))


def authorize(database, epoch_id, failed_build_id, review_id, prior_review_ids, approved_by, reason):
    """Explicit, paused operation; never called automatically by a supervisor."""
    # The bridge caps approvers at 200 and reasons at 2000 bytes. Leave room
    # for the durable continuation digest appended to the review reason.
    for key, value, limit in (("approved_by", approved_by, 200), ("reason", reason, 1700)):
        contract.bounded_text(value, key, limit)
        if not value.strip():
            raise ValueError(f"continuation requires {key}")
    header = dict(epoch_id=epoch_id, failed_build_id=failed_build_id, review_id=review_id)
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        store.require_lease_authority(db, None)
        if not store.leasing_paused(db) or store.live_lease_count(db):
            raise ValueError("continuation requires a paused, quiescent queue")
        current = history(db, epoch_id)
        if len(current) < 2 or prior_review_ids != current:
            raise ValueError("continuation must name the exhausted current review history")
        from card_agent_epoch_repair import event, pending, reviewed_failure
        if pending(db, epoch_id):
            raise ValueError("cannot authorize another continuation with a pending repair")
        # Bypass only the numeric budget during this explicit authorization.
        # Exact failed build, selected candidates, receipt/tree/model and
        # decision=repair are still checked by the ordinary boundary verifier.
        reviewed_failure(db, header, check_budget=False)
        boundary = event(db, epoch_id, "review-boundary-retained")
        boundary_digest = json.loads(boundary["payload_json"])["digest"]
        artifact(db, boundary_digest)
        receipt = {**header, "prior_review_ids": current, "approved_by": approved_by,
                   "reason": reason, "boundary_digest": boundary_digest}
        old = retained(db, epoch_id)
        if old == receipt:
            return receipt
        if old and old["prior_review_ids"] == current:
            raise ValueError("this exhausted boundary already has an immutable continuation")
        store.record_event(db, "epoch", epoch_id, EVENT, receipt)
        return receipt


def review_authorization(db, job):
    """Use the existing bridge's one-extra-review contract after verified repair."""
    prefix = "epoch-"
    if not job["lineage_id"].startswith(prefix):
        return None
    epoch_id = job["lineage_id"][len(prefix):]
    receipt = retained(db, epoch_id)
    if not receipt or receipt["prior_review_ids"] != history(db, epoch_id):
        return None
    from card_agent_epoch_repair import event
    applied = event(db, epoch_id, "epoch-repair-applied")
    if not applied:
        return None
    value = json.loads(applied["payload_json"])
    if any(value[k] != receipt[k] for k in ("failed_build_id", "review_id")):
        return None
    manifest = json.loads(artifact(db, value["manifest_digest"]).read_text())
    # The current boundary is now the repaired tree; the ticket deliberately
    # remains bound to the previous rejected tree and its applied manifest.
    if any(manifest[k] != receipt[k] for k in ("epoch_id", "failed_build_id", "review_id")):
        return None
    boundary_row = event(db, epoch_id, "review-boundary-retained")
    boundary = json.loads(artifact(db, json.loads(boundary_row["payload_json"])["digest"]).read_text())
    selected = [r[0] for r in db.execute(
        "SELECT candidate_id FROM epoch_candidates WHERE epoch_id=? AND disposition='selected' ORDER BY position",
        (epoch_id,),
    )]
    previous = json.loads(artifact(db, receipt["boundary_digest"]).read_text())
    replacements = {r["old"]: r["new"] for r in value["replacements"]}
    expected = [replacements.get(c, c) for c in previous["candidate_ids"]]
    if (boundary["epoch_id"] != epoch_id or previous["epoch_id"] != epoch_id
            or boundary["target"] != job["base_ref"] or boundary["candidate_ids"] != selected
            or selected != expected or not set(replacements) <= set(previous["candidate_ids"])):
        raise ValueError("continued review differs from the verified repaired boundary")
    return {"approved_by": receipt["approved_by"], "prior_review_ids": receipt["prior_review_ids"],
            "reason": f"{receipt['reason']} [repair-continuation {digest(receipt)}]"}
