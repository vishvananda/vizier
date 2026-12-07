"""Empty planning cohorts retain real publication ancestry and all spent work."""

from contextlib import closing
import copy
import json
from pathlib import Path
import unittest
from unittest import mock

import test_card_agent_lane_source_admission as fixtures
import card_agent_foundation_intake as foundation
import card_agent_lane_empty_admission as empty
import card_agent_lane_generation as generation
import card_agent_lane_packet_admission as packets
import card_agent_lane_packet_policy as policy
import card_agent_lane_publication as publication
import card_agent_workset_claim as claims
import card_agent_workset_dispatch as dispatch
import card_agent_workset_refill as refill
from card_agent_lane_source_admission import adoption, continuation, lanes, store
from card_agent_workset_batch import lane_cohort


class EmptyAdmissionTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.SourceAdmissionTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        for name in ("db", "repo", "root", "owner", "snapshot", "approval"):
            setattr(self, name, getattr(self.fixture, name))
        self.base = self.fixture.fixture.target
        self.source = copy.deepcopy(self.fixture.fixture.job)
        self.source.update(job_id="empty-source", job_kind="typed-foundation", route="B",
                           execution_profile="astra-implement", delivery_scope="engine-local")
        self.source["cards"] = [{**self.source["cards"][0], "oracle_id": "70000000-0000-4000-8000-000000000001", "name": "Empty — source"}]
        self.source["claims"]["serialized_boundaries"] = ["semantic-hash"]
        self.source["claims"]["semantic"] = ["foundation.fixture"]
        self.source["evidence"].update(foundation_cases=["foundation.05-effects.test"],
            compiler_tests=["vizier-content-magic-compiler::tests::foundation"],
            roundtrip_tests=["vizier-content-magic-compiler::tests::foundation_roundtrip"],
            runtime_tests=["vizier-magic::tests::foundation"])
        with closing(store.connect(self.db)) as db, db:
            config = json.loads(db.execute("SELECT config_json FROM canary_runs WHERE id=?", (self.owner,)).fetchone()[0])
            config["workflow_commit"] = foundation.git(self.repo, "rev-parse", "HEAD")
            db.execute("UPDATE canary_runs SET config_json=? WHERE id=?", (store.canonical_json(config), self.owner))
            card = self.source["cards"][0]
            db.execute("INSERT INTO card_identities(oracle_id,name,implementation_status,created_at,updated_at) VALUES(?,?,'blocked',?,?)",
                       (card["oracle_id"], card["name"], store.now(), store.now()))
            fixtures.coordinator.insert_job(db, "drk-wave", self.source)
            db.execute("DELETE FROM claims WHERE job_id=?", (self.source["job_id"],))
            db.execute("UPDATE jobs SET status='needs_review' WHERE id=?", (self.source["job_id"],))
        with mock.patch.object(foundation, "discover", return_value=[{"source_id": self.source["job_id"],
                "status": "reviewable", "cards": ["Fixture source"]}]):
            result = continuation.advance(self.db, "a", 1, self.owner, self.repo)
        self.assertEqual(result["status"], "next-cohort")
        self.review = foundation.enqueue(self.db, self.source["job_id"], self.repo, self.root / "foundation",
                                        authority=self.owner, lane_id="a", generation=2)
        with mock.patch.object(dispatch.Dispatcher, "run"):
            self.enterContext(dispatch.running(self.db, None, self.base, self.root / "state", 6,
                authority=self.owner, repo=self.repo, lane_id="a", generation=2))
        with mock.patch.object(claims, "ROOT", self.repo):
            job = fixtures.coordinator.claim_job(self.db, "reviewer", None, 3600, authority=self.owner,
                lane_id="a", generation=2, job_ids=[self.review["job_id"]],
                execution_profile="astra-supervise")
        self.assertIsNotNone(job)
        self.attempt = "empty-review-attempt"
        store.start_attempt(self.db, self.review["job_id"], "reviewer", self.attempt,
                            kind="supervisor", base_commit=self.base)
        from card_agent_profiles import invocation
        with closing(store.connect(self.db)) as db, db:
            store.update_attempt_in_transaction(
                db, self.attempt, "editing", invocation("astra-supervise")
            )
        fixtures.coordinator.fail_job(self.db, self.review["job_id"], "reviewer",
            "executor exited 2; retained /fixture/" + self.attempt, self.attempt)

    def plan(self):
        return empty.plan(self.db, self.repo, self.snapshot, lane_id="a", generation=2,
                          authority=self.owner, approval=self.approval)

    def state(self):
        return self.fixture.state()

    def rows(self):
        with closing(store.connect(self.db)) as db:
            return {table: [dict(row) for row in db.execute("SELECT * FROM " + table)] for table in
                    ("jobs", "attempts", "lane_jobs", "lane_epochs", "epochs", "candidates", "validations")}

    def test_real_claims_preserve_history_live_peer_and_close_exact_packet(self):
        peer = self.fixture.peer()
        before = self.state()
        original_rows = self.rows()
        manifest = self.plan()
        self.assertEqual(self.state(), before)
        with closing(store.connect(self.db)) as db:
            old = lanes.lane(db, "a")
            spent = lane_cohort(db, "a", 2)
            budget = continuation.budget(db, self.owner)
            parent_before = dict(db.execute("SELECT * FROM canary_runs WHERE id=?", (self.owner,)).fetchone())
        self.assertEqual(spent["reserved_cards"], 1)
        store.renew_lease(self.db, "job", peer["job_id"], "peer-worker", 3600,
                          authority=self.owner, attempt_id="peer-attempt")
        result = empty.apply(self.db, manifest)
        self.assertEqual((result["generation"], result["card_count"]), (3, 8))
        after = self.rows()
        for table in ("jobs", "attempts", "lane_jobs", "lane_epochs", "epochs", "candidates", "validations"):
            for row in original_rows[table]:
                if table == "jobs" and row["id"] == peer["job_id"] or table == "attempts" and row["id"] == "peer-attempt":
                    continue
                self.assertIn(row, after[table])
        with closing(store.connect(self.db)) as db:
            self.assertEqual(dict(db.execute("SELECT * FROM canary_runs WHERE id=?", (self.owner,)).fetchone()), parent_before)
            self.assertEqual(continuation.budget(db, self.owner)["allocated_epochs"], budget["allocated_epochs"] + 1)
            self.assertEqual(lane_cohort(db, "a", 3)["status"], "cohort-exhausted")
            receipts = packets._source_receipts(db, self.db, lanes.lane(db, "a"), ["TST"])
            self.assertEqual(len(receipts), 1)
        self.assertEqual(generation.advanced(self.db, self.owner, old)["generation"], 3)
        stable = self.state()
        self.assertEqual(empty.apply(self.db, manifest)["status"], "already-admitted")
        self.assertEqual(self.state(), stable)
        with mock.patch.object(foundation, "discover", side_effect=AssertionError("sealed packet rediscovered legacy work")):
            refill.refill_lane(self.db, self.base, self.repo, owner=self.owner, lane_id="a", generation=3)
        for i, job_id in enumerate(result["job_ids"]):
            claimed = fixtures.coordinator.claim_job(self.db, f"fresh-{i}", None, 3600, authority=self.owner,
                lane_id="a", generation=3, job_ids=[job_id], base_commit=self.base)
            self.assertEqual(claimed["job_id"], job_id)
            store.start_attempt(self.db, job_id, f"fresh-{i}", f"fresh-attempt-{i}",
                                kind=claimed["job_kind"], base_commit=self.base)

    def test_late_claim_or_enqueue_race_rolls_back_without_charge(self):
        manifest = self.plan()
        original = empty.plan
        for mutation in ("UPDATE jobs SET status='queued' WHERE id='" + self.review["job_id"] + "'",
                         "INSERT INTO dependencies VALUES('empty-source','unregistered-dependency')",
                         "INSERT INTO owner_reservations VALUES('oracle:30000000-0000-4000-8000-000000000001','peer','held',NULL,'now','now')"):
            with self.subTest(mutation=mutation):
                def race(*args, **kwargs):
                    result = original(*args, **kwargs)
                    with closing(store.connect(self.db)) as db, db:
                        db.execute(mutation)
                    return result
                with mock.patch.object(empty, "plan", side_effect=race), self.assertRaises(ValueError):
                    empty.apply(self.db, manifest)
                with closing(store.connect(self.db)) as db, db:
                    self.assertEqual(lanes.lane(db, "a")["generation"], 2)
                    self.assertFalse(db.execute("SELECT 1 FROM events WHERE event_type=?", (empty.CLOSED,)).fetchone())
                    db.execute("UPDATE jobs SET status='failed' WHERE id=?", (self.review["job_id"],))
                    db.execute("DELETE FROM owner_reservations WHERE owner='peer'")
                    db.execute("DELETE FROM dependencies WHERE job_id='empty-source'")

    def test_live_review_candidate_ownership_retirement_and_missing_receipt_reject(self):
        mutations = [
            ("UPDATE jobs SET status='queued' WHERE id=?", (self.review["job_id"],)),
            ("UPDATE attempts SET finished_at=NULL WHERE id=?", (self.attempt,)),
            ("UPDATE jobs SET candidate_json='{}' WHERE id=?", (self.source["job_id"],)),
            ("INSERT INTO claims VALUES('path:owned',?,'path')", (self.source["job_id"],)),
            ("UPDATE lane_publications SET receipt_digest=NULL WHERE status='published'", ()),
            ("UPDATE canary_runs SET current_base=? WHERE id=?", (self.fixture.fixture.base, self.owner)),
            ("UPDATE queue_control SET leasing_paused=1", ()),
            ("UPDATE events SET payload_json='{}' WHERE event_type='job-failed' AND entity_id=?", (self.review["job_id"],)),
        ]
        from card_agent_lane_retirement import APPLIED
        mutations.append(("INSERT INTO events(entity_type,entity_id,event_type,payload_json,created_at) VALUES('lane','a',?,'{}','now')", (APPLIED,)))
        for sql, args in mutations:
            with self.subTest(sql=sql), closing(store.connect(self.db)) as db:
                db.execute("SAVEPOINT rejection")
                db.execute(sql, args)
                with self.assertRaises(ValueError):
                    empty.boundary(db, "a", 2, self.owner, ["TST"])
                db.execute("ROLLBACK TO rejection")

    def test_changed_snapshot_catalog_manifest_and_global_capacity_reject(self):
        manifest = self.plan()
        changed = copy.deepcopy(manifest)
        changed["inputs"]["source_digest"] = "f" * 64
        with self.assertRaisesRegex(ValueError, "plan changed"):
            empty.apply(self.db, changed)
        self.snapshot.write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "snapshot differs"):
            empty.apply(self.db, manifest)

    def test_shared_card_horizon_remains_global(self):
        self.fixture.peer(17)
        manifest = self.plan()
        before = self.state()
        with self.assertRaisesRegex(ValueError, "horizon"):
            empty.apply(self.db, manifest)
        self.assertEqual(self.state(), before)

    def terminal_receipt(self, decision):
        import card_agent_foundation_intake_contract as contract
        import card_agent_supervisor_contract as supervisor
        from card_agent_profiles import lane_receipt
        from card_agent_review import digest
        header, _ = contract.context(self.review)
        result = {"decision": decision, "summary": "Retained source decision — no retry.",
                  "assignment": None, "compatibility": None}
        if decision == "planned":
            result["assignment"] = {key: copy.deepcopy(self.source[key]) for key in supervisor.ASSIGNMENT_FIELDS}
            result["compatibility"] = {"strategy": "unchanged", "boundaries": ["semantic-hash"],
                "reason": "Retain existing serialization.", "tests": {group: ["vizier-magic::tests::foundation"]
                    for group in ("hash", "checkpoint", "replay", "compatibility")}}
        contract.parse_result(result, self.review)
        receipt = {"policy": contract.POLICY, "job_digest": digest(self.review), "commit": self.base,
            "tree": header["tree_binding"]["target_tree"], "workflow_commit": header["workflow_commit"],
            "execution": lane_receipt("astra-supervise"), "result": result}
        path = self.root / "terminal-foundation-review.json"
        path.write_text(json.dumps(receipt))
        with closing(store.connect(self.db)) as db, db:
            checksum = store.register_artifact(db, path, "application/json")
            db.execute("UPDATE jobs SET status='investigated',result_json=?,failure_reason=NULL WHERE id=?",
                       (store.canonical_json(receipt), self.review["job_id"]))
            db.execute("UPDATE attempts SET stage='investigated' WHERE id=?", (self.attempt,))
            db.execute("UPDATE events SET event_type='fixture-unused-failure' WHERE entity_id=? AND event_type='job-failed'", (self.review["job_id"],))
            store.record_event(db, "job", self.review["job_id"], "supervisor-finished", {"artifact_digest": checksum})

    def test_completed_planned_review_and_blocked_plan_are_not_empty(self):
        self.terminal_receipt("planned")
        with self.assertRaisesRegex(ValueError, "unresolved review"):
            self.plan()
        with closing(store.connect(self.db)) as db, db:
            store.record_event(db, "job", self.review["job_id"], foundation.BLOCKED, {"reason": "assignment blocked"})
        with self.assertRaisesRegex(ValueError, "planned or unresolved"):
            self.plan()

    def test_completed_unicode_park_keeps_original_collected_digest(self):
        self.terminal_receipt("park")
        foundation.collect(self.db, self.review["job_id"], self.repo, authority=self.owner, lane_id="a", generation=2)
        manifest = self.plan()
        self.assertEqual(empty.apply(self.db, manifest)["generation"], 3)

    def test_pending_source_refresh_rejects_without_a_source_candidate(self):
        with closing(store.connect(self.db)) as db, db:
            stamp = store.now()
            db.execute("INSERT INTO refresh_requests(id,epoch_id,candidate_id,job_id,new_base,classification,context_json,status,created_at,updated_at) "
                "VALUES('old-source-refresh',?,?,?,?,'fixture','{}','pending',?,?)",
                (self.fixture.fixture.epoch_id, self.fixture.fixture.candidate_id, self.source["job_id"], self.base, stamp, stamp))
        with self.assertRaisesRegex(ValueError, "retains candidate"):
            self.plan()

    def test_budget_exhaustion_and_injected_receipt_failure_keep_old_charge(self):
        manifest = self.plan()
        real = store.record_event
        def crash(db, entity, identity, kind, payload):
            if kind == empty.sources.EVENT:
                raise OSError("fixture admission receipt failure")
            return real(db, entity, identity, kind, payload)
        before = self.state()
        with mock.patch.object(store, "record_event", side_effect=crash), self.assertRaises(OSError):
            empty.apply(self.db, manifest)
        self.assertEqual(self.state(), before)
        with closing(store.connect(self.db)) as db, db:
            budget = continuation.budget(db, self.owner)
            db.execute("UPDATE canary_runs SET target_epochs=?", (budget["allocated_epochs"],))
            value = json.loads(db.execute("SELECT payload_json FROM events WHERE event_type=?", (continuation.BUDGET,)).fetchone()[0])
            value["target_epochs"] = budget["allocated_epochs"]
            db.execute("UPDATE events SET payload_json=? WHERE event_type=?", (json.dumps(value), continuation.BUDGET))
        with self.assertRaisesRegex(ValueError, "budget is exhausted"):
            self.plan()

    def test_generation_recognition_rejects_missing_or_forged_closure(self):
        manifest = self.plan()
        with closing(store.connect(self.db)) as db:
            saved = lanes.lane(db, "a")
        empty.apply(self.db, manifest)
        for sql in ("UPDATE events SET event_type='missing-empty-closure' WHERE event_type='" + empty.CLOSED + "'",
                    "UPDATE events SET payload_json=json_set(payload_json,'$.publication_credit',1) WHERE event_type='" + empty.CLOSED + "'",
                    "UPDATE jobs SET status='queued' WHERE id='" + self.review["job_id"] + "'",
                    "UPDATE attempts SET state_json='{}' WHERE id='" + self.attempt + "'",
                    "UPDATE events SET payload_json=json_set(payload_json,'$.card_count',9) WHERE event_type='" + empty.sources.EVENT + "'"):
            with self.subTest(sql=sql), closing(store.connect(self.db)) as db, db:
                db.execute("SAVEPOINT corrupt")
                db.execute(sql)
                current = lanes.lane(db, "a")
                value = json.loads(db.execute("SELECT payload_json FROM events WHERE event_type=? AND json_extract(payload_json,'$.generation')=3",
                                             (continuation.RESERVED,)).fetchone()[0])
                with self.assertRaises(ValueError):
                    empty.require_transition(db, self.db, self.owner, saved, current, value)
                db.execute("ROLLBACK TO corrupt")


if __name__ == "__main__":
    unittest.main()
