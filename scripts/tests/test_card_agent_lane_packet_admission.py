"""Repeated bounded cohorts retain old Oracle histories and source approvals."""

from contextlib import closing
import copy
import json
import subprocess
import sys
import unittest
from unittest import mock

import test_card_agent_lane_source_admission as fixtures
import card_agent_lane_packet_admission as packets
from card_agent_lane_packet_admission import sources, store, lanes, continuation, publication


class FreshPacketTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.SourceAdmissionTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo, self.root, self.owner = self.fixture.db, self.fixture.repo, self.fixture.root, self.fixture.owner
        self.approval = {"sets": ["TST"], "max_cards": 4, "approved_by": "fixture-owner", "reason": "One further bounded cohort."}
        initial = {**self.fixture.approval, "job_ids": ["tst-parsed-01"], "max_cards": 4}
        sources.apply(self.db, self.fixture.plan(approval=initial))
        with closing(store.connect(self.db)) as db, db:
            # Preserve a failed first packet's full history and claims. A
            # disjoint selected candidate still publishes this settled cohort.
            db.execute("UPDATE jobs SET status='needs_review',automatic_edit_retries=1 WHERE id='tst-parsed-01'")
        self.base = self.publish_generation()

    def publish_generation(self):
        original = self.fixture.fixture
        helpers = fixtures.fixtures.publication.helpers
        base = original.target
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO waves(id,set_code,base_commit,green_base,created_at) VALUES('second-wave','DRK',?,1,?)", (base, store.now()))
        freeze = helpers.epoch.freeze_epoch
        def scoped(*args, **kwargs):
            with closing(store.connect(self.db)) as db, db:
                row = db.execute("SELECT j.* FROM jobs j JOIN candidates c ON c.job_id=j.id WHERE c.id=?", (kwargs["candidate_ids"][0],)).fetchone()
                for key, kind in store.job_requirement_rows(json.loads(row["job_json"])):
                    db.execute("INSERT INTO claims(claim_key,job_id,claim_kind) VALUES(?,?,?)", (key, row["id"], kind))
                lanes.bind_jobs(db, "a", 2, [row["id"]], self.owner)
            return freeze(*args, **kwargs, lane_id="a", generation=2, authority=self.owner)
        with mock.patch.object(helpers.epoch, "freeze_epoch", side_effect=scoped):
            build, target, _ = original.fixture.seed_delivery("second", base, "DRK", helpers.ORACLES[1])
        with closing(store.connect(self.db)) as db, db:
            epoch = db.execute("SELECT epoch_id FROM epoch_builds WHERE id=?", (build,)).fetchone()[0]
            candidate = db.execute("SELECT candidate_id FROM epoch_candidates WHERE epoch_id=?", (epoch,)).fetchone()[0]
            db.execute("UPDATE candidates SET status='verified' WHERE id=?", (candidate,))
            db.execute("UPDATE jobs SET status='verified-candidate' WHERE id=(SELECT job_id FROM candidates WHERE id=?)", (candidate,))
            db.execute("UPDATE epochs SET status='frozen',integration_head=NULL,delivery_commit=NULL WHERE id=?", (epoch,))
            db.execute("UPDATE epoch_builds SET status='ready' WHERE id=?", (build,))
            report = json.loads((self.root / "second-build.json").read_text())
            lanes.bind_jobs(db, "a", 2, [report["semantic_reviews"][0]["job_id"]], self.owner, role="review")
        fixtures.fixtures.builder.accept_build(self.db, build, self.repo)
        with closing(store.connect(self.db)) as db, db:
            publication.mark_ready(db, "a", 2, build, self.owner)
            lease = publication.acquire_publisher(db, "a", 2, self.owner, "publisher-second", base)
        fixtures.deliver(self.db, lease["token"], "publisher-second", base, self.repo, original.fixture.ledger)
        return target

    def plan(self):
        return packets.plan(self.db, self.repo, self.fixture.snapshot, lane_id="a", generation=2,
                            authority=self.owner, approval=self.approval)

    def retained(self):
        with closing(store.connect(self.db)) as db:
            return {table: [dict(row) for row in db.execute("SELECT * FROM " + table)] for table in
                    ("sources", "set_inventory", "card_identities", "card_sets", "attempts", "candidates", "validations")}

    def test_unused_cards_open_one_cohort_and_lease_without_repinning_or_retrying(self):
        self.fixture.peer()
        manifest = self.plan()
        job = manifest["inputs"]["jobs"][0]
        self.assertEqual([card["name"] for card in job["cards"]], ["Card 5", "Card 6", "Card 7", "Card 8"])
        self.assertTrue(job["job_id"].startswith("tst-fresh-"))
        before = self.retained()
        with closing(store.connect(self.db)) as db:
            peer = lanes.lane(db, "b")
            old = dict(db.execute("SELECT * FROM jobs WHERE id='tst-parsed-01'").fetchone())
        result = packets.apply(self.db, manifest)
        self.assertEqual((result["generation"], result["card_count"]), (3, 4))
        self.assertEqual(self.retained(), before)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "b"), peer)
            self.assertEqual(dict(db.execute("SELECT * FROM jobs WHERE id='tst-parsed-01'").fetchone()), old)
            self.assertEqual(continuation.budget(db, self.owner)["allocated_epochs"], 4)
            self.assertEqual(lanes.lane(db, "a")["source_digests"], manifest["boundary"]["lane"]["source_digests"])
        snapshot = self.fixture.state()
        self.assertEqual(packets.apply(self.db, manifest)["status"], "already-admitted")
        self.assertEqual(self.fixture.state(), snapshot)
        claimed = fixtures.coordinator.claim_job(self.db, "fresh-worker", None, 3600, authority=self.owner,
            lane_id="a", generation=3, job_ids=[job["job_id"]], base_commit=self.base)
        self.assertEqual(claimed, job)
        store.start_attempt(self.db, job["job_id"], "fresh-worker", "fresh-attempt", kind=job["job_kind"], base_commit=self.base)

    def old_card(self, index=5):
        helpers = fixtures.fixtures.publication.helpers
        job = helpers.parsed_job("retained-source", f"30000000-0000-4000-8000-{index:012d}", shared_path="retained.txt", set_code="TST")
        job["base_ref"] = self.base
        with closing(store.connect(self.db)) as db, db:
            fixtures.coordinator.insert_job(db, "second-wave", job)
            db.execute("UPDATE jobs SET status='needs_review',automatic_edit_retries=1 WHERE id=?", (job["job_id"],))

    def test_explicit_packet_closes_discovery_but_waits_for_its_workers(self):
        from card_agent_workset_batch import cohort_pending, lane_cohort
        from card_agent_workset_refill import refill_lane
        import card_agent_foundation_intake as foundations
        result = packets.apply(self.db, self.plan())
        with closing(store.connect(self.db)) as db:
            cohort = lane_cohort(db, "a", result["generation"])
            self.assertEqual(cohort["status"], "cohort-exhausted")
            self.assertEqual(cohort["reserved_cards"], 4)
            self.assertEqual(cohort["max_cards"], 12)
            self.assertIn(cohort_pending(db, "a", result["generation"])["id"], result["job_ids"])
            event = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id='a' "
                "AND event_type='lane-admission-closed' AND json_extract(payload_json,'$.generation')=?",
                (result["generation"],)).fetchone()
            self.assertEqual(json.loads(event[0])["job_ids"], result["job_ids"])
        # The unused part of the ceiling must not trigger an unrelated
        # foundation review that holds up these already admitted cards.
        with mock.patch.object(foundations, "discover", side_effect=AssertionError("unexpected legacy intake")):
            held = refill_lane(self.db, self.base, self.repo, owner=self.owner,
                               lane_id="a", generation=result["generation"])
        self.assertEqual(held["status"], "cohort-exhausted")

    def test_history_and_verified_identity_filter_before_four_card_batching(self):
        self.old_card()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE card_identities SET implementation_status='verified' WHERE oracle_id='30000000-0000-4000-8000-000000000006'")
        manifest = self.plan()
        self.assertEqual([card["name"] for card in manifest["inputs"]["jobs"][0]["cards"]], ["Card 7", "Card 8"])
        self.assertEqual(packets.apply(self.db, manifest)["card_count"], 2)

    def test_identity_ignores_ordinal_but_changes_with_base_or_packet_content(self):
        original = self.plan()["inputs"]["jobs"][0]
        same = copy.deepcopy(original)
        same["job_id"], same["capability_id"] = "tst-parsed-99", "tst.parsed.99"
        same["claims"]["source_domains"] = ["compliance.set.TST.99"]
        self.assertEqual(packets.packet_identity(same), original)
        same["base_ref"] = self.fixture.fixture.base
        self.assertNotEqual(packets.packet_identity(same)["job_id"], original["job_id"])
        same["base_ref"] = original["base_ref"]
        same["cards"][0]["proof"] += " Extra required witness."
        self.assertNotEqual(packets.packet_identity(same)["job_id"], original["job_id"])

    def test_prior_source_approval_and_same_pins_are_mandatory(self):
        manifest = self.plan()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE events SET payload_json=json_set(payload_json,'$.manifest.approval.reason','changed') WHERE event_type=?", (sources.EVENT,))
        before = self.fixture.state()
        with self.assertRaisesRegex(ValueError, "source approval receipt changed"):
            packets.apply(self.db, manifest)
        self.assertEqual(self.fixture.state(), before)

    def test_history_race_and_final_event_failure_roll_back(self):
        manifest = self.plan()
        original = packets.plan
        def race(*args, **kwargs):
            result = original(*args, **kwargs)
            self.old_card()
            return result
        with mock.patch.object(packets, "plan", side_effect=race), self.assertRaisesRegex(packets.Held, "Oracle inventory"):
            packets.apply(self.db, manifest)
        manifest = self.plan()
        before = self.fixture.state()
        record = store.record_event
        def fail(db, entity, identity, event, value):
            if event == packets.EVENT:
                raise ValueError("injected packet event failure")
            return record(db, entity, identity, event, value)
        with mock.patch.object(store, "record_event", side_effect=fail), self.assertRaisesRegex(ValueError, "injected"):
            packets.apply(self.db, manifest)
        self.assertEqual(self.fixture.state(), before)

    def test_exhausted_pool_and_budget_cannot_reserve_or_multiply_work(self):
        self.approval["max_cards"] = 3
        before = self.fixture.state()
        with self.assertRaisesRegex(ValueError, "no unused parsed packet"):
            self.plan()  # A four-card packet is not silently truncated.
        self.assertEqual(self.fixture.state(), before)
        self.approval["max_cards"] = 4
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET target_epochs=3 WHERE id=?", (self.owner,))
            db.execute("UPDATE events SET payload_json=json_set(payload_json,'$.target_epochs',3) WHERE event_type=?", (continuation.BUDGET,))
        with self.assertRaisesRegex(ValueError, "budget is exhausted"):
            self.plan()


if __name__ == "__main__":
    unittest.main()
