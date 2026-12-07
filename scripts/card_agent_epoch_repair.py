"""Replace reviewed epoch candidates without resetting intake or review lineage.

An integration owner or checked supervisor supplies the exact repair job. The normal executor and
independent validator do the work; only verified replacements enter the epoch.
Events retain the original selection, claims, review and replacement manifest.
"""

from contextlib import closing
import importlib.util
import json
from pathlib import Path

import card_agent_contract as contract
import card_agent_store as store
from card_agent_epoch_checkpoint import artifact
from card_agent_review import POLICY, digest, parse_job as review_job, parse_result
from card_agent_waves import requeue_wave
from card_agent_profiles import trusted_role_execution

CONTRACT = "card-epoch-repair-v1"
SCRIPTS = Path(__file__).resolve().parent


class OwnershipHold(ValueError):
    """A checked lane proposal still needs another owner's retained claim."""

    def __init__(self, epoch_id, supervisor_job_id, claim_key, claim_owner, reservation_owner):
        super().__init__(f"repair conflicts with existing ownership: {claim_key}")
        self.epoch_id = epoch_id
        self.details = {"job_id": supervisor_job_id, "claim_key": claim_key,
                        "claim_owner": claim_owner, "reservation_owner": reservation_owner}


def require_lane_epoch(db, epoch_id, lane_id, generation, *, authority=None):
    """Fence explicit lane mutations without changing the legacy entrypoint."""
    if lane_id is None:
        if generation is not None:
            raise ValueError("lane generation requires a lane identity")
        if db.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='lane_epochs'").fetchone():
            from card_agent_lanes import epoch_membership
            if epoch_membership(db, epoch_id):
                raise ValueError("lane epoch requires explicit lane identity and generation")
        return None
    from card_agent_lanes import require_lane
    epoch = db.execute("SELECT base_commit FROM epochs WHERE id=?", (epoch_id,)).fetchone()
    if not epoch:
        raise ValueError("unknown lane epoch")
    return require_lane(db, lane_id, generation, authority,
                        epoch_id=epoch_id, base_commit=epoch["base_commit"])


def require_lane_jobs(db, lane_id, generation, job_ids, *, authority=None, executable=True):
    if lane_id is not None:
        from card_agent_lanes import require_job_lane, require_job_membership
        for job_id in job_ids:
            guard = require_job_lane if executable else require_job_membership
            guard(db, job_id, lane_id, generation, authority)
    elif db.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='lane_jobs'").fetchone():
        from card_agent_lanes import job_membership
        if any(job_membership(db, job_id) for job_id in job_ids):
            raise ValueError("lane job requires explicit lane identity and generation")


def bind_lane_jobs(db, lane_id, generation, job_ids, *, authority=None, role="work"):
    if lane_id is not None:
        from card_agent_lanes import bind_jobs
        bind_jobs(db, lane_id, generation, job_ids, authority, role=role)


def require_quiescent_jobs(db, job_ids):
    """All execution records of the transferring jobs must be terminal."""
    for job_id in set(job_ids):
        if (db.execute("SELECT 1 FROM jobs WHERE id=? AND status IN ('leased','validating')", (job_id,)).fetchone()
                or db.execute("SELECT 1 FROM attempts WHERE job_id=? AND stage IN (?,?,?,?,?)",
                              (job_id, *sorted(store.LIVE_ATTEMPT_STATES))).fetchone()
                or db.execute("SELECT 1 FROM validations v JOIN candidates c ON c.id=v.candidate_id "
                              "WHERE c.job_id=? AND v.status='leased'", (job_id,)).fetchone()
                or db.execute("SELECT 1 FROM refresh_requests WHERE job_id=? AND status='leased'", (job_id,)).fetchone()):
            raise ValueError(f"repair admission requires quiescent source and replacement jobs: {job_id}")


def event(db, epoch_id, kind):
    return db.execute(
        "SELECT id,payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
        "AND event_type=? ORDER BY id DESC LIMIT 1", (epoch_id, kind),
    ).fetchone()


def pending(db, epoch_id):
    admitted = event(db, epoch_id, "epoch-repair-admitted")
    applied = event(db, epoch_id, "epoch-repair-applied")
    if not admitted or applied and admitted["id"] <= applied["id"]:
        return None
    abandoned = event(db, epoch_id, "epoch-repair-abandoned")
    if abandoned:
        from card_agent_lane_retirement import closes_admission
        if closes_admission(db, epoch_id, admitted, abandoned):
            return None
    return admitted


