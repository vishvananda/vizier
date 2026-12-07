"""Lane intake retains the existing review and global ownership boundaries."""

from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import json
import unittest

from card_agent_fixtures import WORKSETS as fixtures
from test_card_agent_canary import seed_frozen_review
import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_worksets as intake
import card_agent_workset_batch as batch
from card_agent_workset_admission import admit
from card_agent_workset_refill import cycle, park
from card_agent_review import digest
from card_agent_profiles import lane_receipt


class LaneIntakeTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.WorksetTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo = self.fixture.db, self.fixture.repo
        self.root, self.base = self.fixture.root, self.fixture.base
        self.owner = "lane-intake-parent"
        self.first = self.fixture.source
        self.second = self.fixture.seed("second", "00000000-0000-4000-8000-000000000002")
        seed_frozen_review(self.db, self.root, self.base)
        with closing(store.connect(self.db)) as db, db:
            lanes.migrate(db)
            stamp = store.now()
            store.acquire_lease_authority(db, self.owner)
            db.execute("INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,"
                "config_json,started_at,updated_at) VALUES(?,'running','arn-atq-review',?,?,2,'{}',?,?)",
                (self.owner, self.base, self.base, stamp, stamp))
            db.execute("UPDATE queue_control SET leasing_paused=0")
            source = db.execute("INSERT INTO sources(kind,name,digest,uri,created_at) VALUES('test','FEM',?,'test',?)",
                                ("a" * 64, stamp)).lastrowid
            db.execute("INSERT INTO set_inventory(set_code,source_id,total_cards,implemented_cards,updated_at) "
                       "VALUES('FEM',?,100,0,?)", (source, stamp))
            for lane_id in ("a", "b"):
                lanes.create_lane(db, lane_id, self.owner, self.base, {"FEM": "a" * 64})

    def scope(self, lane_id):
        return {"owner": self.owner, "lane_id": lane_id, "generation": 1}

    def plan(self, source, lane_id, *, base=None):
        return intake.enqueue(self.db, source["job_id"], base or self.base, repo=self.repo, **self.scope(lane_id))

    def finish(self, plan, result=None):
        result = self.fixture.result(plan) if result is None else result
        receipt = {"policy": fixtures.review.contract_for(plan).POLICY, "job_digest": digest(plan),
            "commit": plan["base_ref"], "tree": fixtures.output(("git", "rev-parse", plan["base_ref"] + "^{tree}"), self.repo),
            "execution": lane_receipt(plan["execution_profile"]), "wall_seconds": 1, "result": result}
        path = self.root / (plan["job_id"] + "-receipt.json")
        path.write_text(store.canonical_json(receipt))
        with closing(store.connect(self.db)) as db, db:
            checksum = store.register_artifact(db, path, "application/json")
            db.execute("UPDATE jobs SET status='investigated',result_json=? WHERE id=?",
                       (store.canonical_json(receipt), plan["job_id"]))
            store.record_event(db, "job", plan["job_id"], "supervisor-finished", {"artifact_digest": checksum})
        return path

    def admit(self, source, lane_id):
        result = intake.collect(self.db, source["job_id"], self.repo, **self.scope(lane_id))
        self.assertEqual(result["status"], "ready", result)
        return admit(self.db, source["job_id"], self.repo, self.root / "receipts", **self.scope(lane_id))

    def test_source_membership_keeps_receipt_and_global_claim_proof(self):
        with closing(store.connect(self.db)) as db:
            original = intake.supersession.snapshot(db, self.first["job_id"])
        plan = self.plan(self.first, "a")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.job_membership(db, self.first["job_id"])["role"], "source")
            self.assertEqual(intake.supersession.snapshot(db, self.first["job_id"]), original)
        receipt = self.finish(plan)
        retained = receipt.read_bytes()
        outcome = self.admit(self.first, "a")
        self.assertEqual(outcome["status"], "admitted")
        with closing(store.connect(self.db)) as db:
            import card_agent_workset_claim as claims
            row = db.execute("SELECT * FROM jobs WHERE id=?", (outcome["job_id"],)).fetchone()
            self.assertTrue(claims.proof(db, claims.workset(db, row["id"]), row))
            self.assertEqual(lanes.job_membership(db, row["id"])["lane_id"], "a")
            self.assertEqual(row["automatic_edit_retries"], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM claims WHERE job_id=?", (row["id"],)).fetchone()[0],
                             len(store.job_requirement_rows(self.first)))
        self.assertEqual(receipt.read_bytes(), retained)

    def test_failed_lane_work_keeps_its_original_membership_role(self):
        with closing(store.connect(self.db)) as db, db:
            lanes.bind_jobs(db, "a", 1, [self.first["job_id"]], self.owner)
        plan = self.plan(self.first, "a")
        self.finish(plan)
        self.assertEqual(self.admit(self.first, "a")["status"], "admitted")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.job_membership(db, self.first["job_id"])["role"], "work")

    def test_peer_refills_while_lane_has_live_edit_and_blocked_repair(self):
        first_plan = self.plan(self.first, "a")
        self.finish(first_plan)
        first_job = self.admit(self.first, "a")["job_id"]
        second_plan = self.plan(self.second, "b")
        self.finish(second_plan)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='leased',worker='still-editing',lease_expires_at=? WHERE id=?",
                       ("2099-01-01T00:00:00+00:00", first_job))
            lanes.set_phase(db, "a", 1, "repairing", self.owner)
            lanes.pause_lane(db, "a", 1, "foundation owner needed", self.owner)
            before = dict(db.execute("SELECT * FROM jobs WHERE id=?", (first_job,)).fetchone())
        cycle(self.db, self.base, self.repo, self.root / "receipts", **self.scope("b"))
        with closing(store.connect(self.db)) as db:
            self.assertEqual(dict(db.execute("SELECT * FROM jobs WHERE id=?", (first_job,)).fetchone()), before)
            self.assertEqual(db.execute("SELECT status FROM card_worksets WHERE source_id=?",
                                       (self.second["job_id"],)).fetchone()[0], "admitted")
            self.assertEqual(db.execute("SELECT leasing_paused FROM queue_control").fetchone()[0], 0)

    def test_same_source_race_binds_exactly_one_lane(self):
        def enqueue(lane_id):
            try:
                return self.plan(self.first, lane_id)
            except ValueError:
                return None
        with ThreadPoolExecutor(max_workers=2) as pool:
            outcomes = list(pool.map(enqueue, ("a", "b")))
        self.assertEqual(sum(value is not None for value in outcomes), 1)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM card_worksets").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE kind='supervisor'").fetchone()[0], 1)
            winner = lanes.job_membership(db, self.first["job_id"])["lane_id"]
            review_id = next(value["job_id"] for value in outcomes if value)
            self.assertEqual(lanes.job_membership(db, review_id)["lane_id"], winner)

    def test_foreign_park_and_stale_generation_cannot_mutate_peers(self):
        self.plan(self.first, "a")
        with closing(store.connect(self.db)) as db:
            before = dict(db.execute("SELECT * FROM card_worksets").fetchone())
        with self.assertRaises(ValueError):
            park(self.db, self.first["job_id"], "wrong lane", base=self.base, **self.scope("b"))
        with self.assertRaises(ValueError):
            intake.collect(self.db, self.first["job_id"], self.repo, owner=self.owner, lane_id="a", generation=2)
        with self.assertRaisesRegex(ValueError, "explicit lane scope"):
            intake.collect(self.db, self.first["job_id"], self.repo, owner=self.owner)
        with self.assertRaisesRegex(ValueError, "explicit lane scope"):
            intake.enqueue(self.db, self.first["job_id"], self.base, repo=self.repo, owner=self.owner)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(dict(db.execute("SELECT * FROM card_worksets").fetchone()), before)

    def test_late_foreign_grant_conflict_never_partially_supersedes_source(self):
        plan = self.plan(self.first, "a")
        self.finish(plan)
        intake.collect(self.db, self.first["job_id"], self.repo, **self.scope("a"))
        with closing(store.connect(self.db)) as db, db:
            key = "path:" + self.first["path_grant"]["exact"][0]
            db.execute("INSERT INTO owner_reservations(claim_key,owner,reason,created_at,updated_at) VALUES(?,?,?,?,?)",
                       (key, self.second["job_id"], "live peer grant", store.now(), store.now()))
            original = intake.supersession.snapshot(db, self.first["job_id"])
        result = admit(self.db, self.first["job_id"], self.repo, self.root / "receipts", **self.scope("a"))
        self.assertEqual(result["status"], "owner-conflict")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(intake.supersession.snapshot(db, self.first["job_id"]), original)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM job_supersessions").fetchone()[0], 0)

    def test_review_cards_share_one_horizon_across_lanes(self):
        third = self.fixture.seed("third", "00000000-0000-4000-8000-000000000003")
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE planner_policy SET epoch_candidate_limit=1,horizon_epochs=2")
        self.finish(self.plan(self.first, "a"))
        self.finish(self.plan(self.second, "b"))
        with self.assertRaisesRegex(ValueError, "horizon"):
            self.plan(third, "a")
        self.assertEqual(self.admit(self.first, "a")["status"], "admitted")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(batch.card_capacity(db, lane_id="b", generation=1), 0)

    def test_one_lane_cannot_fill_both_pending_intake_slots(self):
        third = self.fixture.seed("third", "00000000-0000-4000-8000-000000000003")
        self.plan(self.first, "a")
        with self.assertRaisesRegex(ValueError, "pending intake review"):
            self.plan(third, "a")
        with self.assertRaisesRegex(ValueError, "pending intake review"):
            batch.enqueue(self.db, [third["job_id"]], self.base, self.repo, **self.scope("a"))
        self.plan(self.second, "b")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(batch.pending(db), 2)
            self.assertEqual(batch.pending(db, lane_id="a", generation=1), 1)
            self.assertEqual(batch.pending(db, lane_id="b", generation=1), 1)

    def test_batch_review_and_children_share_source_lane(self):
        plan = batch.enqueue(self.db, [self.first["job_id"], self.second["job_id"]],
                             self.base, self.repo, **self.scope("a"))
        with closing(store.connect(self.db)) as db:
            members = db.execute("SELECT m.* FROM lane_jobs m JOIN jobs j ON j.id=m.job_id WHERE j.kind='supervisor'").fetchall()
            self.assertEqual(len(members), 3)
            self.assertTrue(all(row["lane_id"] == "a" and row["generation"] == 1 and row["role"] == "review" for row in members))
            self.assertEqual(batch.pending(db, lane_id="a", generation=1), 1)
            self.assertEqual(lanes.job_membership(db, plan["job_id"])["lane_id"], "a")

    def test_batch_cannot_consume_source_from_other_lane(self):
        with closing(store.connect(self.db)) as db, db:
            lanes.bind_jobs(db, "a", 1, [self.first["job_id"]], self.owner, role="source")
        with self.assertRaises(ValueError):
            batch.enqueue(self.db, [self.second["job_id"], self.first["job_id"]], self.base, self.repo, **self.scope("b"))
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(lanes.job_membership(db, self.second["job_id"]))
            self.assertFalse(db.execute("SELECT 1 FROM card_worksets WHERE source_id=?", (self.second["job_id"],)).fetchone())
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE kind='supervisor'").fetchone()[0], 0)

    def test_cross_lane_dependency_requires_publication(self):
        dependent = {**self.first, "dependencies": [self.second["job_id"]]}
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(dependent), self.first["job_id"]))
            db.execute("INSERT INTO dependencies(job_id,dependency_id) VALUES(?,?)", (self.first["job_id"], self.second["job_id"]))
            lanes.bind_jobs(db, "b", 1, [self.second["job_id"]], self.owner)
        for status in ("verified-candidate", "investigated"):
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE jobs SET status=? WHERE id=?", (status, self.second["job_id"]))
            with self.subTest(status=status), self.assertRaisesRegex(ValueError, "unpublished dependency"):
                self.plan(self.first, "a")
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='promoted' WHERE id=?", (self.second["job_id"],))
        with self.assertRaisesRegex(ValueError, "absent from the pinned lane base"):
            self.plan(self.first, "a")

    def test_completed_investigation_evidence_survives_lane_intake(self):
        with closing(store.connect(self.db)) as db, db:
            research = {**self.second, "job_kind": "investigation"}
            db.execute("UPDATE jobs SET kind='investigation',status='investigated',job_json=? WHERE id=?",
                       (store.canonical_json(research), self.second["job_id"]))
            dependent = {**self.first, "dependencies": [self.second["job_id"]]}
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(dependent), self.first["job_id"]))
            db.execute("INSERT INTO dependencies VALUES(?,?)", (self.first["job_id"], self.second["job_id"]))
            before = intake.supersession.snapshot(db, self.second["job_id"])
            found = {item["source_id"]: item for item in intake.scan(db, self.base, self.repo, lane_id="a", generation=1)}
            self.assertEqual(found[self.first["job_id"]]["status"], "reviewable")
        plan = self.plan(self.first, "a")
        receipt = self.finish(plan)
        retained = receipt.read_bytes()
        outcome = self.admit(self.first, "a")
        self.assertEqual(outcome["status"], "admitted")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(intake.supersession.snapshot(db, self.second["job_id"]), before)
            job = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (outcome["job_id"],)).fetchone()[0])
            self.assertEqual(job["dependencies"], [self.second["job_id"]])
            lanes.require_dependencies(db, "a", 1, job)
        self.assertEqual(receipt.read_bytes(), retained)

    def test_duplicate_oracle_source_cannot_receive_another_lane_review(self):
        self.plan(self.first, "a")
        duplicate = {**self.first, "job_id": "fem-parsed-consumer-duplicate"}
        with closing(store.connect(self.db)) as db, db:
            stamp = store.now()
            db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                       "VALUES(?,'fem-wave','parsed-consumer','A',30,'needs_review',?,?,?)",
                       (duplicate["job_id"], store.canonical_json(duplicate), stamp, stamp))
            store.record_job_metadata(db, duplicate)
        with self.assertRaisesRegex(ValueError, "another workset"):
            self.plan(duplicate, "b")
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(lanes.job_membership(db, duplicate["job_id"]))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM card_worksets").fetchone()[0], 1)

    def test_source_pin_changes_reject_review_and_admission(self):
        plan = self.plan(self.first, "a")
        self.finish(plan)
        intake.collect(self.db, self.first["job_id"], self.repo, **self.scope("a"))
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE sources SET digest=? WHERE name='FEM'", ("b" * 64,))
            self.assertEqual(intake.scan(db, self.base, self.repo, lane_id="b", generation=1), [])
        with self.assertRaisesRegex(ValueError, "source pin"):
            self.plan(self.second, "b")
        with self.assertRaisesRegex(ValueError, "source pin"):
            admit(self.db, self.first["job_id"], self.repo, self.root / "receipts", **self.scope("a"))
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM job_supersessions").fetchone()[0], 0)

    def test_redelivery_retains_cancelled_attempt_and_joins_same_lane(self):
        from card_agent_workset_delivery import redeliver
        plan = self.plan(self.first, "a")
        with closing(store.connect(self.db)) as db, db:
            stamp = store.now()
            db.execute("UPDATE jobs SET status='needs_review' WHERE id=?", (plan["job_id"],))
            db.execute("INSERT INTO attempts(id,job_id,attempt_number,kind,stage,worker,base_commit,state_json,"
                "started_at,updated_at,finished_at) VALUES('cancelled',?,1,'supervisor','executor-failed','old-worker',?,?,?,?,?)",
                (plan["job_id"], self.base, store.canonical_json({"reason": "job lease expired"}), stamp, stamp, stamp))
            store.record_event(db, "attempt", "cancelled", "attempt-stage", {"from": "leased", "to": "executor-failed"})
            previous = dict(db.execute("SELECT * FROM attempts WHERE id='cancelled'").fetchone())
        with self.assertRaises(ValueError):
            redeliver(self.db, self.first["job_id"], self.base, reason="wrong lane", **self.scope("b"))
        result = redeliver(self.db, self.first["job_id"], self.base, reason="Retry cancelled transport", **self.scope("a"))
        with closing(store.connect(self.db)) as db:
            self.assertEqual(dict(db.execute("SELECT * FROM attempts WHERE id='cancelled'").fetchone()), previous)
            member = lanes.job_membership(db, result["review_job_id"])
            self.assertEqual((member["lane_id"], member["generation"], member["role"]), ("a", 1, "review"))
        with self.assertRaisesRegex(ValueError, "retry exhausted"):
            redeliver(self.db, self.first["job_id"], self.base, reason="Cannot reset delivery budget", **self.scope("a"))

    def test_legacy_refill_leaves_lane_worksets_untouched(self):
        plan = self.plan(self.first, "a")
        self.plan(self.second, "b")
        with closing(store.connect(self.db)) as db, db:
            stamp = store.now()
            db.execute("INSERT INTO attempts(id,job_id,attempt_number,kind,stage,worker,base_commit,state_json,"
                "started_at,updated_at,finished_at) VALUES('retained',?,1,'supervisor','executor-failed','old-worker',?,'{}',?,?,?)",
                (plan["job_id"], self.base, stamp, stamp, stamp))
            before = [tuple(row) for row in db.execute("SELECT * FROM jobs ORDER BY id")]
            worksets = [tuple(row) for row in db.execute("SELECT * FROM card_worksets ORDER BY source_id")]
            self.assertEqual(intake.scan(db, self.base, self.repo), [])
        cycle(self.db, self.base, self.repo, self.root / "receipts", owner=self.owner)
        with closing(store.connect(self.db)) as db:
            self.assertEqual([tuple(row) for row in db.execute("SELECT * FROM jobs ORDER BY id")], before)
            self.assertEqual([tuple(row) for row in db.execute("SELECT * FROM card_worksets ORDER BY source_id")], worksets)

    def test_different_pinned_bases_survive_parent_main_advance(self):
        first_plan = self.plan(self.first, "a")
        self.finish(first_plan)
        fixtures.output(("git", "checkout", "--detach", self.base), self.repo)
        fixtures.output(("git", "commit", "--allow-empty", "-m", "Accepted peer delivery"), self.repo)
        advanced = fixtures.output(("git", "rev-parse", "HEAD"), self.repo)
        with closing(store.connect(self.db)) as db, db:
            stamp = store.now()
            db.execute("INSERT INTO epochs(id,epoch_number,status,base_commit,delivery_commit,source_digests_json,"
                "workflow_versions_json,created_at,updated_at) VALUES('accepted',1,'completed',?,?,'{}','{}',?,?)",
                (self.base, advanced, stamp, stamp))
            db.execute("INSERT INTO epoch_builds(id,epoch_id,build_number,status,executor,branch,worktree,"
                "frozen_base,delivery_commit,started_at,updated_at) VALUES('green','accepted',1,'accepted','test','test','test',?,?,?,?)",
                (self.base, advanced, stamp, stamp))
            # B is still empty at its first admission boundary.
            db.execute("UPDATE pipeline_lanes SET base_commit=? WHERE id='b'", (advanced,))
            db.execute("UPDATE canary_runs SET current_base=?", (advanced,))
        second_plan = self.plan(self.second, "b", base=advanced)
        self.finish(second_plan)
        first_job = self.admit(self.first, "a")["job_id"]
        second_job = self.admit(self.second, "b")["job_id"]
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "a")["base_commit"], self.base)
            for job_id, expected in ((first_job, self.base), (second_job, advanced)):
                saved = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (job_id,)).fetchone()[0])
                self.assertEqual(saved["base_ref"], expected)
            original = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (self.second["job_id"],)).fetchone()[0])
            self.assertEqual(original["base_ref"], self.base)
