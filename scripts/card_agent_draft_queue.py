"""Retain unverified drafts and bind reuse to one recorded retry authority."""

import base64
from contextlib import closing
import hashlib
import json
from pathlib import Path

import card_agent_store as store
from card_agent_contract import IMPLEMENTATION_KINDS
from card_agent_epoch_checkpoint import artifact


def candidate_claims(db, job):
    claims = [dict(r) for r in db.execute("SELECT * FROM claims WHERE job_id=? ORDER BY claim_key", (job["job_id"],))]
    owned = {row["claim_key"]: row["claim_kind"] for row in claims}
    epoch = db.execute("SELECT COALESCE(MAX(epoch_number),0) FROM epochs").fetchone()[0]
    for key, kind in store.job_requirement_rows(job):
        reservation = db.execute("SELECT owner FROM owner_reservations WHERE claim_key=? "
                                 "AND (expires_epoch IS NULL OR expires_epoch>=?)", (key, epoch)).fetchone()
        if owned.get(key) != kind or reservation and reservation[0] != job["job_id"]:
            raise ValueError("candidate retry requires every declared claim kind and current ownership")
    return claims  # Extra retained claims remain part of the exact approval snapshot.


def candidate_retry_state(db, job_id, candidate_id, validation_id, *, automatic_scope=None, operator_scope=None):
    """Exact failed boundary used both before preparation and inside retry CAS."""
    automatic = None
    operator = None
    if automatic_scope is not None and operator_scope is not None:
        raise ValueError("candidate retry requires exactly one authority")
    if operator_scope is not None:
        from card_agent_lane_operator_retry import require_retry_authority
        operator = require_retry_authority(db, job_id, operator_scope)
    elif automatic_scope is not None:
        from card_agent_lane_candidate_retry import require_retry_authority
        automatic = require_retry_authority(db, job_id, automatic_scope)
    else:
        store.require_lease_authority(db, None)
        if (not store.leasing_paused(db) or store.live_lease_count(db)
                or db.execute("SELECT 1 FROM canary_runs WHERE status='running'").fetchone()):
            raise ValueError("candidate retry requires a paused, quiescent queue")
    job = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    candidate = store.latest_candidate(db, job_id)
    validations = db.execute("SELECT * FROM validations WHERE candidate_id=? ORDER BY validation_number DESC",
                             (candidate_id,)).fetchall()
    validation = next((row for row in validations if row["status"] != "expired"), None)
    interrupted = [dict(row) for row in validations
                   if validation is not None and row["validation_number"] > validation["validation_number"]]
    allowed_status = {"verification-failed", "candidate-unverified"} if interrupted else {"verification-failed"}
    if (job is None or job["kind"] not in IMPLEMENTATION_KINDS or job["status"] not in allowed_status
            or not job["candidate_json"] or candidate is None or candidate["id"] != candidate_id
            or candidate["status"] != "unverified" or validation is None or validation["id"] != validation_id
            or validation["status"] != "failed" or validation["finished_at"] is None
            or any(row["status"] != "expired" or row["finished_at"] is None for row in interrupted)):
        raise ValueError("candidate retry requires the current failed candidate and latest failed validation")
    metadata = json.loads(job["candidate_json"])
    assignment = json.loads(job["job_json"])
    if (metadata != json.loads(candidate["metadata_json"]) or candidate["base_commit"] != assignment["base_ref"]
            or metadata["commit"] != candidate["commit_hash"] or metadata["tree"] != candidate["tree_hash"]
            or metadata["bundle_sha256"] != candidate["bundle_digest"]):
        raise ValueError("candidate retry metadata/base changed")
    wave = db.execute("SELECT base_commit,green_base FROM waves WHERE id=?", (job["wave_id"],)).fetchone()
    if wave is None or wave[0] != assignment["base_ref"] or not wave[1]:
        raise ValueError("candidate retry requires the unchanged admitted green base")
    parent = db.execute("SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number DESC LIMIT 1", (job_id,)).fetchone()
    failure = db.execute("SELECT * FROM events WHERE entity_type='validation' AND entity_id=? "
                         "AND event_type='validation-failed' ORDER BY id DESC LIMIT 1", (validation_id,)).fetchone()
    if (parent is None or parent["id"] != candidate["attempt_id"] or parent["stage"] != "candidate"
            or parent["finished_at"] is None or failure is None):
        raise ValueError("candidate retry requires its completed editor and retained failure receipt")
    if db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? AND event_type='candidate-retry-authorized' "
                  "AND json_extract(payload_json,'$.candidate.id')=?", (job_id, candidate_id)).fetchone():
        raise ValueError("candidate retry authorization already spent")
    life = db.execute("SELECT * FROM candidate_lifecycle WHERE candidate_id=?", (candidate_id,)).fetchone()
    return {"prior_job": dict(job), "candidate": dict(candidate), "validation": dict(validation),
            "interrupted_validations": interrupted,
            "failure_event": dict(failure), "parent_attempt": dict(parent), "lifecycle": dict(life) if life else None,
            "claims": candidate_claims(db, assignment),
            **({"automatic_retry": automatic} if automatic is not None else {}),
            **({"operator_retry": operator} if operator is not None else {})}