def read_manifest(path):
    value = json.loads(path.read_text())
    if not isinstance(value, dict) or set(value) != {
        "contract", "epoch_id", "failed_build_id", "review_id", "reviewed_by", "reason", "replacements",
    } or value["contract"] != CONTRACT:
        raise ValueError("invalid epoch repair manifest")
    for field in ("epoch_id", "failed_build_id", "review_id", "reviewed_by", "reason"):
        contract.bounded_text(value[field], field, 2000)
    if not isinstance(value["replacements"], list) or not 1 <= len(value["replacements"]) <= 8:
        raise ValueError("repair requires 1–8 existing candidate replacements")
    ids, jobs = set(), set()
    for replacement in value["replacements"]:
        if not isinstance(replacement, dict) or set(replacement) != {"candidate_id", "commit", "job"}:
            raise ValueError("invalid repair replacement")
        job = contract.parse_job(replacement["job"])
        if job.get("execution_profile") != "astra-implement" or job["job_kind"] == "investigation":
            raise ValueError("review repair requires the Astra implementation profile")
        if replacement["candidate_id"] in ids or job["job_id"] in jobs:
            raise ValueError("duplicate repair replacement")
        ids.add(replacement["candidate_id"])
        jobs.add(job["job_id"])
    return value


def reviewed_failure(db, manifest, *, check_budget=True):
    epoch = db.execute("SELECT * FROM epochs WHERE id=?", (manifest["epoch_id"],)).fetchone()
    build = db.execute("SELECT * FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1",
                       (manifest["epoch_id"],)).fetchone()
    if (not epoch or epoch["status"] != "frozen" or not build or build["status"] != "failed"
            or build["id"] != manifest["failed_build_id"]):
        raise ValueError("repair requires the latest failed build of a frozen epoch")
    row = db.execute("SELECT * FROM jobs WHERE id=?", (manifest["review_id"],)).fetchone()
    if not row or row["kind"] != "semantic-review" or row["status"] != "needs_review":
        raise ValueError("repair requires a completed semantic repair review")
    job = review_job(json.loads(row["job_json"]))
    receipt = json.loads(row["result_json"])
    result = parse_result(receipt["result"], job)
    boundary_event = event(db, epoch["id"], "review-boundary-retained")
    if not boundary_event:
        raise ValueError("repair requires the retained reviewed boundary")
    boundary = json.loads(artifact(db, json.loads(boundary_event["payload_json"])["digest"]).read_text())
    selected = [r[0] for r in db.execute(
        "SELECT candidate_id FROM epoch_candidates WHERE epoch_id=? AND disposition='selected' ORDER BY position",
        (epoch["id"],),
    )]
    reviews = db.execute("SELECT COUNT(*) FROM jobs WHERE kind='semantic-review' "
                        "AND json_extract(job_json,'$.lineage_id')=?", (f"epoch-{epoch['id'][:70]}",)).fetchone()[0]
    if (job["lineage_id"] != f"epoch-{epoch['id'][:70]}" or result["decision"] != "repair"
            or receipt.get("policy") != POLICY or receipt.get("job_digest") != digest(job)
            or receipt.get("commit") != boundary["target"] or job["base_ref"] != boundary["target"]
            or receipt.get("tree") != boundary["tree"] or boundary["candidate_ids"] != selected
            or not trusted_role_execution(job["execution_profile"], receipt.get("execution"))):
        raise ValueError("repair review does not match the current frozen boundary")
    if check_budget and reviews >= 2:
        from card_agent_repair_continuation import permits
        if not permits(db, manifest):
            raise ValueError("epoch review budget exhausted; integration owner must intervene")
    return epoch, result


