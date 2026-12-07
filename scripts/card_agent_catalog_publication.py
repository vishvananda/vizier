"""Artifact-first catalog acceptance through the one trusted main publisher.

No epoch, candidate, lane generation or card budget is created here. Preparation
executes exact required tests; the ordinary read-only Astra listener reviews the
retained tree. Acceptance requires its complete production gate. Only durable
publication adds an ancestry edge and advances the parent's accepted main.
"""

from contextlib import closing
import json
from pathlib import Path
import subprocess

import card_agent_baseline as baseline
import card_agent_catalog_checks as checks
import card_agent_catalog_proof as proof
import card_agent_evidence as evidence
import card_agent_lanes as lanes
import card_agent_publish as publisher
import card_agent_reports as reports
import card_agent_resources as resources
import card_agent_review as review
import card_agent_semantic_gate as semantic
import card_agent_store as store
from card_agent_epoch_checkpoint import artifact
from card_agent_profiles import trusted_runtime_execution
from card_agent_paths import ROOT

def _advertise(repo, executor, directory, subject, job):
    """Use the bridge's frozen checkout, not an arbitrary author's clone."""
    config = json.loads(subject["parent"]["config_json"])
    if (publisher.git(executor, "rev-parse", "HEAD") != config.get("workflow_commit")
            or publisher.git(executor, "status", "--porcelain", "--untracked-files=no")):
        raise ValueError("catalog review transport needs the clean pinned workflow executor")
    target = subject["patch"]["target"]
    present = subprocess.run(("git", "cat-file", "-e", target + "^{commit}"), cwd=executor,
                             env=publisher.environment(), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)
    if present.returncode:
        directory.mkdir(parents=True, exist_ok=True)
        bundle = directory / (review.digest(subject) + ".review.bundle")
        if bundle.is_symlink():
            raise ValueError("catalog review transport bundle cannot be a symlink")
        if not bundle.exists():
            publisher.git(repo, "bundle", "create", str(bundle.resolve()), "HEAD", "^" + subject["patch"]["base"])
        if bundle.is_symlink() or publisher.git(repo, "bundle", "list-heads", str(bundle)).splitlines() != [target + " HEAD"]:
            raise ValueError("catalog review transport bundle differs from its exact target")
        publisher.git(executor, "bundle", "verify", str(bundle.resolve()))
        publisher.git(executor, "-c", "core.hooksPath=/dev/null", "fetch", "--no-tags", "--no-write-fetch-head",
                      "--recurse-submodules=no", str(bundle.resolve()), target)
    if publisher.exact_commit(executor, target) != subject["patch"]["tree"]:
        raise ValueError("catalog executor received a different review tree")
    ref = "refs/card-agent/reviews/" + job["job_id"]
    previous = subprocess.run(("git", "rev-parse", "--verify", ref), cwd=executor, env=publisher.environment(),
                              text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=60)
    expected = previous.stdout.strip() if previous.returncode == 0 else "0" * 40
    if expected not in {target, "0" * 40}:
        raise ValueError("catalog retained review ref changed its target")
    publisher.git(executor, "update-ref", ref, target, expected)

def _event(db, identity, kind):
    row = db.execute("SELECT payload_json FROM events WHERE entity_type=? AND entity_id=? AND event_type=? "
                     "ORDER BY id DESC LIMIT 1", (proof.ENTITY, identity, kind)).fetchone()
    return json.loads(row[0]) if row else None


def _existing_subject(db, subject):
    """Execution output/cache location cannot renew a boundary's model budget."""
    def boundary(value):
        result = {key: item for key, item in value.items() if key != "checks"}
        if "characterization" in result["patch"]:
            import card_agent_catalog_characterization as characterization
            result["patch"] = {**result["patch"], "characterization":
                               characterization.identity(result["patch"]["characterization"])}
        return result
    wanted = boundary(subject)
    matches = []
    for row in db.execute("SELECT entity_id FROM events WHERE entity_type=? AND event_type=? ORDER BY id",
                          (proof.ENTITY, proof.ENQUEUED)):
        saved, _ = retained(db, row[0], include_settled=True)
        if boundary(saved) == wanted:
            matches.append(saved)
    if len(matches) > 1:
        raise ValueError("catalog boundary has ambiguous retained review histories")
    return matches[0] if matches else None