def prepare_candidate_retry(db, job_id, candidate_id, validation_id, reason, repo, directory, scope_amendment=None,
                            *, automatic_scope=None, operator_scope=None):
    from card_agent_draft import candidate_checkpoint, encode, retry_reason, write_json
    from card_agent_provenance import git
    reason = retry_reason({"reason": reason.strip() if isinstance(reason, str) else reason})
    if (automatic_scope is not None or operator_scope is not None) and scope_amendment is not None:
        raise ValueError("automatic candidate retry cannot amend the admitted grant")
    state = candidate_retry_state(db, job_id, candidate_id, validation_id, automatic_scope=automatic_scope, operator_scope=operator_scope)
    lane_proof = state.get("operator_retry", state.get("automatic_retry"))
    if (git(repo, *("status", "--porcelain")) or lane_proof is not None
            and git(repo, *("rev-parse", "HEAD")) != lane_proof["workflow_commit"]):
        raise ValueError("candidate retry requires a clean trusted executor")
    bundle = artifact(db, state["candidate"]["bundle_digest"])
    git(repo, *("bundle", "verify", str(bundle)))
    heads = git(repo, *("bundle", "list-heads", str(bundle)))
    if state["candidate"]["commit_hash"] not in {line.split()[0] for line in heads.splitlines()}:
        raise ValueError("candidate retry bundle does not advertise its exact commit")
    failure = json.loads(state["failure_event"]["payload_json"])
    logs = [artifact(db, value) for value in failure.get("log_artifacts", [])]
    for checksum in failure.get("retained_artifacts", []):
        artifact(db, checksum)

    def text_note(value):
        from card_agent_draft import MAX_NOTE_BYTES
        data = encode(value)
        retained = data[-MAX_NOTE_BYTES:]
        return {"text": retained.decode("utf-8", errors="replace"), "bytes": len(data), "truncated": len(data) > len(retained),
                "retained_sha256": hashlib.sha256(retained).hexdigest()}

    metadata = json.loads(state["prior_job"]["candidate_json"])
    checkpoint = candidate_checkpoint(repo, json.loads(state["prior_job"]["job_json"]), metadata,
                                     state["parent_attempt"]["id"], {
        "result": text_note(json.loads(state["prior_job"]["result_json"])) if state["prior_job"]["result_json"] else None,
        "state": text_note({"candidate_id": candidate_id, "commit": metadata["commit"], "tree": metadata["tree"],
                            "validation_id": validation_id, "failure_receipt": failure, "verification": "failed"}),
        "tool_state": None,
        "log": failure_notes(logs),
    })
    scope = None
    if scope_amendment is not None:
        from card_agent_candidate_scope import prepare
        from card_agent_draft import job_binding, validate_checkpoint
        scope = prepare(db, scope_amendment, state, repo)
        checkpoint["binding"] = job_binding(scope["job"])
        validate_checkpoint(checkpoint, scope["job"], state["parent_attempt"]["id"])
    data = encode(checkpoint)
    checksum = hashlib.sha256(data).hexdigest()
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / (checksum + ".json")
    if not path.exists():
        write_json(path, checkpoint)
    if store.sha256(path) != checksum:
        raise ValueError("candidate retry checkpoint changed")
    return {**state, **({"scope_amendment": scope} if scope else {}), "reason": reason, "checkpoint_digest": checksum,
            "checkpoint_path": str(path.resolve()), "executor_commit": git(repo, *("rev-parse", "HEAD"))}