def admit(database, manifest_path, *, authority=None, supervisor_job_id=None, repo=None,
          owner_approval=None, lane_id=None, generation=None):
    manifest = read_manifest(manifest_path)
    with closing(store.connect(database)) as db:
        store.create_schema(db)
        with db:
            db.execute("BEGIN IMMEDIATE")
            store.require_lease_authority(db, authority)
            require_lane_epoch(db, manifest["epoch_id"], lane_id, generation, authority=authority)
            if lane_id is None and (store.live_lease_count(db) or (authority is None and not store.leasing_paused(db))):
                raise ValueError("repair admission requires a paused, quiescent queue")
            if authority is not None and (not supervisor_job_id or (lane_id is None and not db.execute(
                "SELECT 1 FROM canary_runs WHERE id=? AND status='running'", (authority,),
            ).fetchone())):
                raise ValueError("active admission requires a running canary and supervisor proposal")
            previous = pending(db, manifest["epoch_id"])
            replan_ticket = None
            if previous:
                payload = json.loads(previous["payload_json"])
                if payload["manifest_digest"] == store.sha256(manifest_path):
                    if lane_id is not None and payload.get("supervisor", {}).get("job_id") != supervisor_job_id:
                        raise ValueError("lane repair admission belongs to another supervisor proposal")
                    require_lane_jobs(db, lane_id, generation,
                                      [item["job"]["job_id"] for item in manifest["replacements"]],
                                      authority=authority)
                    require_lane_jobs(db, lane_id, generation, [manifest["review_id"]],
                                      authority=authority, executable=False)
                    if supervisor_job_id is not None:
                        require_lane_jobs(db, lane_id, generation, [supervisor_job_id], authority=authority)
                    return {"status": "already-admitted", "epoch_id": manifest["epoch_id"]}
                from card_agent_repair_replan import validate_replacement
                replan_ticket = validate_replacement(db, previous, manifest, supervisor_job_id,
                                                     authority=authority, lane_id=lane_id, generation=generation)
            epoch, review = reviewed_failure(
                db, manifest, check_budget=supervisor_job_id is None
            )
            require_lane_jobs(db, lane_id, generation, [manifest["review_id"]],
                              authority=authority, executable=False)
            supervisor = None
            if supervisor_job_id is not None:
                require_lane_jobs(db, lane_id, generation, [supervisor_job_id], authority=authority)
                from card_agent_supervisor import authorized_manifest
                expected, supervisor = authorized_manifest(db, supervisor_job_id, repo)
                if digest(expected) != digest(manifest):
                    raise ValueError("repair manifest differs from the authorized supervisor proposal")
                if lane_id is not None:
                    require_quiescent_jobs(db, [supervisor_job_id, manifest["review_id"]])
            from card_agent_repair_approval import authorize
            approval = authorize(db, manifest_path, manifest, owner_approval,
                                 active=authority is not None or supervisor_job_id is not None,
                                 supervisor=supervisor)
            if replan_ticket is not None:
                from card_agent_repair_replan import release_replaced
                release_replaced(db, replan_ticket, manifest, supervisor_job_id,
                                 authority=authority, lane_id=lane_id, generation=generation)
            sources, terminal_claims = [], {}
            for item in manifest["replacements"]:
                row = db.execute(
                    "SELECT c.*,j.job_json,j.wave_id FROM candidates c JOIN jobs j ON j.id=c.job_id "
                    "JOIN epoch_candidates e ON e.candidate_id=c.id WHERE e.epoch_id=? "
                    "AND e.disposition='selected' AND c.id=?", (epoch["id"], item["candidate_id"]),
                ).fetchone()
                job = item["job"]
                if not row or row["status"] != "verified" or row["commit_hash"] != item["commit"]:
                    raise ValueError("repair source is not the exact verified selection")
                require_lane_jobs(db, lane_id, generation, [row["job_id"]],
                                  authority=authority, executable=False)
                if lane_id is not None:
                    require_quiescent_jobs(db, [row["job_id"], job["job_id"]])
                original = json.loads(row["job_json"])
                if (job["base_ref"] != epoch["base_commit"] or row["base_commit"] != epoch["base_commit"]
                        or job["set_code"] != original["set_code"]
                        or job["cards"] != original["cards"]):
                    raise ValueError("repair cannot change base, card intake or canonical source")
                if not db.execute("SELECT 1 FROM waves WHERE id=? AND green_base=1 AND base_commit=?",
                                  (row["wave_id"], original["base_ref"])).fetchone():
                    raise ValueError("repair requires the original green wave")
                if original["base_ref"] != epoch["base_commit"] and not db.execute(
                    "SELECT 1 FROM epoch_builds b JOIN epochs e ON e.id=b.epoch_id "
                    "WHERE b.status='accepted' AND e.status='completed' AND b.delivery_commit=? "
                    "AND e.delivery_commit=b.delivery_commit", (epoch["base_commit"],),
                ).fetchone():
                    raise ValueError("refreshed repair requires an accepted green delivery")
                requirements = dict(store.job_requirement_rows(job))
                if not set(dict(store.job_requirement_rows(original))) <= set(requirements):
                    raise ValueError("repair must retain the original ownership and paths")
                if any(not set(original["evidence"][key]) <= set(job["evidence"][key])
                       for key in contract.EVIDENCE_KEYS):
                    raise ValueError("repair cannot drop existing evidence")
                if not set(original["path_grant"]["required"]) <= set(job["path_grant"]["required"]):
                    raise ValueError("repair cannot weaken required paths")
                for key in requirements:
                    claimed = db.execute("SELECT job_id FROM claims WHERE claim_key=?", (key,)).fetchone()
                    reserved = db.execute("SELECT owner FROM owner_reservations WHERE claim_key=?", (key,)).fetchone()
                    foreign = False
                    if claimed and lane_id is not None:
                        from card_agent_lanes import job_membership
                        member = job_membership(db, claimed[0])
                        foreign = not member or (member["lane_id"], member["generation"]) != (lane_id, generation)
                    if claimed and claimed[0] != row["job_id"] and approval and not foreign:
                        from card_agent_repair_approval import terminal_claim
                        retired = terminal_claim(db, key, claimed[0])
                        if retired is None and supervisor and supervisor.get("delegation_policy"):
                            from card_agent_repair_handoff import unstarted_claim
                            retired = unstarted_claim(db, key, claimed[0])
                        if retired is not None:
                            require_lane_jobs(db, lane_id, generation, [claimed[0]],
                                              authority=authority, executable=False)
                            if lane_id is not None:
                                require_quiescent_jobs(db, [claimed[0]])
                            terminal_claims[key] = retired
                            claimed = None
                    if (claimed and claimed[0] != row["job_id"]) or (reserved and reserved[0] != job["job_id"]):
                        if lane_id is not None:
                            raise OwnershipHold(epoch["id"], supervisor_job_id, key,
                                                claimed[0] if claimed else None, reserved[0] if reserved else None)
                        raise ValueError(f"repair conflicts with existing ownership: {key}")
                sources.append(dict(row))
            grants = {p for i in manifest["replacements"] for p in i["job"]["path_grant"]["exact"]}
            routed = {item["finding_digest"] for item in (approval or {}).get("workflow_evidence", [])}
            blockers = {f["owner"] for f in review["findings"]
                        if f["severity"] == "blocking" and digest(f) not in routed}
            if not any(f["severity"] == "blocking" for f in review["findings"]) or not blockers <= grants:
                raise ValueError("repair grants must cover every blocking review owner")
            spec = importlib.util.spec_from_file_location("epoch_repair_coordinator", SCRIPTS / "card_agent_coordinator.py")
            coordinator = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(coordinator)
            manifest_digest = store.register_artifact(db, manifest_path, "application/json")
            if approval is not None:
                store.record_event(db, "epoch", epoch["id"], "epoch-repair-owner-authorized", approval)
            from card_agent_repair_handoff import defer
            defer(db, terminal_claims, manifest_digest, epoch["id"])
            for key, prior in terminal_claims.items():
                db.execute("DELETE FROM claims WHERE claim_key=? AND job_id=?", (key, prior["job_id"]))
                store.record_event(db, "job", prior["job_id"], "terminal-claim-handed-to-repair", {
                    **prior, "manifest_digest": manifest_digest,
                })
            for source, item in zip(sources, manifest["replacements"]):
                claims = [dict(r) for r in db.execute("SELECT * FROM claims WHERE job_id=?", (source["job_id"],))]
                db.execute("DELETE FROM claims WHERE job_id=?", (source["job_id"],))
                wave_id = (source["wave_id"] if source["base_commit"] == json.loads(source["job_json"])["base_ref"]
                           else requeue_wave(db, source["job_id"], epoch["base_commit"]))
                coordinator.insert_job(db, wave_id, item["job"])
                bind_lane_jobs(db, lane_id, generation, [item["job"]["job_id"]], authority=authority)
                if lane_id is not None:
                    from card_agent_lanes import require_dependencies
                    require_dependencies(db, lane_id, generation, item["job"])
                store.record_event(db, "job", source["job_id"], "repair-ownership-transferred", {
                    "manifest_digest": manifest_digest, "replacement": item["job"]["job_id"], "claims": claims,
                    "source_wave_id": source["wave_id"], "repair_wave_id": wave_id,
                    "candidate_id": source["id"], "base_commit": epoch["base_commit"],
                })
            store.record_event(db, "epoch", epoch["id"], "epoch-repair-admitted", {
                "manifest_digest": manifest_digest, "review_id": manifest["review_id"],
                "failed_build_id": manifest["failed_build_id"],
                **({"supervisor": supervisor} if supervisor else {}),
                **({"owner_approval": approval} if approval else {}),
                **({"lane_id": lane_id, "lane_generation": generation} if lane_id is not None else {}),
            })
    return {"status": "admitted", "epoch_id": manifest["epoch_id"],
            "jobs": [i["job"]["job_id"] for i in manifest["replacements"]]}


