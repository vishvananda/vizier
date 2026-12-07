"""Trusted cross-host transport for one pre-integration packet review."""

from contextlib import closing
import base64
import json
from pathlib import Path
import re
import secrets

import card_agent_backend as backend
import card_agent_contract as contract
import card_agent_draft as draft
import card_agent_fleet_resources as fleet
import card_agent_optimistic as staging
import card_agent_optimistic_resources as resources
import card_agent_profiles as profiles
import card_agent_review as review
import card_agent_store as store


STOP_CONTRACT = "card-optimistic-remote-packet-review-stopped-v1"


def _start(db, identity):
    event = db.execute(
        "SELECT id,payload FROM history WHERE kind='packet-review-started' "
        "AND json_extract(payload,'$.job_id')=? ORDER BY id DESC LIMIT 1",
        (identity,),
    ).fetchone()
    if not event:
        raise ValueError("packet has no pending remote review")
    value = json.loads(event["payload"])
    if value.get("mode") != "remote":
        raise ValueError("packet has no pending remote review")
    return event["id"], value


def retained_review_envelope(db, identity, review_job, attempt_id):
    """The continuation a usage-killed reviewer was explicitly authorized to resume.

    A reviewer that dies on a shared usage limit retains its unverified
    checkpoint, and the operator records a packet-review retry. Without this
    the remote path restarted that review from scratch while the retained
    record said the earlier conversation was still available. The envelope is
    built from the same retained draft and validated by the same contract the
    in-process path uses, so a remote reviewer resumes exactly what a local one
    would. Returns the envelope and its guidance, or (None, None).
    """
    from card_agent_optimistic_execution import retained_draft
    row = db.execute("SELECT * FROM packets WHERE id=?", (identity,)).fetchone()
    if not row:
        raise ValueError("packet has no remote review to continue")
    note_row = db.execute(
        "SELECT id,payload FROM history WHERE kind='stage-retry' "
        "AND json_extract(payload,'$.stage')='packet-review' "
        "AND json_extract(payload,'$.identity')=? ORDER BY id DESC LIMIT 1", (identity,)
    ).fetchone()
    if not note_row:
        return None, None
    note = json.loads(note_row["payload"])
    if "draft_checkpoint" not in note:
        return None, None
    previous = note.get("previous") or {}
    if (previous.get("job") != row["job"] or previous.get("digest") != row["digest"]
            or previous.get("candidate") != row["candidate"]):
        raise ValueError("packet-review draft assignment changed after authorization")
    descriptor, data = retained_draft(
        previous, note["draft_checkpoint"], db=db,
        assignment=review_job, start_kind="packet-review-started")
    envelope = {"authorization": {"contract": draft.CONTINUATION,
                **draft.job_binding(review_job),
                "parent_attempt_id": descriptor["attempt_id"], "attempt_id": attempt_id,
                "checkpoint_sha256": descriptor["sha256"],
                "authorization": {"event_id": note_row["id"],
                    "event_type": "terminal-retry-authorized",
                    "reason": note["reason"]}},
                "checkpoint_base64": base64.b64encode(data).decode()}
    draft.validate_continuation(envelope, review_job, attempt_id)
    return envelope, note.get("reason")


def _checked_start(start):
    job = start.get("job")
    contract.parse_job(job)
    if (job.get("execution_profile") != "opus-packet-review"
            or review.digest(job) != start.get("job_digest")
            or review.digest(start.get("implementation")) != start.get("implementation_digest")):
        raise ValueError("pending packet review assignment changed")
    return job