def _retain(directory, value):
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / (review.digest(value) + ".json")
    try:
        publisher.retain(path, review.canonical_bytes(value))
    except FileExistsError:
        if path.is_symlink() or path.read_bytes() != review.canonical_bytes(value):
            raise ValueError("retained catalog artifact changed") from None
    return path


def _parent(db, subject, *, historical=False):
    saved = lanes._parent(db, subject["authority"], include_paused=historical)
    if (saved["initial_base"] != subject["parent"]["initial_base"]
            or saved["config_json"] != subject["parent"]["config_json"]
            or not historical and saved["current_base"] != subject["patch"]["base"]):
        raise ValueError("catalog parent authority, workflow or accepted predecessor changed")
    predecessor = subject["predecessor"]
    build = db.execute("SELECT b.epoch_id,b.delivery_commit,b.status,e.status AS epoch_status FROM epoch_builds b "
                       "JOIN epochs e ON e.id=b.epoch_id WHERE b.id=?", (predecessor["build_id"],)).fetchone()
    event = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch-build' AND entity_id=? "
                       "AND event_type='publication-completed' ORDER BY id DESC LIMIT 1", (predecessor["build_id"],)).fetchone()
    if (not build or (build["epoch_id"], build["delivery_commit"], build["status"], build["epoch_status"]) !=
            (predecessor["epoch_id"], predecessor["delivery_commit"], "accepted", "completed")
            or not event or json.loads(event[0]) != {"digest": predecessor["receipt_digest"],
                                                   "binding_digest": predecessor["binding_digest"]}):
        raise ValueError("catalog predecessor publication changed at its admission boundary")
    return saved


def _owners(db, patch, owner, *, required=False):
    epoch = db.execute("SELECT COALESCE(MAX(epoch_number),0) FROM epochs").fetchone()[0]
    for path in patch["files"]:
        key = "path:" + path
        if db.execute("SELECT 1 FROM claims WHERE claim_key=?", (key,)).fetchone():
            raise ValueError("catalog path has an active implementation owner: " + path)
        saved = db.execute("SELECT owner FROM owner_reservations WHERE claim_key=? "
                           "AND (expires_epoch IS NULL OR expires_epoch>=?)", (key, epoch)).fetchone()
        if saved and saved[0] != owner:
            raise ValueError("catalog path has a foreign reservation: " + path)
        if required and not saved:
            raise ValueError("catalog lost its exact reserved owner: " + path)


def _predecessor(db, database, build_id, repo):
    build = db.execute("SELECT epoch_id,delivery_commit,status FROM epoch_builds WHERE id=?", (build_id,)).fetchone()
    event = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch-build' AND entity_id=? "
                       "AND event_type='publication-completed' ORDER BY id DESC LIMIT 1", (build_id,)).fetchone()
    if not build or not event:
        raise ValueError("catalog requires an actually published predecessor")
    digest = json.loads(event[0])["digest"]
    receipt = publisher.require_completed_receipt(db, database, build["epoch_id"], build["delivery_commit"], digest, repo)
    if not db.execute("SELECT 1 FROM epochs WHERE id=? AND status='completed'", (build["epoch_id"],)).fetchone():
        raise ValueError("catalog predecessor has not completed publication")
    return {"build_id": build_id, "epoch_id": build["epoch_id"], "receipt_digest": digest,
            "delivery_commit": build["delivery_commit"], "binding_digest": publisher.digest(receipt["binding"])}


