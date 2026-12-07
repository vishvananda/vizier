"""Independent repair phases retain the exact existing executor/receipt boundary."""

from contextlib import closing
import copy
import json
import unittest
from unittest import mock

import test_card_agent_repair_replan as fixtures
from test_card_agent_epoch_build import (
    ORACLES,
    aggregate_evidence_path,
    builder,
    epoch,
    job,
    output,
    run,
    seed_candidate,
)
from test_card_agent_canary import seed_frozen_review
import card_agent_lanes as lanes
import card_agent_epoch_repair as repair
import card_agent_repair_replan as replan
import card_agent_semantic_gate as semantic
import card_agent_store as store
import card_agent_supervisor as supervisor
import card_agent_supervisor_contract as contract
from card_agent_profiles import lane_receipt
import card_evidence
from card_agent_review import digest, POLICY


class LaneRepairTests(unittest.TestCase):
    def setUp(self):
        # Set source pins before the legacy receipt fixture freezes its original
        # candidate. No frozen artifacts, model inputs or receipts are rewritten.
        freeze = epoch.freeze_epoch
        def pinned_freeze(database, *args, **kwargs):
            with closing(store.connect(database)) as db, db:
                stamp = store.now()
                source = db.execute("INSERT INTO sources(kind,name,digest,uri,created_at) "
                    "VALUES('test','FEM',?,'test',?)", ("a" * 64, stamp)).lastrowid
                db.execute("INSERT INTO set_inventory(set_code,source_id,total_cards,implemented_cards,updated_at) "
                    "VALUES('FEM',?,100,0,?)", (source, stamp))
            return freeze(database, *args, **kwargs)
        self.first = fixtures.RepairReplanTests()
        self.addCleanup(self.first.doCleanups)
        with mock.patch.object(epoch, "freeze_epoch", side_effect=pinned_freeze):
            self.first.setUp()
        self.db, self.repo, self.root, self.base = self.first.db, self.first.repo, self.first.root, self.first.base
        self.owner = "lane-repair-parent"
        self.a = self.first.epoch
        self.b_job = job("FEM", "archers", ORACLES[1], "cards/archers.txt")
        self.b_candidate = seed_candidate(self.db, self.root, self.repo, self.base, self.b_job)
        self.b = epoch.freeze_epoch(self.db, self.base, {"prompt": "test"}, self.root / "b-epoch.json",
                                    candidate_ids=[self.b_candidate], max_cards=2)["epoch_id"]
        require = semantic.require_review
        with mock.patch.object(builder, "materialize_snapshots"), mock.patch.object(
                semantic, "require_review", side_effect=lambda *args, **kwargs: require(*args, **kwargs, timeout=0)):
            built = builder.build_epoch(self.db, self.b, self.root / "b-integration", "card-agent/epoch-b-integration",
                self.root / "b-build.json", repo=self.repo, current_main=self.base,
                stage_runner=lambda command, cwd, log, stage: {"stage": stage, "status": "passed"})
        self.assertEqual(built["status"], "waiting-review", built.get("reason"))
        with closing(store.connect(self.db)) as db, db:
            row = db.execute("SELECT * FROM jobs WHERE kind='semantic-review' "
                "AND json_extract(job_json,'$.lineage_id')=?", (f"epoch-{self.b[:70]}",)).fetchone()
            review = json.loads(row["job_json"])
            receipt = {"policy": POLICY, "job_digest": digest(review), "commit": review["base_ref"],
                "tree": output(("git", "rev-parse", review["base_ref"] + "^{tree}"), self.repo),
                "execution": lane_receipt("astra-review"),
                "result": {"decision": "repair", "summary": "Archers counterexample fails.", "findings": [
                    {"severity": "blocking", "owner": "cards/archers.txt", "counterexample": "Wrong combat effect.",
                     "repair": "Repair the existing combat path."}], "evidence": [e["label"] for e in review["evidence"]]}}
            db.execute("UPDATE jobs SET status='needs_review',result_json=? WHERE id=?",
                       (store.canonical_json(receipt), row["id"]))
            db.execute("UPDATE epoch_builds SET status='failed' WHERE id=?", (built["build_id"],))
            for key, kind in store.job_requirement_rows(self.b_job):
                db.execute("INSERT INTO claims(claim_key,claim_kind,job_id) VALUES(?,?,?)",
                           (key, kind, self.b_job["job_id"]))
        # Prepare B's actual checked supervisor receipt using the existing
        # bridge before explicitly adopting this paused fixture into two lanes.
        self.b_plan = supervisor.enqueue(self.db, self.b)
        source = contract.context(self.b_plan)[1][0]
        self.b_result = {"decision": "repair", "summary": "Repair the existing combat path.", "replacements": [
            {"candidate_id": self.b_candidate,
             "assignment": {key: copy.deepcopy(source["job"][key]) for key in contract.ASSIGNMENT_FIELDS}}]}
        self.first.finish(self.b_plan, self.b_result)
        seed_frozen_review(self.db, self.root, self.base)
        with closing(store.connect(self.db)) as db, db:
            stamp = store.now()
            store.acquire_lease_authority(db, self.owner)
            db.execute("INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,"
                "config_json,started_at,updated_at) VALUES(?,'running',?,?,?,2,'{}',?,?)",
                (self.owner, "arn-atq-review", self.base, self.base, stamp, stamp))
            db.execute("UPDATE queue_control SET leasing_paused=0")
            for lane_id, epoch_id, jobs in (
                    ("a", self.a, [self.first.original["job_id"], self.first.old_job]),
                    ("b", self.b, [self.b_job["job_id"]])):
                lanes.create_lane(db, lane_id, self.owner, self.base, {"FEM": "a" * 64})
                lanes.bind_jobs(db, lane_id, 1, jobs, self.owner)
                reviews = [r[0] for r in db.execute("SELECT id FROM jobs WHERE kind IN ('semantic-review','supervisor') "
                    "AND (json_extract(job_json,'$.lineage_id')=? OR json_extract(job_json,'$.lineage_id')=?)",
                    (f"epoch-{epoch_id[:70]}", f"repair-{epoch_id[:70]}"))]
                # Supervisor lineage is tied to the exact failed review, so
                # derive membership from its retained context, not its name.
                for r in db.execute("SELECT id,job_json FROM jobs WHERE kind='supervisor'"):
                    if contract.context(json.loads(r["job_json"]))[0]["epoch_id"] == epoch_id:
                        reviews.append(r["id"])
                lanes.bind_jobs(db, lane_id, 1, list(set(reviews)), self.owner, role="review")
                lanes.attach_epoch(db, lane_id, 1, epoch_id, self.owner)

    def scope(self, lane_id):
        return {"authority": self.owner, "lane_id": lane_id, "generation": 1}

    def snapshot(self):
        with closing(store.connect(self.db)) as db:
            return {name: [tuple(row) for row in db.execute(f"SELECT * FROM {name} ORDER BY rowid")]
                    for name in ("jobs", "attempts", "claims", "events", "epoch_candidates", "lane_jobs")}

    def peer_lease(self, job_id):
        with closing(store.connect(self.db)) as db, db:
            row = db.execute("SELECT kind,job_json FROM jobs WHERE id=?", (job_id,)).fetchone()
            number = db.execute("SELECT COALESCE(MAX(attempt_number),0)+1 FROM attempts WHERE job_id=?", (job_id,)).fetchone()[0]
            db.execute("INSERT INTO attempts(id,job_id,attempt_number,kind,stage,worker,base_commit,state_json,started_at,updated_at) "
                "VALUES(?,?,?,?,'editing','unrelated-editor',?,'{}',?,?)",
                (f"{job_id}:peer-{number}", job_id, number, row["kind"], json.loads(row["job_json"])["base_ref"], store.now(), store.now()))
            db.execute("UPDATE jobs SET status='leased',worker='unrelated-editor',lease_expires_at=? WHERE id=?",
                       ("2099-01-01T00:00:00+00:00", job_id))
            return dict(db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone())

    def apply_b(self):
        with mock.patch.object(contract, "allowed_path", return_value=True):
            return supervisor.apply(self.db, self.b, self.b_plan["job_id"], self.root / "b-plans", self.repo,
                                    **self.scope("b"))

    def finish_replan(self, plan, result):
        # Same immutable receipt/artifact checked by authorized_result; no
        # executor or semantic authority is mocked by the lane tests.
        receipt = {"policy": contract.POLICY, "job_digest": digest(plan), "commit": plan["base_ref"],
            "tree": output(("git", "rev-parse", plan["base_ref"] + "^{tree}"), self.repo),
            "execution": lane_receipt(plan["execution_profile"]), "wall_seconds": 1, "result": result}
        path = self.root / (plan["job_id"] + "-receipt.json")
        path.write_text(store.canonical_json(receipt))
        with closing(store.connect(self.db)) as db, db:
            checksum = store.register_artifact(db, path, "application/json")
            db.execute("UPDATE jobs SET status='investigated',result_json=? WHERE id=?",
                       (store.canonical_json(receipt), plan["job_id"]))
            store.record_event(db, "job", plan["job_id"], "supervisor-finished", {"artifact_digest": checksum})
        return path

    def validated_candidate(self, replacement):
        run(("git", "checkout", "--quiet", "--detach", self.base), self.repo)
        path = replacement["path_grant"]["exact"][0]
        (self.repo / path).parent.mkdir(parents=True, exist_ok=True)
        (self.repo / path).write_text("repaired implementation\n")
        evidence_path = aggregate_evidence_path(replacement["set_code"])
        evidence = self.repo / evidence_path
        records = card_evidence.parse_aggregate(evidence)
        oracle_id = replacement["cards"][0]["oracle_id"]
        records[oracle_id] = [
            f"{oracle_id}|-|-|import|{store.sha256_bytes(replacement['job_id'].encode())}"
        ]
        evidence.write_bytes(card_evidence.assemble_bytes(records))
        run(("git", "add", path, evidence_path), self.repo)
        run(("git", "commit", "--quiet", "-m", "repair"), self.repo)
        commit = output(("git", "rev-parse", "HEAD"), self.repo)
        bundle = self.root / "b-repair.bundle"
        run(("git", "bundle", "create", str(bundle), "HEAD", f"^{self.base}"), self.repo)
        value = {"base_commit": self.base, "commit": commit, "tree": output(("git", "rev-parse", "HEAD^{tree}"), self.repo),
                 "bundle": str(bundle), "bundle_sha256": store.sha256(bundle),
                 "changed_paths": sorted([path, evidence_path])}
        with closing(store.connect(self.db)) as db, db:
            identity = store.record_candidate(db, replacement["job_id"], None, value)
            db.execute("UPDATE candidates SET status='verified' WHERE id=?", (identity,))
            db.execute("UPDATE jobs SET status='verified-candidate',candidate_json=?,verification_json=? WHERE id=?", (
                json.dumps(value), json.dumps({"status": "passed", "candidate_commit": commit, "bundle_sha256": value["bundle_sha256"]}),
                replacement["job_id"],
            ))
        return identity

    def test_blocked_replanning_lane_does_not_prevent_peer_repair_or_candidate_validation(self):
        with closing(store.connect(self.db)) as db:
            original_receipt = db.execute("SELECT result_json FROM jobs WHERE id=?", (self.first.old_job,)).fetchone()[0]
        self.assertEqual(repair.complete(self.db, self.a, **self.scope("a"))["status"], "blocked")
        plan = replan.enqueue(self.db, self.a, **self.scope("a"))
        peer = self.peer_lease(plan["job_id"])
        with closing(store.connect(self.db)) as db, db:
            lanes.pause_lane(db, "a", 1, "waiting on retained repair proposal", self.owner)
            self.assertTrue(supervisor.failed_epoch(db, self.b, self.base, {"prompt": "test"}, **self.scope("b")))
        self.assertEqual(supervisor.enqueue_current(self.db, self.b, **self.scope("b")), self.b_plan)
        self.assertEqual(supervisor.poll(self.db, self.b, self.b_plan["job_id"], **self.scope("b"))["status"], "ready")
        admitted = self.apply_b()
        self.assertEqual(admitted["status"], "admitted")
        self.assertEqual(self.apply_b()["status"], "already-admitted")
        self.assertEqual(repair.complete(self.db, self.b, **self.scope("b"))["status"], "waiting")
        with closing(store.connect(self.db)) as db:
            payload = json.loads(repair.pending(db, self.b)["payload_json"])
            manifest = repair.read_manifest(repair.artifact(db, payload["manifest_digest"]))
            manifest_path = repair.artifact(db, payload["manifest_digest"])
        before = self.snapshot()
        with self.assertRaisesRegex(ValueError, "another supervisor"):
            repair.admit(self.db, manifest_path, supervisor_job_id=plan["job_id"], repo=self.repo, **self.scope("b"))
        self.assertEqual(self.snapshot(), before)
        replacement = manifest["replacements"][0]["job"]
        candidate = self.validated_candidate(replacement)
        self.assertEqual(repair.complete(self.db, self.b, **self.scope("b"))["status"], "applied")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(dict(db.execute("SELECT * FROM jobs WHERE id=?", (plan["job_id"],)).fetchone()), peer)
            self.assertEqual(db.execute("SELECT result_json FROM jobs WHERE id=?", (self.first.old_job,)).fetchone()[0], original_receipt)
            self.assertEqual(db.execute("SELECT candidate_id FROM epoch_candidates WHERE epoch_id=? AND disposition='selected'",
                                       (self.a,)).fetchone()[0], self.first.candidate)
            self.assertEqual(db.execute("SELECT candidate_id FROM epoch_candidates WHERE epoch_id=? AND disposition='selected'",
                                       (self.b,)).fetchone()[0], candidate)
            self.assertIsNotNone(repair.pending(db, self.a))

    def test_replan_admission_keeps_unrelated_editor_lease_and_original_approval(self):
        admitted_b = self.apply_b()
        peer = self.peer_lease(admitted_b["jobs"][0])
        plan = replan.enqueue(self.db, self.a, **self.scope("a"))
        self.assertEqual(replan.prepare(self.db, self.a, plan["job_id"], self.root, self.repo,
                                       **self.scope("a"))["status"], "waiting")
        result = copy.deepcopy(self.first.first_result)
        proofs = result["replacements"][0]["assignment"]["evidence"]["runtime_tests"]
        proofs.remove(self.first.unsupported)
        proofs.append("vizier-magic::tests::existing_representation_copy")
        path = self.finish_replan(plan, result)
        receipt = path.read_bytes()
        with mock.patch.object(contract, "allowed_path", return_value=True):
            ready = replan.prepare(self.db, self.a, plan["job_id"], self.root / "a-plans", self.repo, **self.scope("a"))
            for scope in (self.scope("b"), {**self.scope("a"), "generation": 2}, {"authority": self.owner}):
                before = self.snapshot()
                with self.assertRaises(ValueError):
                    replan.apply(self.db, self.a, plan["job_id"], ready["manifest_path"], self.repo, **scope)
                self.assertEqual(self.snapshot(), before)
            admitted = replan.apply(self.db, self.a, plan["job_id"], ready["manifest_path"], self.repo, **self.scope("a"))
        self.assertEqual(admitted["status"], "admitted")
        self.assertEqual(repair.complete(self.db, self.a, **self.scope("a"))["status"], "waiting")
        with closing(store.connect(self.db)) as db:
            from card_agent_repair_approval import require_retained
            require_retained(db, self.first.first_manifest, self.first.first_payload)
            self.assertEqual(dict(db.execute("SELECT * FROM jobs WHERE id=?", (admitted_b["jobs"][0],)).fetchone()), peer)
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.first.old_job,)).fetchone()[0], "superseded")
            self.assertTrue(db.execute("SELECT 1 FROM claims WHERE job_id=?", (admitted_b["jobs"][0],)).fetchone())
            self.assertEqual(lanes.job_membership(db, admitted["jobs"][0])["lane_id"], "a")
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='epoch-repair-replan-enqueued'").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT stage FROM attempts WHERE job_id=?", (admitted_b["jobs"][0],)).fetchone()[0], "editing")
        self.assertEqual(path.read_bytes(), receipt)

    def test_wrong_stale_and_omitted_lane_reject_before_any_queue_mutation(self):
        plan = replan.enqueue(self.db, self.a, **self.scope("a"))
        operations = [
            lambda scope: supervisor.enqueue_current(self.db, self.b, **scope),
            lambda scope: supervisor.poll(self.db, self.b, self.b_plan["job_id"], **scope),
            lambda scope: supervisor.apply(self.db, self.b, self.b_plan["job_id"], self.root, self.repo, **scope),
            lambda scope: repair.complete(self.db, self.b, **scope),
        ]
        for scope in (self.scope("a"), {**self.scope("b"), "generation": 2}, {"authority": self.owner}):
            for operation in operations:
                before = self.snapshot()
                with self.assertRaises(ValueError):
                    operation(scope)
                self.assertEqual(self.snapshot(), before)
        for scope in (self.scope("b"), {**self.scope("a"), "generation": 2}, {"authority": self.owner}):
            for operation in (
                    lambda: replan.enqueue(self.db, self.a, **scope),
                    lambda: replan.poll(self.db, self.a, plan["job_id"], **scope),
                    lambda: replan.prepare(self.db, self.a, plan["job_id"], self.root, self.repo, **scope)):
                before = self.snapshot()
                with self.assertRaises(ValueError):
                    operation()
                self.assertEqual(self.snapshot(), before)

    def test_lane_cannot_take_foreign_terminal_or_live_claim(self):
        key = "path:cards/archers.txt"
        for status in ("needs_review", "leased"):
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE claims SET job_id=? WHERE claim_key=?", (self.first.old_job, key))
                db.execute("UPDATE jobs SET status=? WHERE id=?", (status, self.first.old_job))
            before = self.snapshot()
            with self.assertRaises(ValueError):
                self.apply_b()
            self.assertEqual(self.snapshot(), before)

    def test_relevant_source_must_be_quiescent_even_with_valid_lane_scope(self):
        self.peer_lease(self.b_job["job_id"])
        for status in ("leased", "verified-candidate"):
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE jobs SET status=? WHERE id=?", (status, self.b_job["job_id"]))
            before = self.snapshot()
            with self.assertRaisesRegex(ValueError, "quiescent source"):
                self.apply_b()
            self.assertEqual(self.snapshot(), before)


if __name__ == "__main__":
    unittest.main()