def complete(database, epoch_id, *, authority=None, lane_id=None, generation=None):
    """Poll-safe: leave failures intact; atomically select only verified repairs."""
    with closing(store.connect(database)) as db:
        store.create_schema(db)
        with db:
            db.execute("BEGIN IMMEDIATE")
            store.require_lease_authority(db, authority)
            require_lane_epoch(db, epoch_id, lane_id, generation, authority=authority)
            admitted = pending(db, epoch_id)
            if not admitted:
                return {"status": "no-pending-repair", "epoch_id": epoch_id}
            payload = json.loads(admitted["payload_json"])
            manifest = read_manifest(artifact(db, payload["manifest_digest"]))
            from card_agent_repair_approval import require_retained
            require_retained(db, manifest, payload)
            reviewed_failure(db, manifest, check_budget="supervisor" not in payload)
            require_lane_jobs(db, lane_id, generation, [manifest["review_id"]],
                              authority=authority, executable=False)
            replacements = []
            for item in manifest["replacements"]:
                require_lane_jobs(db, lane_id, generation, [item["job"]["job_id"]], authority=authority)
                job = db.execute("SELECT * FROM jobs WHERE id=?", (item["job"]["job_id"],)).fetchone()
                if job["status"] != "verified-candidate":
                    return {"status": "waiting" if job["status"] in {"queued", "leased", "candidate-unverified", "validating"}
                            else "blocked", "job_id": job["id"], "job_status": job["status"]}
                if lane_id is not None:
                    source = db.execute("SELECT job_id FROM candidates WHERE id=?", (item["candidate_id"],)).fetchone()
                    require_lane_jobs(db, lane_id, generation, [source["job_id"]],
                                      authority=authority, executable=False)
                    require_quiescent_jobs(db, [source["job_id"], job["id"]])
                from card_agent_candidate_scope import require_repair_assignment
                require_repair_assignment(db, item["job"], json.loads(job["job_json"]), epoch_id, payload["manifest_digest"])
                candidate = db.execute("SELECT * FROM candidates WHERE job_id=? ORDER BY generation DESC LIMIT 1",
                                       (job["id"],)).fetchone()
                if (not candidate or candidate["status"] != "verified"
                        or candidate["base_commit"] != item["job"]["base_ref"]
                        or candidate["commit_hash"] == item["commit"]):
                    raise ValueError("repair requires a changed, independently verified candidate")
                artifact(db, candidate["bundle_digest"])
                verification = json.loads(job["verification_json"])
                if (verification.get("status") != "passed" or verification.get("candidate_commit") != candidate["commit_hash"]
                        or verification.get("bundle_sha256") != candidate["bundle_digest"]):
                    raise ValueError("repair validation does not match the candidate")
                replacements.append((item, candidate))
            changes = []
            for item, candidate in replacements:
                old = db.execute("SELECT position FROM epoch_candidates WHERE epoch_id=? AND candidate_id=? "
                                 "AND disposition='selected'", (epoch_id, item["candidate_id"])).fetchone()
                if not old:
                    raise ValueError("repair source selection changed")
                historic_position = db.execute("SELECT MIN(position)-1 FROM epoch_candidates WHERE epoch_id=?", (epoch_id,)).fetchone()[0]
                db.execute("UPDATE epoch_candidates SET disposition='superseded',position=? WHERE epoch_id=? AND candidate_id=?",
                           (min(-1, historic_position), epoch_id, item["candidate_id"]))
                db.execute("INSERT INTO epoch_candidates(epoch_id,candidate_id,position,disposition) VALUES(?,?,?,'selected')",
                           (epoch_id, candidate["id"], old[0]))
                db.execute("UPDATE jobs SET status='superseded',updated_at=? WHERE id=(SELECT job_id FROM candidates WHERE id=?)",
                           (store.now(), item["candidate_id"]))
                db.execute("UPDATE candidates SET status='superseded',updated_at=? WHERE id=?", (store.now(), item["candidate_id"]))
                # A repair is the same intake, not another two-epoch lifetime.
                old_life = db.execute("SELECT * FROM candidate_lifecycle WHERE candidate_id=?",
                                      (item["candidate_id"],)).fetchone()
                if old_life:
                    db.execute("UPDATE candidate_lifecycle SET origin_candidate_id=?,created_epoch=?,"
                               "expires_after_epoch=?,refresh_generation=? WHERE candidate_id=?",
                               (old_life["origin_candidate_id"], old_life["created_epoch"],
                                old_life["expires_after_epoch"], old_life["refresh_generation"], candidate["id"]))
                    db.execute("UPDATE candidates SET superseded_by=? WHERE id=?",
                               (candidate["id"], item["candidate_id"]))
                changes.append({"old": item["candidate_id"], "new": candidate["id"]})
            store.record_event(db, "epoch", epoch_id, "epoch-repair-applied", {**payload, "replacements": changes})
    return {"status": "applied", "epoch_id": epoch_id, "replacements": changes}