def prepare(database, repo, target, sets, snapshot, predecessor_build_id, authority, directory, *, approved_by, reason,
            executor_repo=None, prerequisite=None, characterization=None):
    """Check an authored exact tree and retain one ordinary semantic review."""
    database, repo, directory = Path(database), Path(repo), Path(directory)
    for value in (approved_by, reason):
        if not isinstance(value, str) or not 1 <= len(value.strip()) <= 2000:
            raise ValueError("catalog requires a named approval and bounded reason")
    with closing(store.connect(database)) as db:
        parent = lanes._parent(db, authority)
        predecessor = _predecessor(db, database, predecessor_build_id, repo)
        base = predecessor["delivery_commit"]
        if parent["current_base"] != base:
            raise ValueError("catalog predecessor is not the current accepted main")
        patch = proof.patch(repo, base, target, sets, extra=prerequisite, characterization=characterization)
        inputs, _, _ = proof.sources.catalog_pool(repo, target, snapshot, sets)
        source = {key: value for key, value in inputs.items() if key != "catalogs"}
        source["catalogs"] = {code: {**{key: value for key, value in catalog.items() if key != "cards"},
                                     "cards_digest": review.digest(catalog["cards"])}
                              for code, catalog in inputs["catalogs"].items()}
        subject = {"contract": proof.CONTRACT, "database": str(database.resolve()), "authority": authority,
            "parent": {key: parent[key] for key in ("id", "initial_base", "config_json")},
            "predecessor": predecessor, "patch": patch, "sources": source,
            "approval": {"approved_by": approved_by, "reason": reason}}
        subject = _existing_subject(db, subject) or subject
        identity = review.digest(subject)
        job = proof.review_job(subject)
        old = _event(db, identity, proof.ENQUEUED)
        if _event(db, identity, proof.SETTLED):
            raise ValueError("catalog proposal is settled; retained history cannot be retried")
        _owners(db, patch, job["job_id"])
        wave = db.execute("SELECT j.wave_id FROM epoch_candidates ec JOIN candidates c ON c.id=ec.candidate_id "
                          "JOIN jobs j ON j.id=c.job_id WHERE ec.epoch_id=? ORDER BY ec.position LIMIT 1",
                          (predecessor["epoch_id"],)).fetchone()[0]
    if not old:
        subject["checks"] = checks.capture(repo, directory / "checks", subject)
        with closing(store.connect(database)) as db:
            subject = _existing_subject(db, subject) or subject
            identity = review.digest(subject)
            job = proof.review_job(subject)
            if _event(db, identity, proof.SETTLED):
                raise ValueError("catalog proposal is settled; retained history cannot be retried")
            old = _event(db, identity, proof.ENQUEUED)
            _parent(db, subject)
            _owners(db, patch, job["job_id"])
    if not old:
        if publisher.git(repo, "rev-parse", "HEAD") != target or publisher.git(repo, "status", "--porcelain", "--untracked-files=no"):
            raise ValueError("catalog exact checkout changed during required checks")
        _advertise(repo, Path(executor_repo or ROOT), directory, subject, job)
        subject_path = _retain(directory, subject)
        characterization_artifacts = []
        if characterization is not None:
            import card_agent_catalog_characterization as catalog_characterization
            checked = catalog_characterization.check(repo, base, target, characterization)
            if checked["binding"] != subject["patch"]["characterization"]:
                raise ValueError("catalog characterization changed during preparation")
            characterization_artifacts = checked["artifacts"]
        with closing(store.connect(database)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            raced = _existing_subject(db, subject)
            if raced is not None and review.digest(raced) != identity:
                raise ValueError("catalog boundary was retained concurrently; reuse its exact review")
            if _event(db, identity, proof.SETTLED):
                raise ValueError("catalog proposal is settled; retained history cannot be retried")
            _parent(db, subject)
            _owners(db, patch, job["job_id"])
            previous = _event(db, identity, proof.ENQUEUED)
            if previous is None:
                reports.register(db, characterization_artifacts)
                digest = store.register_artifact(db, subject_path, "application/json")
                stamp = store.now()
                for path in patch["files"]:
                    key = "path:" + path
                    expired = db.execute("SELECT * FROM owner_reservations WHERE claim_key=? AND expires_epoch IS NOT NULL "
                        "AND expires_epoch<(SELECT COALESCE(MAX(epoch_number),0) FROM epochs)", (key,)).fetchone()
                    if expired:
                        db.execute("DELETE FROM owner_reservations WHERE claim_key=? AND owner=? AND expires_epoch=?",
                                   (key, expired["owner"], expired["expires_epoch"]))
                        store.record_event(db, proof.ENTITY, identity, "catalog-expired-reservation-replaced",
                                           {"previous": dict(expired), "owner": job["job_id"]})
                    db.execute("INSERT OR IGNORE INTO owner_reservations(claim_key,owner,reason,expires_epoch,created_at,updated_at) "
                               "VALUES(?,?,?,NULL,?,?)", ("path:" + path, job["job_id"], proof.CONTRACT, stamp, stamp))
                store.record_event(db, proof.ENTITY, identity, proof.ENQUEUED,
                    {"subject_digest": digest, "job_id": job["job_id"], "job_digest": review.digest(job),
                     "required_tests": {"commit": target, "tree": patch["tree"], "tests": patch["required_tests"], "status": "passed"}})
    # The receipt/reservations precede visibility to workers. Retrying this
    # interrupted enqueue reuses the exact same job, not another model attempt.
    if old:
        with closing(store.connect(database)) as db:
            _owners(db, patch, job["job_id"])
        _advertise(repo, Path(executor_repo or ROOT), directory, subject, job)
    semantic.enqueue(database, wave, job)
    return {"catalog_id": identity, "job": job, "subject": subject}


def retained(db, identity, *, include_settled=False):
    if not include_settled and _event(db, identity, proof.SETTLED):
        raise ValueError("catalog proposal is settled; retained history cannot be retried")
    event = _event(db, identity, proof.ENQUEUED)
    if not event:
        raise ValueError("unknown retained catalog review")
    subject = publisher.read_json(artifact(db, event["subject_digest"]))
    if subject.get("contract") != proof.CONTRACT or review.digest(subject) != identity or event["subject_digest"] != identity:
        raise ValueError("catalog retained subject differs from its registered receipt")
    if subject["database"] != str(Path(db.execute("PRAGMA database_list").fetchone()[2]).resolve()):
        raise ValueError("catalog belongs to another database")
    job = proof.review_job(subject)
    patch = subject["patch"]
    if event != {"subject_digest": identity, "job_id": job["job_id"], "job_digest": review.digest(job),
            "required_tests": {"commit": patch["target"], "tree": patch["tree"], "tests": patch["required_tests"], "status": "passed"}}:
        raise ValueError("catalog review or exact required-test receipt changed")
    return subject, job


def review_context(db, row, authority, *, historical=False):
    event = db.execute("SELECT entity_id FROM events WHERE entity_type=? AND event_type=? "
                       "AND json_extract(payload_json,'$.job_id')=?", (proof.ENTITY, proof.ENQUEUED, row["id"])).fetchall()
    if len(event) != 1:
        raise ValueError("catalog review needs its exact parent subject receipt")
    subject, job = retained(db, event[0][0])
    if authority != subject["authority"] or json.loads(row["job_json"]) != job or lanes.job_membership(db, row["id"]):
        raise ValueError("catalog review changed authority, task or independent membership")
    _parent(db, subject, historical=historical)
    if not historical:
        status = db.execute("SELECT status FROM jobs WHERE id=?", (row["id"],)).fetchone()
        if status and status[0] == "queued" and db.execute("SELECT 1 FROM attempts WHERE job_id=?", (row["id"],)).fetchone():
            raise ValueError("catalog review has already spent its model attempt")
    return {"id": event[0][0], "authority": authority, "base_commit": job["base_ref"], "catalog": proof.CONTRACT}


def require_enqueue(db, job):
    """Fence the existing bridge's insert against concurrent settlement."""
    authority = db.execute("SELECT lease_authority FROM queue_control WHERE singleton=1").fetchone()[0]
    context = review_context(db, {"id": job["job_id"], "job_json": store.canonical_json(job)}, authority)
    subject, _ = retained(db, context["id"])
    _owners(db, subject["patch"], job["job_id"], required=True)


def _review(db, subject, job):
    row = db.execute("SELECT * FROM jobs WHERE id=?", (job["job_id"],)).fetchone()
    if not row or row["status"] != "reviewed" or json.loads(row["job_json"]) != job:
        raise ValueError("catalog requires its completed exact-tree Astra review")
    receipt = json.loads(row["result_json"])
    semantic.gate(job, receipt, subject["patch"]["target"], subject["patch"]["tree"])
    attempts = db.execute("SELECT * FROM attempts WHERE job_id=?", (job["job_id"],)).fetchall()
    if (len(attempts) != 1 or attempts[0]["stage"] != "investigated" or not attempts[0]["finished_at"]
            or attempts[0]["base_commit"] != job["base_ref"]):
        raise ValueError("catalog requires its single terminal read-only model execution")
    execution = json.loads(attempts[0]["state_json"])
    if not trusted_runtime_execution(job["execution_profile"], execution):
        raise ValueError("catalog attempt used an invalid runtime binding")
    finished = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? "
                          "AND event_type='semantic-review-finished' ORDER BY id DESC LIMIT 1", (job["job_id"],)).fetchone()
    digest = json.loads(finished[0]).get("artifact_digest") if finished else None
    if not digest or publisher.read_json(artifact(db, digest)) != receipt:
        raise ValueError("catalog Astra review lacks its authentic retained completion")
    return {"job_id": job["job_id"], "receipt_digest": digest, "result_digest": review.digest(receipt)}