def failure_notes(logs):
    """Retain the executor's post-refresh failure as well as validator output."""
    from card_agent_draft import MAX_NOTE_BYTES, encode, note
    if len(logs) < 2:
        return note(logs[0]) if logs else None
    # Each source remains registered in the failure receipt. Put executor output
    # last so tail truncation cannot discard its decisive post-validation error.
    entries = [{"name": path.name, "note": note(path)}
               for path in sorted(logs, key=lambda path: path.name == "executor.log")]
    data = encode(entries)
    retained = data[-MAX_NOTE_BYTES:]
    return {"text": retained.decode("utf-8", errors="replace"), "bytes": len(data),
            "truncated": len(data) > len(retained), "retained_sha256": hashlib.sha256(retained).hexdigest()}


def authorize_candidate_retry(db, job_id, prepared, repo, *, automatic_scope=None, operator_scope=None):
    from card_agent_draft import MEDIA_TYPE
    from card_agent_provenance import git
    current = candidate_retry_state(db, job_id, prepared["candidate"]["id"], prepared["validation"]["id"],
                                    automatic_scope=automatic_scope, operator_scope=operator_scope)
    if (current != {key: prepared[key] for key in current}
            or git(repo, *("rev-parse", "HEAD")) != prepared["executor_commit"]
            or git(repo, *("status", "--porcelain"))):
        raise ValueError("candidate retry boundary changed while preparing")
    scope = prepared.get("scope_amendment")
    if scope is not None:
        from card_agent_candidate_scope import prepare
        if prepare(db, scope["path"], current, repo) != scope:
            raise ValueError("scope amendment boundary changed while preparing")
    path = Path(prepared["checkpoint_path"])
    if store.register_artifact(db, path, MEDIA_TYPE) != prepared["checkpoint_digest"]:
        raise ValueError("candidate retry checkpoint changed during registration")
    if scope is not None:
        from card_agent_candidate_scope import apply
        apply(db, scope)
        prepared["continuation_job"] = scope["job"]
        prepared["continuation_claims"] = candidate_claims(db, scope["job"])
    if automatic_scope is not None:
        if scope is not None:
            raise ValueError("automatic candidate retry cannot amend the admitted grant")
        prepared["continuation_counters"] = {
            "automatic_edit_retries": current["prior_job"]["automatic_edit_retries"] + 1,
            "automatic_validation_retries": current["prior_job"]["automatic_validation_retries"],
        }
    store.record_event(db, "job", job_id, "candidate-retry-authorized", prepared)


def candidate_continuation(db, row, attempt_id, event, repo):
    from card_agent_draft import CONTINUATION, job_binding, read_bounded, validate_checkpoint
    from card_agent_provenance import git, validate
    approval = json.loads(event["payload_json"])
    job = json.loads(row["job_json"])
    parent = approval["parent_attempt"]
    attempt = db.execute("SELECT * FROM attempts WHERE id=?", (attempt_id,)).fetchone()
    candidate = store.latest_candidate(db, row["id"])
    if approval.get("scope_amendment") is not None:
        from card_agent_candidate_scope import require_receipt
        require_receipt(db, approval["scope_amendment"])
    expected_job = approval.get("continuation_job", json.loads(approval["prior_job"]["job_json"]))
    if (job_binding(job) != job_binding(expected_job)
            or attempt["attempt_number"] != approval.get("next_attempt_number", parent["attempt_number"] + 1)
            or candidate is None or dict(candidate) != approval["candidate"]
            or git(repo, *("rev-parse", "HEAD")) != approval["executor_commit"]):
        raise ValueError("candidate continuation changed its job, candidate, next attempt or executor pin")
    require_candidate_history(db, row, job, approval)
    validate(json.loads(approval["candidate"]["metadata_json"])["executor_provenance"], repo, job["job_kind"])
    data = read_bounded(artifact(db, approval["checkpoint_digest"]))
    validate_checkpoint(json.loads(data), job, parent["id"])
    prior = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? "
                       "AND event_type='draft-continuation-issued' AND json_extract(payload_json,'$.authorization.event_id')=?",
                       (row["id"], event["id"])).fetchone()
    authorization = {"contract": CONTINUATION, **job_binding(job), "parent_attempt_id": parent["id"],
                     "attempt_id": attempt_id, "checkpoint_sha256": approval["checkpoint_digest"],
                     "authorization": {"event_id": event["id"], "event_type": "candidate-retry-authorized", "reason": approval["reason"]}}
    if prior is None:
        store.record_event(db, "job", row["id"], "draft-continuation-issued", authorization)
    elif json.loads(prior[0]) != authorization:
        raise ValueError("candidate continuation authorization already issued to another attempt")
    return {"authorization": authorization, "checkpoint_base64": base64.b64encode(data).decode()}