def can_resume(db, epoch_id, failed_build_id):
    applied = event(db, epoch_id, "epoch-repair-applied")
    if pending(db, epoch_id) or not applied:
        return False
    payload = json.loads(applied["payload_json"])
    artifact(db, payload["manifest_digest"])
    return payload["failed_build_id"] == failed_build_id


def finish_pending(database, base, workflows, validate, *, authority=None, timeout=7200, poll=5,
                   implementation=None):
    """The canary keeps authority while its local Astra peer repairs the batch."""
    import time
    from contextlib import nullcontext
    with closing(store.connect(database)) as db:
        epochs = [dict(r) for r in db.execute("SELECT * FROM epochs WHERE status='frozen'")]
        active = [e for e in epochs if pending(db, e["id"])]
    if not active:
        return
    if (len(active) != 1 or active[0]["base_commit"] != base
            or json.loads(active[0]["workflow_versions_json"]) != workflows):
        raise ValueError("pending repair belongs to another frozen base/workflow")
    deadline = time.monotonic() + timeout
    with implementation(active[0]["id"]) if implementation else nullcontext() as pump:
        while True:
            result = complete(database, active[0]["id"], authority=authority)
            if result["status"] in {"applied", "no-pending-repair"}:
                if pump:
                    pump.drain(deadline)
                    if pump.has_candidates():
                        validate()
                return
            if result["status"] == "blocked":
                finish_blocked(database, active[0]["id"], result, validate, pump,
                               deadline, authority, poll)
                break
            if time.monotonic() >= deadline:
                raise ValueError("epoch repair wait timed out; retained job needs inspection")
            if pump:
                pump.tick()
            if result["job_status"] == "candidate-unverified" or pump and pump.has_candidates():
                validate()
            else:
                time.sleep(poll)
    # Close both old dispatch scopes before opening a replacement phase.
    return finish_pending(database, base, workflows, validate, authority=authority,
                          timeout=max(0, deadline - time.monotonic()), poll=poll,
                          implementation=implementation)