def _checked_patch(db, repo, patch):
    record = None
    if "characterization" in patch:
        import card_agent_catalog_characterization as characterization
        record = characterization.restore(db, patch["characterization"])
    return proof.patch(repo, patch["base"], patch["target"], patch["sets"],
                       extra=patch.get("prerequisite"), characterization=record)


def accept(database, identity, repo, gate_path, bundle_path, directory):
    """Accept evidence only; no main/pins/card inventories change before push."""
    database, repo = Path(database), Path(repo)
    with closing(store.connect(database)) as db:
        subject, job = retained(db, identity)
        _parent(db, subject)
        _owners(db, subject["patch"], job["job_id"], required=True)
        approval = _review(db, subject, job)
        patch = subject["patch"]
        if _checked_patch(db, repo, patch) != patch:
            raise ValueError("catalog exact authored patch changed")
        if _predecessor(db, database, subject["predecessor"]["build_id"], repo) != subject["predecessor"]:
            raise ValueError("catalog accepted predecessor proof changed")
    gate = baseline.gate_proof(repo, patch["target"], Path(gate_path))
    if gate["tested_commit"] != patch["target"]:
        raise ValueError("catalog production gate must test the exact commit")
    bundle_path = Path(bundle_path)
    if publisher.git(repo, "bundle", "list-heads", str(bundle_path)).splitlines() != [patch["target"] + " HEAD"]:
        raise ValueError("catalog bundle must name its exact target only")
    publisher.git(repo, "bundle", "verify", str(bundle_path))
    value = {"contract": proof.CONTRACT, "catalog_id": identity, "subject_digest": identity,
             "review": approval, "gate": reports.describe(Path(gate_path)), "bundle": reports.describe(bundle_path)}
    accepted_path = _retain(Path(directory), value)
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        if retained(db, identity) != (subject, job) or _review(db, subject, job) != approval:
            raise ValueError("catalog review changed during acceptance")
        _parent(db, subject)
        _owners(db, patch, job["job_id"], required=True)
        reports.register(db, [value["gate"], value["bundle"]])
        checksum = store.register_artifact(db, accepted_path, "application/json")
        old = _event(db, identity, proof.ACCEPTED)
        if old and old != {"digest": checksum}:
            raise ValueError("catalog already has a different acceptance")
        if not old:
            store.record_event(db, proof.ENTITY, identity, proof.ACCEPTED, {"digest": checksum})
    return value