def prepare(database, identity, state_dir, host=None):
    """Reserve and export one exact candidate; `host` is the reviewer's logical host, recorded for the page."""
    database = Path(database).resolve()
    state_dir = Path(state_dir).resolve()
    # A spent credential channel must not start a stage. Otherwise the reviewer
    # launches, dies on the limit, and strands a fleet reservation that no
    # recovery can reclaim, because a capacity death proves no cleanup. The
    # driver dispatch path already waits this way; the remote path did not.
    held = channel_hold()
    if held is not None:
        return held
    with closing(staging.connect(database)) as db:
        row = db.execute("SELECT * FROM packets WHERE id=?", (identity,)).fetchone()
        if not row or row["status"] != "candidate" or not row["candidate"]:
            raise ValueError("packet is not awaiting packet review")
        source_job = json.loads(row["job"])
        if "template_generation" in source_job:
            # Its review is the native check the staging host's dispatcher runs; never a model's.
            raise ValueError("a template packet's review is native, not a remote model review")
        if source_job.get("execution_profile") == profiles.FOUNDATION_EDIT:
            # Its editor was the foundation role, so no model reviews it (card_agent_foundation_review).
            raise ValueError("a foundation packet's review is native, not a remote model review")
        implementation = json.loads(row["candidate"])
        job = {**source_job, "execution_profile": "opus-packet-review"}
        contract.parse_job(job)
        implementation_digest = review.digest(implementation)
    resource = resources.acquire(database, "packet-review", identity)
    if resource and resource.get("status") == "held":
        return resource
    token = secrets.token_hex(16)
    directory = state_dir / token
    try:
        directory.mkdir(parents=True, exist_ok=False)
        with closing(staging.connect(database)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            current = db.execute("SELECT * FROM packets WHERE id=?", (identity,)).fetchone()
            if (not current or current["status"] != "candidate"
                    or current["job"] != row["job"] or current["candidate"] != row["candidate"]):
                raise ValueError("packet changed before its remote review start")
            attempt_id = identity + "-packet-review-" + token[:12]
            continuation, guidance = retained_review_envelope(db, identity, job, attempt_id)
            start = {
                "job_id": identity,
                "mode": "remote",
                **({"host": host} if host in profiles.PLACEMENTS else {}),
                "attempt": str(directory),
                "attempt_id": attempt_id,
                "source_job": source_job,
                "job": job,
                "job_digest": review.digest(job),
                "implementation": implementation,
                "implementation_digest": implementation_digest,
                **({"continuation": continuation} if continuation else {}),
                **({"guidance": guidance} if guidance else {}),
                **({"fleet_resource": resource} if resource else {}),
            }
            db.execute("UPDATE packets SET status='reviewing',attempt=? WHERE id=?",
                       (str(directory), identity))
            staging.record(db, "packet-review-started", start)
        return {key: start[key] for key in (
            "job_id", "attempt", "attempt_id", "job", "job_digest", "implementation",
            "implementation_digest", "continuation", "guidance"
        ) if key in start} | {"fleet_resource": resource}
    except BaseException as error:
        resources.finish(resource, [], error)
        raise


def channel_hold():
    """The active hold on the reviewer lane's credential, or None when free."""
    profile = profiles.resolve("opus-packet-review")
    channel = profiles.credential_channel(profile.backend)
    if not channel:
        return None
    value = backend.capacity_hold(channel)
    if value is None:
        return None
    return {"status": "held", "channel": channel, "reason":
            f"{channel} capacity is held until its recorded reset",
            "capacity_hold": value}


def prepare_next(database, state_dir, host=None):
    """Prepare the oldest candidate a model reviews. A concurrent winner is reported as idle."""
    with closing(staging.connect(database)) as db:
        row = db.execute("SELECT id FROM packets WHERE status='candidate' "
                         "AND json_extract(job,'$.template_generation') IS NULL "
                         "AND coalesce(json_extract(job,'$.execution_profile'),'') != ? "
                         "ORDER BY rowid LIMIT 1", (profiles.FOUNDATION_EDIT,)).fetchone()
    if not row:
        return {"status": "idle"}
    try:
        return prepare(database, row[0], state_dir, host)
    except ValueError as error:
        if "changed before" in str(error) or "not awaiting" in str(error):
            return {"status": "raced"}
        raise


def _pending(db, identity, status="reviewing"):
    """The packet in `status` under its latest remote review start, whose source it still holds."""
    row = db.execute("SELECT * FROM packets WHERE id=?", (identity,)).fetchone()
    if not row or row["status"] != status:
        raise ValueError("packet has no pending review")
    start_id, start = _start(db, identity)
    _checked_start(start)
    if (json.loads(row["job"]) != start.get("source_job")
            or json.loads(row["candidate"]) != start["implementation"]):
        raise ValueError("pending packet review source changed")
    return row, start_id, start


def _recorded_result(db, identity, start_id):
    """The one review result recorded after this start, as (kind, payload), or None.

    A result is recorded in one transaction and its fleet slot released in the next. When the release raised
    (2026-10-17, corpus-ev-95ad7426), the reviewer host's wrapper re-sent the same result every 35 seconds and
    each resend was refused as having no pending review: that reviewer took no new work for 14 hours and its
    model and astra slots stayed held. A resend whose result equals the one recorded for the same start now
    finishes the release instead (`_resent_review`, `_resent_failure`). A different result, another start or
    any other packet state is still refused.
    """
    rows = db.execute(
        "SELECT kind,payload FROM history WHERE kind IN ('packet-reviewed','packet-review-failed') "
        "AND json_extract(payload,'$.job_id')=? AND id>? ORDER BY id", (identity, start_id)).fetchall()
    return (rows[0]["kind"], json.loads(rows[0]["payload"])) if len(rows) == 1 else None


# A reviewed packet keeps its candidate when the integrator freezes it into a batch, which may come before a resend.
HOLDS_REVIEWED = ("reviewed", "consolidating")


def _receipt(identity, start, candidate, result, boundary_check):
    return {
        "contract": "card-packet-review-v1",
        "job_id": identity,
        "implementation_digest": start["implementation_digest"],
        "reviewed_digest": review.digest(candidate),
        "result": result,
        "execution": candidate.get("execution"),
        **({contract.BOUNDARY_CHECK: True} if boundary_check is True else {}),
    }


def _resent_review(db, identity, candidate, result, boundary_check):
    """This review's receipt when the packet already holds exactly it as its latest start's result, else None."""
    row = db.execute("SELECT * FROM packets WHERE id=?", (identity,)).fetchone()
    if (not row or row["status"] not in HOLDS_REVIEWED or not row["candidate"]
            or json.loads(row["candidate"]) != candidate):
        return None
    start_id, start = _start(db, identity)
    _checked_start(start)
    if json.loads(row["job"]) != start.get("source_job"):
        return None
    receipt = _receipt(identity, start, candidate, result, boundary_check)
    recorded = {"job_id": identity, "implementation_digest": start["implementation_digest"],
                "reviewed_digest": review.digest(candidate), "review": receipt}
    return receipt if _recorded_result(db, identity, start_id) == ("packet-reviewed", recorded) else None


def accept(database, identity, candidate, result, *, stopped_evidence=None, boundary_check=False):
    """Accept the exact reviewed candidate, then release its remote fleet owner.

    `boundary_check` is the reviewer host's runner attestation that its audit applied the serialized-boundary
    rule (`card_agent_review.runner_attestation`); the handoff repeats that rule only under a review that saw it.
    A resend of a result already accepted only completes the release.
    """
    try:
        with closing(staging.connect(database)) as db:
            receipt = _resent_review(db, identity, candidate, result, boundary_check)
            if receipt is None:
                _, _, start = _pending(db, identity)
        if receipt is None:
            receipt = _receipt(identity, start, candidate, result, boundary_check)
            staging.reviewed_candidate(database, identity, start["implementation"], candidate, receipt)
        return {"status": "reviewed", "job_id": identity, "candidate": candidate, "review": receipt}
    finally:
        if stopped_evidence is not None:
            complete_resource(database, identity, stopped_evidence)


def _failure(identity, attempt, job_digest, reason):
    return {"job_id": identity, "attempt": attempt, "mode": "remote",
            "job_digest": job_digest, "error": reason[:1500]}


def _resent_failure(db, identity, reason, job_digest):
    """Whether this exact failure is already the recorded result of the packet's latest start."""
    row = db.execute("SELECT status FROM packets WHERE id=?", (identity,)).fetchone()
    if not row or row["status"] != "review-failed":
        return False
    _, start_id, start = _pending(db, identity, "review-failed")
    return (job_digest == start["job_digest"] and _recorded_result(db, identity, start_id) == (
        "packet-review-failed", _failure(identity, start["attempt"], job_digest, reason)))


def fail(database, identity, reason, *, job_digest, stopped_evidence=None):
    """Record a failure for the pending review, then release its fleet owner; a resend only completes the release."""
    if not isinstance(reason, str) or not reason.strip():
        raise ValueError("remote packet review failure requires a reason")
    with closing(staging.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        if not _resent_failure(db, identity, reason, job_digest):
            row, _, start = _pending(db, identity)
            if job_digest != start["job_digest"]:
                raise ValueError("failure belongs to a stale packet review")
            db.execute("UPDATE packets SET status='review-failed' WHERE id=?", (identity,))
            staging.record(db, "packet-review-failed", _failure(identity, row["attempt"], job_digest, reason))
    if stopped_evidence is not None:
        complete_resource(database, identity, stopped_evidence)


def checked_stop(proof, start):
    resource = start.get("fleet_resource")
    if not resource:
        raise ValueError("remote packet review has no retained resource owner")
    reservation = resource["reservation"]
    if (not isinstance(proof, dict) or set(proof) != {
            "contract", "job_digest", "token", "owner", "host", "executor", "stopped",
            "groups", "no_child_started"
        } or proof.get("contract") != STOP_CONTRACT
            or proof.get("job_digest") != start["job_digest"]
            or proof.get("token") != reservation["token"]
            or proof.get("owner") != reservation["owner"] or proof.get("stopped") is not True
            or not isinstance(proof.get("host"), str) or not proof["host"].strip()
            or not re.fullmatch(r"[0-9a-f]{40}", str(proof.get("executor", "")))):
        raise ValueError("stopped evidence differs from the exact packet review owner")
    groups = proof["groups"]
    if (not isinstance(groups, list) or len(groups) > 32
            or type(proof["no_child_started"]) is not bool
            or proof["no_child_started"] != (not groups)):
        raise ValueError("stopped evidence lacks bounded owned process groups")
    for group in groups:
        if (not isinstance(group, dict) or set(group) != {"pgid", "stopped", "evidence"}
                or type(group.get("pgid")) is not int or group["pgid"] <= 0
                or group.get("stopped") is not True
                or group.get("evidence") != "owned process-group census: no live members"):
            raise ValueError("packet review process cleanup is not independently observed stopped")
    return resource


def complete_resource(database, identity, proof):
    """Release only after a terminal result and trusted local process census.

    A slot this exact owner already released, by an earlier delivery or by trusted recovery, returns that release.
    """
    with closing(staging.connect(database)) as db:
        start_id, start = _start(db, identity)
    _checked_start(start)
    resource = checked_stop(proof, start)
    reservation = resource["reservation"]
    database = Path(database).resolve()
    if (resource["database"] != str(database) or resource["identity"] != identity
            or resource["stage"] != "packet-review"
            or reservation["resources"] != {"model": 1, "astra": 1}
            or reservation["owner"]["stage"] != f"optimistic-packet-review:{database}:{identity}"
            or reservation["owner"]["attempt"] != reservation["token"]):
        raise ValueError("packet review stop belongs to another reservation")
    legacy = Path(resource["legacy_database"])
    with closing(store.connect(legacy)) as owner, owner:
        owner.execute("BEGIN IMMEDIATE")
        with closing(staging.connect(database)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            saved = db.execute("SELECT payload FROM history WHERE id=?", (start_id,)).fetchone()
            if not saved or json.loads(saved[0]) != start:
                raise ValueError("packet review start changed before resource completion")
            terminal = db.execute(
                "SELECT 1 FROM history WHERE kind IN ('packet-reviewed','packet-review-failed') "
                "AND json_extract(payload,'$.job_id')=? AND id>?", (identity, start_id)
            ).fetchone()
            if not terminal:
                raise ValueError("packet review result must be recorded before resource completion")
            retained = fleet.records(owner).get(reservation["token"])
            if not retained or retained["reservation"] != reservation:
                raise ValueError("packet review resource differs from its retained fleet owner")
            quiescence = {"stopped": True, "evidence": json.dumps(proof, sort_keys=True)}
            released = retained["release"]
            if released is None:
                released = fleet.release(owner, reservation["token"], reservation["owner"], quiescence)
            elif (released.get("token") != reservation["token"] or released.get("owner") != reservation["owner"]
                  or (released.get("quiescence") or {}).get("stopped") is not True):
                raise ValueError("packet review resource was released under another owner")
            previous = db.execute(
                "SELECT payload FROM history WHERE kind='remote-packet-review-resource-released' "
                "AND json_extract(payload,'$.token')=?", (reservation["token"],)
            ).fetchone()
            if previous and json.loads(previous[0]) != released:
                raise ValueError("packet review release evidence changed")
            # A slot released under other evidence (`recover-stranded` after this result's first delivery
            # failed) keeps that release and its own receipt: a resend completes on it and records nothing.
            if not previous and released["quiescence"] == quiescence:
                staging.record(db, "remote-packet-review-resource-released", released)
            return released
