"""Fresh decisions become edits only through the ordinary atomic ownership gate."""

from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import copy
import json
import unittest
from unittest import mock

import card_agent_foundation_admission as admission
import card_agent_foundation_intake as fresh
import card_agent_foundation_intake_contract as contract
import card_agent_lanes as lanes
import card_agent_process as process
import card_agent_store as store
import card_agent_workset_batch as batch
import card_agent_workset_claim as claims
import card_agent_workset_refill as refill
from card_agent_epoch_checkpoint import artifact
from card_agent_review import digest
import test_card_agent_foundation_intake as fixtures


class FoundationAdmissionTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.FoundationIntakeTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        for key in ("db", "repo", "root", "base", "owner", "source", "second", "scope"):
            setattr(self, key, getattr(self.fixture, key))

    def admit(self, plan, **scope):
        return admission.admit(self.db, plan["job_id"], self.repo, self.root / "admissions", **(scope or self.scope))

    def planned(self):
        plan = self.fixture.enqueue()
        path = self.fixture.retain(plan)
        return plan, path

    def cycle(self):
        return refill.cycle(self.db, self.base, self.repo, self.root / "admissions",
                            owner=self.owner, lane_id="a", generation=1)

    def limit(self, cards):
        with closing(store.connect(self.db)) as db, db:
            config = json.loads(db.execute("SELECT config_json FROM canary_runs").fetchone()[0])
            config["max_cards"] = cards
            db.execute("UPDATE canary_runs SET config_json=?", (store.canonical_json(config),))

    def test_admission_preserves_planned_receipt_and_distinct_source_digests(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET automatic_edit_retries=1,automatic_validation_retries=1 WHERE id=?",
                       (self.source["job_id"],))
        plan, path = self.planned()
        original = path.read_bytes()
        outcome = self.admit(plan)
        self.assertEqual(outcome["status"], "admitted")
        self.assertEqual(self.admit(plan)["status"], "already-admitted")
        with closing(store.connect(self.db)) as db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (outcome["job_id"],)).fetchone()
            entry = claims.workset(db, row["id"])
            receipt = json.loads(artifact(db, outcome["receipt_digest"]).read_text())
            self.assertTrue(claims.proof(db, entry, row))
            self.assertEqual(receipt["decision"], "planned")
            self.assertTrue(receipt["implementation_authorized"])
            self.assertEqual(receipt["review_source_digest"], contract.context(plan)[0]["source_digest"])
            self.assertEqual(receipt["supersession_source_digest"], entry["source_digest"])
            self.assertNotEqual(receipt["review_source_digest"], receipt["supersession_source_digest"])
            self.assertEqual((row["automatic_edit_retries"], row["automatic_validation_retries"]), (1, 1))
            job = json.loads(row["job_json"])
            self.assertEqual(job["base_ref"], self.base)
            self.assertEqual(job["execution_profile"], "astra-implement")
            self.assertEqual(set(job["path_grant"]["exact"]), set(self.source["path_grant"]["exact"]))
            self.assertEqual(lanes.job_membership(db, row["id"])["role"], "work")
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.source["job_id"],)).fetchone()[0], "superseded")
            self.assertEqual(db.execute("SELECT COUNT(*) FROM claims WHERE job_id=?", (row["id"],)).fetchone()[0],
                             len(store.job_requirement_rows(job)))
        self.assertEqual(path.read_bytes(), original)
        with self.assertRaisesRegex(ValueError, "terminal park"):
            self.fixture.enqueue(self.fixture.foundation(self.second))

    def test_finished_review_reserves_capacity_and_blocks_freeze_until_admitted(self):
        self.limit(1)
        plan = self.fixture.enqueue()
        with closing(store.connect(self.db)) as db:
            global_before = batch.card_capacity(db)
            self.assertEqual(batch.card_capacity(db, lane_id="a", generation=1), 0)
            self.assertEqual(batch.lane_cohort(db, "a", 1)["reserved_cards"], 1)
        self.fixture.retain(plan)
        with closing(store.connect(self.db)) as db:
            self.assertIsNotNone(batch.cohort_pending(db, "a", 1))
            self.assertEqual(batch.card_capacity(db), global_before)
        self.assertEqual(self.admit(plan)["status"], "admitted")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(batch.card_capacity(db), global_before)
            self.assertEqual(batch.lane_cohort(db, "a", 1)["reserved_cards"], 1)

    def test_pending_review_reserves_the_shared_horizon_against_another_lane(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE planner_policy SET epoch_candidate_limit=1,horizon_epochs=1")
        self.fixture.enqueue()
        other = self.fixture.foundation(self.second)
        with self.assertRaisesRegex(ValueError, "card budget"):
            self.fixture.enqueue(other, **{**self.scope, "lane_id": "b"})
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(lanes.job_membership(db, other["job_id"]))
            self.assertEqual(len(fresh.records(db)), 1)

    def test_admitted_foundation_uses_existing_trusted_editor_readiness(self):
        plan, _ = self.planned()
        outcome = self.admit(plan)
        self.fixture.open_dispatch()
        with closing(store.connect(self.db)) as db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (outcome["job_id"],)).fetchone()
            self.assertTrue(claims.ready(db, row, self.owner))

    def test_unicode_source_receipt_uses_the_exact_review_digest_bytes(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET failure_reason=? WHERE id=?", ("Preserve the owner’s history — café 🧙", self.source["job_id"]))
        plan, path = self.planned()
        with closing(store.connect(self.db)) as db:
            header, snapshot = contract.context(plan)
            source_path = artifact(db, header["source_digest"])
            self.assertEqual(store.sha256(source_path), digest(snapshot))
            self.assertEqual(json.loads(source_path.read_bytes()), snapshot)
            self.assertIn(b"\\u2019", source_path.read_bytes())
        receipt = path.read_bytes()
        self.assertEqual(self.admit(plan)["status"], "admitted")
        self.assertEqual(path.read_bytes(), receipt)

    def test_repeated_preparation_preserves_old_staging_and_registered_receipts(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET failure_reason=? WHERE id=?", ("The owner’s retained source", self.source["job_id"]))
            plan = fresh.packet(db, self.source["job_id"], "a", 1, self.owner, self.repo)
            header, snapshot = contract.context(plan)
        directory = self.root / "fresh"
        directory.mkdir()
        old_path = directory / (header["source_digest"] + "-foundation-source.json")
        old_bytes = store.canonical_json(snapshot).encode()
        old_path.write_bytes(old_bytes)
        self.assertNotEqual(store.sha256(old_path), header["source_digest"])
        # Reproduce a retained but unregistered staging file from the old code.
        actual = self.fixture.enqueue()
        self.assertEqual(actual, plan)
        with closing(store.connect(self.db)) as db:
            registered = dict(db.execute("SELECT * FROM artifacts WHERE digest=?", (header["source_digest"],)).fetchone())
        self.assertEqual(self.fixture.enqueue(), actual)
        self.assertEqual(old_path.read_bytes(), old_bytes)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(dict(db.execute("SELECT * FROM artifacts WHERE digest=?", (header["source_digest"],)).fetchone()), registered)
            self.assertEqual(len(fresh.records(db)), 1)

    def test_existing_registered_source_receipt_keeps_its_original_path(self):
        plan = self.fixture.enqueue()
        header, snapshot = contract.context(plan)
        original_path = self.root / "fresh" / (header["source_digest"] + "-foundation-source.json")
        original_path.write_text(store.canonical_json(snapshot))
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE artifacts SET uri=? WHERE digest=?", (str(original_path), header["source_digest"]))
            registered = dict(db.execute("SELECT * FROM artifacts WHERE digest=?", (header["source_digest"],)).fetchone())
        self.assertEqual(self.fixture.enqueue(), plan)
        self.fixture.retain(plan)
        self.assertEqual(self.fixture.collect(plan)["status"], "reassessed")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(dict(db.execute("SELECT * FROM artifacts WHERE digest=?", (header["source_digest"],)).fetchone()), registered)

    def test_repeated_enqueue_failure_retains_one_visible_lane_diagnostic(self):
        with closing(store.connect(self.db)) as db, db:
            lanes.bind_jobs(db, "b", 1, [self.second["job_id"]], self.owner, role="source")
        with mock.patch.object(fresh, "enqueue", side_effect=ValueError("foundation source receipt differs from packet")):
            for _ in range(2):
                self.assertEqual(self.cycle()["status"], "waiting-intake-capacity")
        with closing(store.connect(self.db)) as db:
            events = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id='a' "
                                "AND event_type='lane-intake-enqueue-blocked'").fetchall()
            self.assertEqual(len(events), 1)
            self.assertEqual(json.loads(events[0][0])["source_ids"], [self.source["job_id"]])
            self.assertEqual(json.loads(events[0][0])["generation"], 1)
            self.assertEqual(lanes.lane(db, "a")["pause_reason"], "")
            self.assertEqual(fresh.records(db), [])

    def test_park_keeps_history_and_card_charge_then_refill_admits_one_new_foundation(self):
        plan = self.fixture.enqueue()
        self.fixture.retain(plan, self.fixture.receipt(plan, self.fixture.result("park")))
        with closing(store.connect(self.db)) as db:
            capacity = batch.card_capacity(db)
        self.assertEqual(self.admit(plan)["decision"], "park")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(batch.card_capacity(db), capacity + 1)
            self.assertEqual(batch.lane_cohort(db, "a", 1)["reserved_cards"], 1)
            self.assertIsNone(batch.cohort_pending(db, "a", 1))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM job_supersessions").fetchone()[0], 0)
            before = fresh.source_snapshot(db, self.source["job_id"], self.base, self.repo)
            review_before = tuple(db.execute("SELECT job_json,result_json FROM jobs WHERE id=?", (plan["job_id"],)).fetchone())
        other = self.fixture.foundation(self.second)
        next_cycle = self.cycle()
        self.assertEqual(next_cycle["status"], "admitting")
        self.assertEqual(next_cycle["reserved_cards"], 2)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(len(fresh.records(db)), 2)
            next_plan = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (next_cycle["review_job_id"],)).fetchone()[0])
        self.fixture.source = other
        self.fixture.retain(next_plan)
        self.cycle()
        with closing(store.connect(self.db)) as db:
            self.assertEqual(fresh.source_snapshot(db, self.source["job_id"], self.base, self.repo), before)
            self.assertEqual(tuple(db.execute("SELECT job_json,result_json FROM jobs WHERE id=?", (plan["job_id"],)).fetchone()), review_before)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM card_worksets WHERE implementation_job_id IS NOT NULL").fetchone()[0], 1)
            self.assertEqual(batch.lane_cohort(db, "a", 1)["reserved_cards"], 2)

    def test_current_owner_conflict_never_partially_admits_and_same_decision_can_resume(self):
        plan, path = self.planned()
        retained = path.read_bytes()
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO owner_reservations(claim_key,owner,reason,created_at,updated_at) "
                "VALUES('serialization:semantic-hash',?,'peer grant',?,?)", (self.second["job_id"], store.now(), store.now()))
        self.assertEqual(self.admit(plan)["status"], "owner-conflict")
        with closing(store.connect(self.db)) as db, db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM card_worksets").fetchone()[0], 0)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM job_supersessions").fetchone()[0], 0)
            self.assertTrue(fresh.records(db)[0]["outstanding"])
            db.execute("DELETE FROM owner_reservations WHERE claim_key='serialization:semantic-hash'")
        self.assertEqual(self.admit(plan)["status"], "admitted")
        self.assertEqual(path.read_bytes(), retained)

    def test_shared_claim_race_admits_only_one_of_two_lane_foundations(self):
        first, _ = self.planned()
        second_source = self.fixture.foundation(self.second)
        second = self.fixture.enqueue(second_source, **{**self.scope, "lane_id": "b"})
        result = self.fixture.result()
        result["assignment"] = {key: copy.deepcopy(second_source[key]) for key in result["assignment"]}
        self.fixture.retain(second, self.fixture.receipt(second, result))
        with ThreadPoolExecutor(max_workers=2) as pool:
            results = list(pool.map(lambda pair: self.admit(pair[0], **{**self.scope, "lane_id": pair[1]}),
                                    [(first, "a"), (second, "b")]))
        self.assertEqual(sum(row["status"] == "admitted" for row in results), 1)
        for (plan, lane_id), outcome in zip([(first, "a"), (second, "b")], results):
            if outcome["status"] != "admitted":
                self.assertIn(outcome["status"], {"waiting", "owner-conflict"})
                self.assertEqual(self.admit(plan, **{**self.scope, "lane_id": lane_id})["status"], "owner-conflict")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM job_supersessions").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM claims WHERE claim_key='serialization:semantic-hash'").fetchone()[0], 1)

    def test_wrong_scope_stale_source_or_forged_receipt_never_admits(self):
        plan, _ = self.planned()
        for change in ({"lane_id": "b"}, {"generation": 2}, {"authority": "other"}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                self.admit(plan, **{**self.scope, **change})
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET failure_reason='new source history' WHERE id=?", (self.source["job_id"],))
        with self.assertRaisesRegex(ValueError, "stale"):
            self.admit(plan)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM job_supersessions").fetchone()[0], 0)

    def test_separate_admission_receipt_is_required_by_existing_claim_proof(self):
        plan, _ = self.planned()
        outcome = self.admit(plan)
        with closing(store.connect(self.db)) as db, db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (outcome["job_id"],)).fetchone()
            entry = claims.workset(db, row["id"])
            db.execute("UPDATE events SET event_type='tampered' WHERE event_type=?", (admission.ADMITTED,))
            self.assertFalse(claims.proof(db, entry, row))

    def test_receipt_failure_rolls_back_supersession_claims_and_new_job(self):
        plan, _ = self.planned()
        original = store.register_artifact
        def fail(db, path, kind):
            if str(path).endswith("-foundation-admission.json"):
                raise OSError("receipt disk failed")
            return original(db, path, kind)
        with mock.patch.object(store, "register_artifact", side_effect=fail), self.assertRaises(OSError):
            self.admit(plan)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM job_supersessions").fetchone()[0], 0)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM card_worksets").fetchone()[0], 0)
            self.assertTrue(fresh.records(db)[0]["outstanding"])
        self.assertEqual(self.admit(plan)["status"], "admitted")

    def test_refill_discovers_then_collects_through_existing_intake_cycle(self):
        # Keep the other source assigned to B, so A must discover its foundation.
        with closing(store.connect(self.db)) as db, db:
            lanes.bind_jobs(db, "b", 1, [self.second["job_id"]], self.owner, role="source")
            lanes.pause_lane(db, "b", 1, "peer foundation blocked", self.owner)
            peer = lanes.lane(db, "b")
        first = self.cycle()
        with closing(store.connect(self.db)) as db:
            plan = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (first["review_job_id"],)).fetchone()[0])
        self.assertEqual(plan["contract"], contract.CONTRACT)
        self.fixture.retain(plan)
        self.cycle()
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM card_worksets WHERE source_id=?", (self.source["job_id"],)).fetchone()[0], "admitted")
            self.assertEqual(lanes.lane(db, "b"), peer)

    def test_investigation_evidence_dependency_survives_actual_admission(self):
        with closing(store.connect(self.db)) as db, db:
            source = copy.deepcopy(self.source)
            source["dependencies"] = [self.second["job_id"]]
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(source), source["job_id"]))
            db.execute("INSERT INTO dependencies VALUES(?,?)", (source["job_id"], self.second["job_id"]))
            db.execute("UPDATE jobs SET kind='investigation',status='investigated' WHERE id=?", (self.second["job_id"],))
        self.fixture.source = source
        plan, _ = self.planned()
        self.assertEqual(self.admit(plan)["status"], "admitted")

    def test_git_preparation_never_holds_the_shared_writer(self):
        run = process.bounded_run
        checked = []
        def outside_writer(command, *args, **kwargs):
            if command[0] == "git":
                with closing(store.connect(self.db)) as db:
                    db.execute("PRAGMA busy_timeout=0")
                    db.execute("BEGIN IMMEDIATE")
                    db.rollback()
                checked.append(command)
            return run(command, *args, **kwargs)
        with mock.patch.object(process, "bounded_run", side_effect=outside_writer):
            plan, _ = self.planned()
            self.assertEqual(self.admit(plan)["status"], "admitted")
        self.assertGreater(len(checked), 3)

    def test_relevant_source_race_defers_without_spending_or_admitting(self):
        plan, _ = self.planned()
        prepare = fresh.prepare_collect
        def change(*args, **kwargs):
            prepared = prepare(*args, **kwargs)
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE jobs SET failure_reason='concurrent source change' WHERE id=?", (self.source["job_id"],))
            return prepared
        with mock.patch.object(fresh, "prepare_collect", side_effect=change):
            self.assertEqual(self.admit(plan)["status"], "waiting")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM job_supersessions").fetchone()[0], 0)
            self.assertTrue(fresh.records(db)[0]["outstanding"])
        with self.assertRaisesRegex(ValueError, "stale"):
            self.admit(plan)

    def test_peer_progress_between_preparation_and_commit_does_not_stale_decision(self):
        plan, _ = self.planned()
        prepare = fresh.prepare_collect
        def progress(*args, **kwargs):
            prepared = prepare(*args, **kwargs)
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE jobs SET updated_at='2099-01-01' WHERE id=?", (self.second["job_id"],))
                db.execute("UPDATE canary_runs SET completed_epochs=1,updated_at='2099-01-01'")
                db.execute("INSERT INTO claims VALUES('path:crates/vizier-magic/src/peer-only.rs',?,'path')", (self.second["job_id"],))
                store.record_event(db, "lane", "b", "peer-heartbeat", {})
            return prepared
        with mock.patch.object(fresh, "prepare_collect", side_effect=progress):
            self.assertEqual(self.admit(plan)["status"], "admitted")


