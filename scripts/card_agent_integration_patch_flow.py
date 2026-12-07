"""Shared artifact-first lifecycle with explicit, versioned proof policies."""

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

from card_agent_reconciliation_patch_proof import rows, compact, history, _state, _quiescent, _reconciliation, _claims
from card_agent_profiles import trusted_role_execution, trusted_runtime_execution


class PatchFlow:
    def __init__(self, policy):
        self.policy = policy

    def event(self, db, epoch_id, kind):
        row = repair.event(db, epoch_id, kind)
        return json.loads(row["payload_json"]) if row else None

    def plan(self, database, epoch_id, repo, scope, patch_commit, required_tests):
        with closing(store.connect(database)) as db:
            db.execute("BEGIN")
            saved = self.policy.subject(db, epoch_id, scope)
            bundle = checkpoints.artifact(db, saved["checkpoint"]["bundle_digest"])
            publisher.git(repo, "fetch", "--no-tags", "--no-write-fetch-head", str(bundle), saved["checkpoint"]["target"])
            patch = self.policy.patch_proof(repo, saved, patch_commit, required_tests)
            self.policy.claims(db, patch, None, saved)
        return self.policy._packet(saved, patch)

    def _retain(self, directory, name, data):
        directory = Path(directory)
        directory.mkdir(parents=True, exist_ok=True)
        path = directory / name
        try:
            publisher.retain(path, data)
        except FileExistsError:
            if path.is_symlink() or path.read_bytes() != data:
                raise ValueError("reconciliation artifact path changed") from None
        return path

    def enqueue(self, database, job, repo, directory, scope):
        self.policy.parse_job(job)
        header, saved = self.policy.context(job)
        epoch_id = saved["state"]["epoch"]["id"]
        if scope != saved["state"]["scope"] or self.policy.patch_proof(repo, saved, job["base_ref"], header["patch"]["tests"]) != header["patch"]:
            raise ValueError("reconciliation enqueue changed its scope or patch")
        path = self._retain(directory, review.digest(saved) + ".json", review.canonical_bytes(saved))
        with closing(store.connect(database)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            old = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
                "AND event_type=? AND json_extract(payload_json,'$.failed_build_id')=?", (epoch_id, self.policy.ENQUEUED, saved["failed_build"]["id"])).fetchone()
            if old:
                if json.loads(old[0])["job_id"] != job["job_id"]:
                    raise ValueError("reconciliation approval allowance already spent for this failed boundary")
                return self.retained_packet(db, job["job_id"], repo, **scope)[0]
            if self.policy.subject(db, epoch_id, scope) != saved:
                raise ValueError("reconciliation subject changed during preparation")
            self.policy.claims(db, header["patch"], None, saved)
            store.register_artifact(db, path, "application/json")
            stamp = store.now()
            wave = db.execute("SELECT wave_id FROM jobs WHERE id=?", (saved["state"]["jobs"][0]["id"],)).fetchone()[0]
            db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                "VALUES(?,?,'supervisor','D',4,'queued',?,?,?)", (job["job_id"], wave, store.canonical_json(job), stamp, stamp))
            db.execute("INSERT INTO lane_jobs(job_id,lane_id,generation,role,created_at) VALUES(?,?,?,'review',?)",
                (job["job_id"], scope["lane_id"], scope["generation"], stamp))
            self.policy.reserve_paths(db, header["patch"], job["job_id"], saved, stamp)
            store.record_event(db, "epoch", epoch_id, self.policy.ENQUEUED, {"failed_build_id": saved["failed_build"]["id"],
                "job_id": job["job_id"], "job_digest": review.digest(job), "subject_digest": review.digest(saved), **self.policy.enqueue_fields(saved)})
        return job

    def retained_packet(self, db, job_id, repo, authority, lane_id, generation):
        row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
        if row is None or row["kind"] != "supervisor":
            raise ValueError("unknown reconciliation approval job")
        job = self.policy.parse_job(json.loads(row["job_json"]))
        header, saved = self.policy.context(job)
        scope = {"authority": authority, "lane_id": lane_id, "generation": generation}
        lanes.require_job_membership(db, job_id, **scope, include_paused=True)
        if scope != saved["state"]["scope"] or lanes.job_membership(db, job_id)["role"] != "review":
            raise ValueError("reconciliation approval belongs to another lane or generation")
        attempts = rows(db, "SELECT id FROM attempts WHERE job_id=?", job_id)
        if len(attempts) > 1 or row["status"] == "queued" and attempts:
            raise ValueError("reconciliation approval has only one model attempt; no queued retry")
        recorded = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
            "AND event_type=? AND json_extract(payload_json,'$.job_id')=?", (saved["state"]["epoch"]["id"], self.policy.ENQUEUED, job_id)).fetchone()
        expected = {"failed_build_id": saved["failed_build"]["id"], "job_id": job_id,
                    "job_digest": review.digest(job), "subject_digest": review.digest(saved), **self.policy.enqueue_fields(saved)}
        if (not recorded or json.loads(recorded[0]) != expected
                or json.loads(checkpoints.artifact(db, review.digest(saved)).read_text()) != saved
                or self.policy.subject(db, saved["state"]["epoch"]["id"], scope, proposal_id=job_id) != saved):
            raise ValueError("reconciliation approval subject or enqueue receipt changed")
        self.policy.claims(db, header["patch"], job_id, saved)
        return job, row

    def _approved(self, db, job, row):
        checked = self.checked_review(db, job, row)
        if checked["result"]["decision"] != "approve":
            raise ValueError("Astra refused the reconciliation patch")
        return checked

    def checked_review(self, db, job, row):
        """Retain the verified terminal disposition without granting approval."""
        header, _ = self.policy.context(job)
        receipt = json.loads(row["result_json"] or "{}")
        if "recovery" in receipt:
            # A host recollection never turns its failed model attempt into a
            # successful one or manufactures a supervisor-finished event.
            import card_agent_reconciliation_output_recovery as recovery
            if (self.policy.POLICY != "card-reconciliation-patch-v1" or not isinstance(receipt["recovery"], dict)
                    or receipt["recovery"].get("contract") != recovery.CONTRACT):
                raise ValueError("reconciliation approval has an unknown output recovery")
            return recovery.require_retained(db, job, row)
        attempts = rows(db, "SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number", job["job_id"])
        if row["status"] != "investigated" or len(attempts) != 1 or attempts[0]["stage"] != "investigated" or not attempts[0]["finished_at"]:
            raise ValueError("reconciliation approval requires one terminal Astra execution")
        execution = json.loads(attempts[0]["state_json"])
        finished = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? "
            "AND event_type='supervisor-finished' ORDER BY id DESC LIMIT 1", (job["job_id"],)).fetchone()
        checksum = json.loads(finished[0]).get("artifact_digest") if finished else None
        if (not checksum or json.loads(checkpoints.artifact(db, checksum).read_text()) != receipt
                or receipt.get("policy") != self.policy.POLICY or receipt.get("job_digest") != review.digest(job)
                or receipt.get("commit") != job["base_ref"] or receipt.get("tree") != header["patch"]["tree"]
                or attempts[0]["base_commit"] != job["base_ref"]
                or not trusted_runtime_execution(job["execution_profile"], execution)
                or not trusted_role_execution(job["execution_profile"], receipt.get("execution", {}))):
            raise ValueError("reconciliation approval changed its tree, task, lane contract or runtime")
        result = self.policy.parse_result(receipt.get("result"), job)
        return {"job": compact(row), "attempt": compact(attempts[0]), "receipt_digest": checksum, "result": result}

    def ticket(self, db, epoch_id):
        recorded = self.event(db, epoch_id, self.policy.ADMITTED)
        if recorded is None:
            return None
        value = json.loads(checkpoints.artifact(db, recorded["digest"]).read_text())
        if value.get("policy") != self.policy.POLICY or value["subject"]["state"]["epoch"]["id"] != epoch_id:
            raise ValueError("invalid retained reconciliation patch admission")
        return value

    def admit(self, database, plan_job_id, repo, directory, scope):
        with closing(store.connect(database)) as db:
            job, row = self.retained_packet(db, plan_job_id, repo, **scope)
            approval = self._approved(db, job, row)
            header, saved = self.policy.context(job)
            old = self.ticket(db, saved["state"]["epoch"]["id"])
            if old and old["job_id"] == plan_job_id:
                self.checked(db, old)
                return old
            if self.policy.patch_proof(repo, saved, job["base_ref"], header["patch"]["tests"]) != header["patch"]:
                raise ValueError("approved reconciliation patch bytes changed")
            with tempfile.TemporaryDirectory(prefix="reconciliation-patch-") as temporary:
                bare, bundle = Path(temporary) / "objects.git", Path(temporary) / "patch.bundle"
                publisher.git(repo, "clone", "--bare", "--shared", "--quiet", str(Path(repo).resolve()), str(bare))
                publisher.git(bare, "update-ref", "refs/heads/reconciliation-patch", job["base_ref"])
                publisher.git(bare, "bundle", "create", str(bundle), "refs/heads/reconciliation-patch", "^" + header["patch"]["parent"])
                retained = self._retain(directory, review.digest(header["patch"]) + ".bundle", bundle.read_bytes())
            value = {"policy": self.policy.POLICY, "subject": saved, "patch": header["patch"], "approval": approval,
                     "required_tests": header["patch"]["tests"],
                     "job_id": plan_job_id, "bundle_digest": store.sha256(retained)}
            path = self._retain(directory, review.digest(value) + ".json", review.canonical_bytes(value))
            with db:
                db.execute("BEGIN IMMEDIATE")
                current, row = self.retained_packet(db, plan_job_id, repo, **scope)
                if current != job or self._approved(db, current, row) != approval or self.ticket(db, saved["state"]["epoch"]["id"]) != old:
                    raise ValueError("reconciliation approval changed during admission")
                _quiescent(db, scope["lane_id"])
                store.register_artifact(db, retained, "application/x-git-bundle")
                checksum = store.register_artifact(db, path, "application/json")
                store.record_event(db, "epoch", saved["state"]["epoch"]["id"], self.policy.ADMITTED, {"digest": checksum})
        return value

    def checked(self, db, value):
        saved = value["subject"]
        epoch_id = saved["state"]["epoch"]["id"]
        if _state(db, epoch_id, saved["state"]["scope"]) != saved["state"] or _reconciliation(db, saved["state"]) != saved["reconciliation"]:
            raise ValueError("reconciliation patch changed candidates, claims, pins or observed main")
        for old in saved["builds"]:
            row = db.execute("SELECT * FROM epoch_builds WHERE id=?", (old["id"],)).fetchone()
            if row is None or compact(row) != old:
                raise ValueError("reconciliation patch historical build changed")
        for old in saved["prior_reviews"]:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (old["id"],)).fetchone()
            if row is None or compact(row) != old:
                raise ValueError("reconciliation patch historical review changed")
        for table, values in (("jobs", saved["prior_jobs"]), ("attempts", saved["prior_attempts"])):
            for old in values:
                row = db.execute(f"SELECT * FROM {table} WHERE id=?", (old["id"],)).fetchone()
                if row is None or compact(row) != old:
                    raise ValueError("reconciliation patch historical job or attempt changed")
        for old in saved["prior_events"]:
            row = db.execute("SELECT * FROM events WHERE id=?", (old["id"],)).fetchone()
            if row is None or compact(row) != old:
                raise ValueError("reconciliation patch historical receipt or spent ticket changed")
        row = db.execute("SELECT * FROM jobs WHERE id=?", (value["job_id"],)).fetchone()
        job = self.policy.parse_job(json.loads(row["job_json"]))
        header, retained = self.policy.context(job)
        if (self._approved(db, job, row) != value["approval"] or retained != saved
                or header["patch"] != value["patch"] or value["required_tests"] != value["patch"]["tests"]):
            raise ValueError("reconciliation patch lost its exact Astra admission")
        self.policy.claims(db, value["patch"], value["job_id"], saved)
        for checksum in [*saved["artifacts"], value["bundle_digest"], value["approval"]["receipt_digest"]]:
            checkpoints.artifact(db, checksum)
        self.policy.check_continuations(db, value)

    def can_resume(self, db, epoch_id, failed_build_id):
        value = self.ticket(db, epoch_id)
        if value is None:
            return False
        self.checked(db, value)
        if self.event(db, epoch_id, self.policy.SPENT) and self.event(db, epoch_id, self.policy.SPENT).get("ticket_digest") == review.digest(value):
            return self.policy.continuation_proof(db, value, failed_build_id)
        if value["subject"]["failed_build"]["id"] != failed_build_id:
            return False
        latest = db.execute("SELECT id FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch_id,)).fetchone()
        return latest[0] == failed_build_id and history(db, epoch_id) == value["subject"]["prior_review_ids"]

    def prepare_build(self, database, epoch, contexts, repo, current_main, checkpoint):
        with closing(store.connect(database)) as db:
            value = self.ticket(db, epoch["id"])
            if value is None:
                return None
            self.checked(db, value)
            saved = value["subject"]
            if (epoch != saved["state"]["epoch"] or [c["candidate"]["id"] for c in contexts] != saved["state"]["candidate_ids"]
                    or current_main != saved["reconciliation"]["observation"]["observed_main"]):
                raise ValueError("reconciliation build changed its exact subject")
            spent = self.event(db, epoch["id"], self.policy.SPENT)
            continuation = None
            if spent and spent.get("ticket_digest") == review.digest(value):
                latest = db.execute("SELECT status FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch["id"],)).fetchone()
                if latest[0] in {"waiting-review", "ready", "accepted"}:
                    self._corrected_boundary(db, value, checkpoint)
                    return {"checkpoint": checkpoint, "apply": False, "ticket": value}
                continuation = self.policy.prepare_continuation(db, value, checkpoint)
                if continuation is None:
                    raise ValueError("reconciliation patch successor allowance is spent")
            if continuation is None and (not self.can_resume(db, epoch["id"], saved["failed_build"]["id"]) or checkpoint != saved["checkpoint"]):
                raise ValueError("reconciliation patch requires its exact failed checkpoint")
            bundle = checkpoints.artifact(db, value["bundle_digest"])
        publisher.git(repo, "fetch", "--no-tags", "--no-write-fetch-head", str(bundle), value["patch"]["commit"])
        if self.policy.patch_proof(repo, saved, value["patch"]["commit"], value["patch"]["tests"]) != value["patch"]:
            raise ValueError("retained reconciliation patch changed")
        return continuation or {"checkpoint": checkpoint, "apply": True, "ticket": value}

    def reserve_build(self, db, epoch_id, new_build_id):
        value = self.ticket(db, epoch_id)
        if not db.in_transaction or value is None or not self.can_resume(db, epoch_id, value["subject"]["failed_build"]["id"]):
            raise ValueError("reconciliation patch build allowance is spent or stale")
        if new_build_id != f"{epoch_id}:build-{value['subject']['failed_build']['build_number'] + 1}":
            raise ValueError("reconciliation patch requires its exact next build")
        scope = value["subject"]["state"]["scope"]
        lanes.require_lane(db, **scope, epoch_id=epoch_id)
        _quiescent(db, scope["lane_id"])
        store.record_event(db, "epoch", epoch_id, self.policy.SPENT, {"ticket_digest": review.digest(value), "build_id": new_build_id})

    def _building(self, db, value, epoch_id, build_id):
        if self.event(db, epoch_id, self.policy.SPENT) != {"ticket_digest": review.digest(value), "build_id": build_id}:
            raise ValueError("reconciliation patch has no exact build reservation")
        applied = self.event(db, epoch_id, self.policy.APPLIED)
        if applied and applied.get("ticket_digest") == review.digest(value):
            raise ValueError("reconciliation patch applies only once")
        latest = db.execute("SELECT id,status FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch_id,)).fetchone()
        if latest is None or tuple(latest) != (build_id, "building"):
            raise ValueError("reconciliation patch requires the latest live reserved builder")

    def apply_patch(self, database, epoch_id, build_id, worktree):
        with closing(store.connect(database)) as db:
            value = self.ticket(db, epoch_id)
            if value is None:
                raise ValueError("reconciliation patch has no admitted artifact")
            self.checked(db, value)
            self._building(db, value, epoch_id, build_id)
        if (publisher.git(worktree, "status", "--porcelain")
                or publisher.git(worktree, "rev-parse", "HEAD") != value["patch"]["parent"]
                or publisher.git(worktree, "rev-parse", "HEAD^{tree}") != value["subject"]["checkpoint"]["tree"]):
            raise ValueError("reconciliation patch must apply to its exact clean checkpoint")
        publisher.git(worktree, "-c", "core.hooksPath=/dev/null", "merge", "--ff-only", value["patch"]["commit"])
        target, tree = publisher.git(worktree, "rev-parse", "HEAD"), publisher.git(worktree, "rev-parse", "HEAD^{tree}")
        if (target, tree) != (value["patch"]["commit"], value["patch"]["tree"]):
            raise ValueError("reconciliation patch produced another exact tree")
        stage = {"stage": self.policy.STAGE, "status": "passed", "ticket_digest": review.digest(value), "build_id": build_id,
                 "commit": target, "tree": tree}
        with closing(store.connect(database)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            self.checked(db, value)
            self._building(db, value, epoch_id, build_id)
            store.record_event(db, "epoch", epoch_id, self.policy.APPLIED, stage)
        return stage

    def _corrected_boundary(self, db, value, checkpoint):
        epoch_id = value["subject"]["state"]["epoch"]["id"]
        applied = self.event(db, epoch_id, self.policy.APPLIED)
        retained = repair.event(db, epoch_id, "review-boundary-retained")
        if (not retained or not applied or retained["id"] <= repair.event(db, epoch_id, self.policy.APPLIED)["id"]
                or json.loads(checkpoints.artifact(db, json.loads(retained["payload_json"])["digest"]).read_text()) != checkpoint):
            raise ValueError("reconciliation resume/review lost its immutable corrected checkpoint")
        if (not checkpoint or not applied or applied.get("ticket_digest") != review.digest(value)
                or checkpoint.get("epoch_id") != epoch_id or checkpoint.get("candidate_ids") != value["subject"]["state"]["candidate_ids"]
                or checkpoint.get("publication_base") != value["subject"]["reconciliation"]["observation"]["observed_main"]
                or checkpoint.get("rebase_count") != 1 or applied not in checkpoint.get("stages", [])
                or any(stage.get("status") != "passed" for stage in checkpoint["stages"])):
            raise ValueError("reconciliation resume/review requires its exact corrected checkpoint")

    def review_authorization(self, db, job, prior_ids):
        if not job["lineage_id"].startswith("epoch-"):
            return None
        epoch_id = job["lineage_id"][6:]
        value = self.ticket(db, epoch_id)
        if value is None or not self.event(db, epoch_id, self.policy.APPLIED):
            return None
        spent = self.event(db, epoch_id, self.policy.REVIEW)
        if spent and spent.get("ticket_digest") == review.digest(value):
            return None
        self.checked(db, value)
        if (prior_ids != value["subject"]["prior_review_ids"] or history(db, epoch_id) != prior_ids
                or len(prior_ids) >= self.policy.REVIEW_LIMIT):
            raise ValueError("reconciliation patch final review allowance is exhausted or changed")
        boundary = repair.event(db, epoch_id, "review-boundary-retained")
        if not boundary or boundary["id"] <= repair.event(db, epoch_id, self.policy.APPLIED)["id"]:
            raise ValueError("reconciliation patch needs a new checked boundary")
        checkpoint = json.loads(checkpoints.artifact(db, json.loads(boundary["payload_json"])["digest"]).read_text())
        self._corrected_boundary(db, value, checkpoint)
        integration = json.loads(job["evidence"][0]["content"])
        if (job["base_ref"] != checkpoint["target"] or integration.get("base") != checkpoint["publication_base"]
                or integration.get("target") != checkpoint["target"]
                or integration.get("checks") != {"candidate_ids": checkpoint["candidate_ids"], "stages": checkpoint["stages"]}):
            raise ValueError("reconciliation final review differs from the corrected checkpoint")
        return {"approved_by": value["job_id"], "prior_review_ids": prior_ids,
                "reason": "Review exact admitted reconciliation patch once: " + review.digest(value)}

    def require_enqueue(self, db, job, authorization, checksum, scope):
        epoch_id = job["lineage_id"][6:]
        value = self.ticket(db, epoch_id)
        if (value is None or review.digest(value) != checksum or value["subject"]["state"]["scope"] != scope
                or authorization is None or self.review_authorization(db, job, history(db, epoch_id)) != authorization):
            raise ValueError("reconciliation final review needs its exact one-use admission")
        store.record_event(db, "epoch", epoch_id, self.policy.REVIEW, {"ticket_digest": checksum, "job_id": job["job_id"], "job_digest": review.digest(job)})

    def pending_status(self, db, epoch_id):
        """A retained artifact approval waits instead of entering card repair."""
        recorded = self.event(db, epoch_id, self.policy.ENQUEUED)
        if recorded is None:
            return None
        latest = db.execute("SELECT id,status FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch_id,)).fetchone()
        if latest is None or tuple(latest) != (recorded["failed_build_id"], "failed"):
            return None
        row = db.execute("SELECT status,job_json FROM jobs WHERE id=?", (recorded["job_id"],)).fetchone()
        if row is None or review.digest(json.loads(row["job_json"])) != recorded["job_digest"]:
            raise ValueError("reconciliation pending approval lost its immutable job")
        saved = self.ticket(db, epoch_id)
        if saved and saved["job_id"] == recorded["job_id"]:
            return None  # The admitted can_resume/build path now owns progression.
        return {"status": "waiting-integration-approval" if row["status"] in {"queued", "leased"}
                else "integration-approval-ready" if row["status"] == "investigated" else "integration-approval-blocked",
                "job_id": recorded["job_id"], "job_status": row["status"]}
