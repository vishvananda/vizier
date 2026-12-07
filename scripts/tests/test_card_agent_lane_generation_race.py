"""A normal admitted generation supersedes one parent snapshot, not authority."""

from contextlib import closing
import json
import unittest
from unittest import mock

import test_card_agent_lane_source_admission as fixtures
import test_card_agent_lane_continuation as continuation_fixtures
from test_card_agent_lane_runner import IdlePump
import card_agent_lane_source_admission as sources
import card_agent_store as store
import card_agent_lanes as lanes
from card_agent_lane_epoch import LaneEpoch
from card_agent_lane_runner import Parent


class GenerationRaceTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.SourceAdmissionTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo, self.root, self.owner = self.fixture.db, self.fixture.repo, self.fixture.root, self.fixture.owner
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET config_json=json_set(config_json,'$.workflow_versions',json(?)) WHERE id=?",
                       (json.dumps({"workflow": "trusted-fixture"}), self.owner))
        self.manifest = self.fixture.plan()
        self.start = mock.Mock(return_value=mock.Mock(poll=lambda: None))

    def parent(self, mutation, *, result=None, publish=True):
        class Interleave:
            def __init__(self, *args, **kwargs):
                self.lane = args[1]
                self.epoch = LaneEpoch(*args, **kwargs)
            def tick(self):
                if self.lane != "a":
                    return {"status": "editing"}
                cached = self.epoch.tick()
                mutation()
                return result or cached
        return Parent(self.db, self.owner, self.repo, self.root / "state", self.root / "slots",
            self.fixture.fixture.fixture.ledger, self.start, publish=publish,
            epoch_factory=Interleave, dispatcher_factory=IdlePump)

    def test_additive_advance_between_epoch_snapshot_and_continuation_preserves_live_peer(self):
        self.fixture.peer()
        with closing(store.connect(self.db)) as db:
            peer = lanes.lane(db, "b")
            attempt = dict(db.execute("SELECT * FROM attempts WHERE id='peer-attempt'").fetchone())
        parent = self.parent(lambda: sources.apply(self.db, self.manifest))
        result = parent.tick()
        self.assertEqual(result["lanes"]["a"], {"status": "generation-advanced", "lane_id": "a", "generation": 2, "previous_generation": 1})
        self.assertEqual(set(parent.editors), set(self.manifest["approval"]["job_ids"]))
        self.assertFalse(parent.tasks)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "b"), peer)
            self.assertEqual(dict(db.execute("SELECT * FROM attempts WHERE id='peer-attempt'").fetchone()), attempt)
            self.assertFalse(store.leasing_paused(db))
            self.assertEqual(lanes.lane(db, "a")["pause_reason"], "")

    def test_cached_ready_result_cannot_launch_a_publisher_for_new_editing_generation(self):
        parent = self.parent(lambda: sources.apply(self.db, self.manifest), result={"status": "ready-publication"})
        self.assertEqual(parent.tick()["lanes"]["a"]["status"], "generation-advanced")
        self.assertFalse(parent.tasks)
        self.assertTrue(all("card-agent-worker.py" in call.args[0][1] for call in self.start.call_args_list))

    def test_ordinary_same_pin_continuation_is_also_recognized(self):
        fixture = continuation_fixtures.LaneContinuationTests()
        fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        fixture.publish()
        fixture.source()
        with closing(store.connect(fixture.db)) as db:
            saved = lanes.lane(db, "a")
        parent = Parent(fixture.db, fixture.owner, fixture.repo, fixture.root / "state", fixture.root / "slots",
                        fixture.fixture.fixture.ledger, self.start, dispatcher_factory=IdlePump)
        fixture.advance()
        self.assertEqual(parent.advanced_generation(saved)["generation"], 2)
        self.start.assert_not_called()

    def test_same_generation_semantic_failure_still_pauses_only_that_lane(self):
        self.fixture.peer()
        def fail():
            raise ValueError("genuine semantic failure")
        result = self.parent(fail).tick()
        self.assertEqual(result["lanes"]["a"], {"status": "paused", "reason": "genuine semantic failure"})
        with closing(store.connect(self.db)) as db:
            self.assertFalse(store.leasing_paused(db))
            self.assertEqual(lanes.lane(db, "b")["pause_reason"], "")
            self.assertEqual(db.execute("SELECT stage FROM attempts WHERE id='peer-attempt'").fetchone()[0], "leased")

    def test_unreceipted_generation_change_and_authority_revocation_fail_closed(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,config_json,started_at,updated_at) "
                "SELECT 'foreign','failed',review_id,initial_base,current_base,target_epochs,config_json,started_at,updated_at "
                "FROM canary_runs WHERE id=?", (self.owner,))
        for statement in ("UPDATE pipeline_lanes SET generation=2 WHERE id='a'",
                          "UPDATE queue_control SET lease_authority='revoked' WHERE singleton=1",
                          "UPDATE pipeline_lanes SET authority='foreign' WHERE id='a'"):
            def mutate():
                with closing(store.connect(self.db)) as db, db:
                    db.execute(statement)
            with self.subTest(statement=statement), self.assertRaises(ValueError):
                self.parent(mutate, publish=False).tick()
            self.start.assert_not_called()
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE pipeline_lanes SET generation=1,authority=? WHERE id='a'", (self.owner,))
                db.execute("UPDATE queue_control SET lease_authority=? WHERE singleton=1", (self.owner,))

    def test_missing_lane_and_corrupt_reservation_fail_closed(self):
        parent = self.parent(lambda: None, publish=False)
        with closing(store.connect(self.db)) as db:
            missing = {**lanes.lane(db, "a"), "id": "missing"}
        with mock.patch.object(parent, "saved", return_value=[missing]), self.assertRaisesRegex(ValueError, "unknown lane"):
            parent.tick()
        def corrupt():
            sources.apply(self.db, self.manifest)
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE events SET payload_json=json_set(payload_json,'$.publication_token','changed') WHERE event_type=?",
                           (sources.continuation.RESERVED,))
        with self.assertRaisesRegex(ValueError, "publication boundary"):
            self.parent(corrupt, publish=False).tick()
        self.start.assert_not_called()


if __name__ == "__main__":
    unittest.main()