class FoundationContinuationTests(unittest.TestCase):
    def setUp(self):
        import test_card_agent_lane_continuation as continuation_fixtures
        self.fixture = continuation_fixtures.LaneContinuationTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)

    def source(self):
        value = self.fixture.source()
        helper = fixtures.FoundationIntakeTests()
        helper.db = self.fixture.db
        return helper.foundation(value)

    def test_published_lane_discovers_a_fresh_serialized_foundation_for_next_cohort(self):
        self.fixture.publish()
        self.source()
        with closing(store.connect(self.fixture.db)) as db:
            peer = lanes.lane(db, "b")
        self.assertEqual(self.fixture.advance()["status"], "next-cohort")
        with closing(store.connect(self.fixture.db)) as db:
            self.assertEqual(lanes.lane(db, "b"), peer)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM card_worksets").fetchone()[0], 0)

    def test_owner_conflict_is_waiting_not_permanent_foundation_exhaustion(self):
        self.fixture.publish()
        self.source()
        with closing(store.connect(self.fixture.db)) as db, db:
            db.execute("INSERT INTO owner_reservations(claim_key,owner,reason,created_at,updated_at) "
                "VALUES('serialization:semantic-hash','paused-peer','retained owner',?,?)", (store.now(), store.now()))
        self.assertEqual(self.fixture.advance()["status"], "waiting-next-cohort")


if __name__ == "__main__":
    unittest.main()