def accepted_proof(database, identity, repo):
    with closing(store.connect(database)) as db:
        subject, job = retained(db, identity)
        event = _event(db, identity, proof.ACCEPTED)
        if not event:
            raise ValueError("catalog has no accepted gate and review")
        accepted = publisher.read_json(artifact(db, event["digest"]))
        patch = subject["patch"]
        bundle = publisher.describe_registered(db, accepted["bundle"])
        if publisher.git(repo, "bundle", "list-heads", str(bundle)).splitlines() != [patch["target"] + " HEAD"]:
            raise ValueError("catalog accepted bundle changed")
        if _predecessor(db, Path(database), subject["predecessor"]["build_id"], repo) != subject["predecessor"]:
            raise ValueError("catalog accepted predecessor changed")
        publisher.git(repo, "bundle", "verify", str(bundle))
        present = subprocess.run(("git", "cat-file", "-e", patch["target"] + "^{commit}"), cwd=repo,
                                 env=publisher.environment(), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)
        if present.returncode:
            publisher.git(repo, "-c", "core.hooksPath=/dev/null", "fetch", "--no-tags", "--no-write-fetch-head",
                          "--recurse-submodules=no", str(bundle), patch["target"])
        if (accepted.get("contract") != proof.CONTRACT or accepted.get("catalog_id") != identity
                or accepted.get("subject_digest") != identity or _review(db, subject, job) != accepted["review"]
                or _checked_patch(db, repo, patch) != patch):
            raise ValueError("catalog accepted proof changed")
        gate_path = publisher.describe_registered(db, accepted["gate"])
        gate = baseline.gate_proof(repo, patch["target"], gate_path)
        if gate["tested_commit"] != patch["target"]:
            raise ValueError("catalog accepted gate changed its exact tree")
        return {"contract": proof.CONTRACT, "catalog_id": identity, "authority": subject["authority"],
            "delivery_commit": patch["target"], "delivery_tree": patch["tree"], "publication_base": patch["base"],
            "acceptance_digest": event["digest"], "gate_digest": gate["sha256"], "bundle_digest": accepted["bundle"]["sha256"]}