def require_candidate_history(db, row, job, approval):
    if approval.get("operator_retry") is not None:
        from card_agent_lane_operator_retry import require_continuation_authority
        require_continuation_authority(db, row["id"], approval)
    if approval.get("automatic_retry") is not None:
        from card_agent_lane_candidate_retry import require_continuation_authority
        require_continuation_authority(db, row["id"], approval)
    parent = approval["parent_attempt"]
    life = db.execute("SELECT * FROM candidate_lifecycle WHERE candidate_id=?", (approval["candidate"]["id"],)).fetchone()
    failed = approval.get("preparation_failure")
    if (dict(db.execute("SELECT * FROM attempts WHERE id=?", (parent["id"],)).fetchone()) != parent
            or dict(db.execute("SELECT * FROM validations WHERE id=?", (approval["validation"]["id"],)).fetchone()) != approval["validation"]
            or any(row[key] != approval.get("continuation_counters", approval["prior_job"])[key]
                   for key in ("automatic_edit_retries", "automatic_validation_retries"))
            or (dict(life) if life else None) != approval["lifecycle"]
            or candidate_claims(db, job) != approval.get("continuation_claims", approval["claims"])
            or (failed is not None and dict(db.execute("SELECT * FROM attempts WHERE id=?", (failed["id"],)).fetchone()) != failed)):
        raise ValueError("candidate continuation history, counters or ownership changed")


def register_terminal_draft(db, request, job, result):
    from card_agent_draft import MEDIA_TYPE, read_bounded, validate_checkpoint
    metadata = request.get("draft_checkpoint")
    if metadata is None or result.get("decision") == "completed":
        return None
    if result.get("decision") not in {"needs_review", "needs_foundation", "refused", "executor-failed"}:
        raise ValueError("draft retention requires a non-candidate terminal outcome")
    if not isinstance(metadata, dict) or not isinstance(metadata.get("path"), str):
        raise ValueError("invalid terminal draft metadata")
    row = store.require_attempt_lease(db, job["job_id"], request["worker"], request["attempt_id"])
    if json.loads(row["job_json"]) != job:
        raise ValueError("draft assignment differs from the leased job")
    path = Path(metadata["path"])
    if not path.is_absolute():
        raise ValueError("terminal draft requires an absolute trusted artifact path")
    data = read_bounded(path)
    digest = hashlib.sha256(data).hexdigest()
    if metadata.get("sha256") != digest:
        raise ValueError("terminal draft digest changed")
    checkpoint = validate_checkpoint(json.loads(data), job, request["attempt_id"])
    payload = {"job_id": job["job_id"], "attempt_id": request["attempt_id"],
               "digest": digest, "binding": checkpoint["binding"],
               "verification": "unverified", "decision": result["decision"]}
    previous = db.execute("SELECT payload_json FROM events WHERE entity_type='attempt' AND entity_id=? "
                          "AND event_type='draft-retained'", (request["attempt_id"],)).fetchone()
    if previous:
        if json.loads(previous[0]) != payload:
            raise ValueError("attempt already retained a different draft")
        return payload
    if store.register_artifact(db, path, MEDIA_TYPE) != digest:
        raise ValueError("terminal draft changed during registration")
    store.record_event(db, "attempt", request["attempt_id"], "draft-retained", payload)
    return payload