def finish_blocked(database, epoch_id, result, validate, pump, deadline, authority, poll):
    """A semantic refusal joins independent work; it must not kill its editors."""
    import time
    from pathlib import Path
    from card_agent_repair_replan import propose, apply
    proposal, failure = None, None
    try:
        if authority is not None:
            with closing(store.connect(database)) as db:
                run = db.execute("SELECT config_json FROM canary_runs WHERE id=?", (authority,)).fetchone()
                config = json.loads(run[0]) if run else {}
            if config.get("rolling_publication"):
                # The original driver config predates a state-dir field. Its
                # immutable pending manifest already resides in owned state.
                with closing(store.connect(database)) as db:
                    payload = json.loads(pending(db, epoch_id)["payload_json"])
                    directory = artifact(db, payload["manifest_digest"]).parent / "replans"
                proposal = propose(database, epoch_id, directory, SCRIPTS.parent,
                                   authority=authority, timeout=max(0, deadline - time.monotonic()),
                                   poll_interval=poll, progress=pump.tick if pump else None)
    except (ValueError, OSError) as error:
        failure = error
    finally:
        # Keep leases valid until the owned child processes deliver their
        # candidates. Infrastructure failures still use ordinary pool cleanup.
        if pump:
            pump.drain(deadline)
            if pump.has_candidates():
                validate()
    if failure:
        raise ValueError(f"epoch repair requires owner action after joined editors: {failure}") from failure
    if proposal is None or proposal["status"] != "ready":
        raise ValueError(f"epoch repair requires owner action: {proposal or result}")
    apply(database, epoch_id, proposal["job_id"], Path(proposal["manifest_path"]),
          SCRIPTS.parent, authority=authority)