def publish(database, identity, repo, ledger, *, remote="origin"):
    database, repo = Path(database), Path(repo)
    checked = accepted_proof(database, identity, repo)
    base = checked["publication_base"]
    def bind():
        current = accepted_proof(database, identity, repo)
        url = publisher.remote_url(repo, remote, publisher.BRANCH)
        import hashlib
        return {"database": str(database.resolve()), "remote": remote, "remote_url_sha256": hashlib.sha256(url.encode()).hexdigest(),
                "branch": publisher.BRANCH, "expected_main": base, "proof": current}, url
    def guard(remote_digest=None):
        import card_agent_lane_publication_turn as turn
        if remote_digest is not None:
            # This guard is under the shared Git/ledger lock. Do not yield a
            # terminal lane across an unresolved external Git effect.
            with closing(store.connect(database)) as db:
                pending_turn = turn.active(db) if _event(db, identity, proof.PUBLISHED) is None else None
            if pending_turn:
                publisher.require_resolved_intents(Path(ledger).absolute(), remote_digest)
                turn.settle_failure(database)
        with closing(store.connect(database)) as db:
            subject, job = retained(db, identity)
            done = _event(db, identity, proof.PUBLISHED)
            _parent(db, subject, historical=bool(done))
            if not done:
                _owners(db, subject["patch"], job["job_id"], required=True)
                if remote_digest is not None:
                    turn.require_owner(db)
                if db.execute("SELECT 1 FROM lane_publications WHERE status='leased' AND lease_expires_at>?", (store.now(),)).fetchone():
                    raise ValueError("catalog waits for the current lane publisher")
    def finish(db, receipt, checksum):
        subject, job = retained(db, identity)
        old = _event(db, identity, proof.PUBLISHED)
        edge = {"authority": subject["authority"], "base_commit": base, "delivery_commit": checked["delivery_commit"],
                "receipt_digest": checksum, "acceptance_digest": checked["acceptance_digest"]}
        if old:
            if old != edge:
                raise ValueError("catalog published edge changed")
            return
        _parent(db, subject)
        if receipt.get("observed_main") != checked["delivery_commit"] or receipt["binding"]["proof"] != checked:
            raise ValueError("catalog completion differs from its exact publication")
        for path in subject["patch"]["files"]:
            db.execute("DELETE FROM owner_reservations WHERE claim_key=? AND owner=?",
                       ("path:" + path, job["job_id"]))
        db.execute("UPDATE canary_runs SET current_base=?,updated_at=? WHERE id=? AND current_base=?",
                   (checked["delivery_commit"], store.now(), subject["authority"], base))
        store.record_event(db, proof.ENTITY, identity, proof.PUBLISHED, edge)
    return publisher._publish(repo, Path(ledger), base, bind, guard,
        lambda path, kind: publisher.record(database, identity, path, kind, entity_type=proof.ENTITY,
                                            completed=finish if kind == "publication-completed" else None))