def retain_failed_draft(database, job_id, worker, attempt_id, checkpoint_path):
    from card_agent_draft import read_bounded
    path = Path(checkpoint_path)
    data = read_bounded(path)
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        row = store.require_attempt_lease(db, job_id, worker, attempt_id)
        return register_terminal_draft(db, {
            "worker": worker, "attempt_id": attempt_id,
            "draft_checkpoint": {"path": str(path), "sha256": hashlib.sha256(data).hexdigest()},
        }, json.loads(row["job_json"]), {"decision": "executor-failed"})


def retained_draft_continuation(database, job_id, worker, attempt_id, *, repo=None):
    from card_agent_draft import CONTINUATION, job_binding, read_bounded, retry_reason, validate_checkpoint
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        row = store.require_attempt_lease(db, job_id, worker, attempt_id)
        job = json.loads(row["job_json"])
        if job["job_kind"] not in IMPLEMENTATION_KINDS:
            return None
        event = db.execute("SELECT * FROM events WHERE entity_type='job' AND entity_id=? "
                           "AND event_type IN ('terminal-retry-authorized','candidate-retry-authorized') ORDER BY id DESC LIMIT 1", (job_id,)).fetchone()
        if event is None:
            from card_agent_repair_draft import continuation
            return continuation(db, row, attempt_id)
        if event["event_type"] == "candidate-retry-authorized":
            return candidate_continuation(db, row, attempt_id, event, repo or Path(__file__).resolve().parents[1])
        approval = json.loads(event["payload_json"])
        if job_binding(json.loads(approval["prior_job"]["job_json"])) != job_binding(job):
            raise ValueError("draft retry changed the authorized assignment")
        parent = db.execute("SELECT * FROM attempts WHERE job_id=? AND finished_at IS NOT NULL "
                            "AND finished_at<=? ORDER BY attempt_number DESC LIMIT 1",
                            (job_id, event["created_at"])).fetchone()
        if parent is None:
            return None
        if parent["stage"] not in {"needs_review", "needs_foundation", "refused", "executor-failed",
                                   "agent-failed", "agent-timeout"}:
            raise ValueError("draft retry parent is not a blocked implementation")
        draft_event = db.execute("SELECT payload_json FROM events WHERE entity_type='attempt' AND entity_id=? "
                                 "AND event_type='draft-retained'", (parent["id"],)).fetchone()
        if draft_event is None:
            return None
        prior_issue = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? "
                                "AND event_type='draft-continuation-issued' "
                                "AND json_extract(payload_json,'$.authorization.event_id')=? "
                                "ORDER BY id DESC LIMIT 1", (job_id, event["id"])).fetchone()
        if prior_issue and json.loads(prior_issue[0])["attempt_id"] != attempt_id:
            return None
        draft = json.loads(draft_event[0])
        data = read_bounded(artifact(db, draft["digest"]))
        if hashlib.sha256(data).hexdigest() != draft["digest"] or draft["binding"] != job_binding(job):
            raise ValueError("retained draft no longer matches the approved source")
        validate_checkpoint(json.loads(data), job, parent["id"])
        event_authorization = {"event_id": event["id"], "event_type": "terminal-retry-authorized"}
        # The operator event is the only source. Candidate results/checkpoint
        # notes cannot supply authorization text. Keep legacy issued envelopes
        # byte-stable instead of retrofitting guidance into an active attempt.
        if not prior_issue or "reason" in json.loads(prior_issue[0])["authorization"]:
            reason = approval.get("reason")
            event_authorization["reason"] = retry_reason({"reason": reason.strip() if isinstance(reason, str) else reason})
        authorization = {"contract": CONTINUATION, **job_binding(job),
                         "parent_attempt_id": parent["id"], "attempt_id": attempt_id,
                         "checkpoint_sha256": draft["digest"],
                         "authorization": event_authorization}
        if not prior_issue:
            store.record_event(db, "job", job_id, "draft-continuation-issued", authorization)
        elif json.loads(prior_issue[0]) != authorization:
            raise ValueError("draft continuation authorization changed")
        return {"authorization": authorization, "checkpoint_base64": base64.b64encode(data).decode()}