def published_edges(db):
    """No Git/source scan: retained intent, acceptance and receipt must agree."""
    edges = []
    for row in db.execute("SELECT entity_id,payload_json FROM events WHERE entity_type=? AND event_type=? ORDER BY id",
                          (proof.ENTITY, proof.PUBLISHED)):
        identity, edge = row[0], json.loads(row[1])
        done = _event(db, identity, "publication-completed")
        intended = _event(db, identity, "publication-intended")
        if not done or not intended or done["digest"] != edge["receipt_digest"]:
            raise ValueError("catalog ancestry lost its durable publication")
        receipt = publisher.read_json(artifact(db, done["digest"]))
        value = receipt.get("binding", {})
        accepted = _event(db, identity, proof.ACCEPTED)
        if (receipt.get("contract") != publisher.CONTRACT or receipt.get("kind") != "receipt"
                or receipt.get("outcome") not in {"published", "recovered"}
                or receipt.get("observed_main") != edge["delivery_commit"]
                or receipt.get("intent_digest") != intended["digest"]
                or done["binding_digest"] != publisher.digest(value) or intended["binding_digest"] != done["binding_digest"]
                or value.get("database") != str(Path(db.execute("PRAGMA database_list").fetchone()[2]).resolve())
                or value.get("branch") != publisher.BRANCH or value.get("expected_main") != edge["base_commit"]
                or value.get("proof", {}).get("catalog_id") != identity
                or value["proof"].get("contract") != proof.CONTRACT
                or value["proof"].get("authority") != edge["authority"]
                or value["proof"].get("delivery_commit") != edge["delivery_commit"]
                or not accepted or accepted != {"digest": edge["acceptance_digest"]}
                or value["proof"].get("acceptance_digest") != edge["acceptance_digest"]):
            raise ValueError("catalog ancestry receipt changed")
        intent = publisher.read_json(artifact(db, intended["digest"]))
        if intent.get("contract") != publisher.CONTRACT or intent.get("kind") != "intent" or intent.get("binding") != value:
            raise ValueError("catalog ancestry intent changed")
        artifact(db, edge["acceptance_digest"])
        edges.append((edge["base_commit"], edge["base_commit"], edge["delivery_commit"]))
    return edges


def settle(database, identity, repo, ledger, *, authority, reason, remote="origin"):
    """Retire only this catalog's permission, never a card or retry history.

    The same publisher lock fences a concurrent push/intent. A read-only review
    may be settled only before execution or after its terminal attempt. Any
    subsequently returned gate is evidence only and cannot revive this ticket.
    """
    if not isinstance(reason, str) or not 1 <= len(reason.strip()) <= 2000:
        raise ValueError("catalog settlement requires a bounded reason")
    database, repo, ledger = Path(database), Path(repo), Path(ledger)
    import hashlib
    url = publisher.remote_url(repo, remote, publisher.BRANCH)
    with publisher.locked(ledger, repo):
        publisher.require_resolved_intents(ledger, hashlib.sha256(url.encode()).hexdigest())
        with closing(store.connect(database)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            subject, job = retained(db, identity, include_settled=True)
            lanes._parent(db, authority, include_paused=True)
            if authority != subject["authority"]:
                raise ValueError("catalog settlement belongs to another parent authority")
            old = _event(db, identity, proof.SETTLED)
            if old:
                return {"status": "already-settled", **old}
            if _event(db, identity, "publication-intended") or _event(db, identity, proof.PUBLISHED):
                raise ValueError("catalog with a publication intent must finish its exact publisher")
            row = db.execute("SELECT * FROM jobs WHERE id=?", (job["job_id"],)).fetchone()
            attempts = db.execute("SELECT * FROM attempts WHERE job_id=?", (job["job_id"],)).fetchall()
            if (row and (json.loads(row["job_json"]) != job or row["status"] in store.LIVE_JOB_STATES)
                    or any(a["stage"] in store.LIVE_ATTEMPT_STATES or not a["finished_at"] for a in attempts)
                    or row and row["status"] == "queued" and attempts):
                raise ValueError("catalog settlement cannot abandon a live or ambiguous review")
            released, changed = [], []
            for path in subject["patch"]["files"]:
                key = "path:" + path
                owner = db.execute("SELECT owner FROM owner_reservations WHERE claim_key=?", (key,)).fetchone()
                if owner and owner[0] == job["job_id"]:
                    db.execute("DELETE FROM owner_reservations WHERE claim_key=? AND owner=?", (key, job["job_id"]))
                    released.append(key)
                elif owner:
                    changed.append({"claim_key": key, "owner": owner[0]})
            if row and row["status"] == "queued":
                db.execute("UPDATE jobs SET status='refused',updated_at=? WHERE id=?", (store.now(), job["job_id"]))
            result = {"authority": authority, "subject_digest": identity, "job_id": job["job_id"],
                      "reason": reason, "released": released, "owner_changed": changed}
            store.record_event(db, proof.ENTITY, identity, proof.SETTLED, result)
            return {"status": "settled", **result}
