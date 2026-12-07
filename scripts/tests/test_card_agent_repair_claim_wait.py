"""An approved repair waits on shared ownership without spending another plan."""

from contextlib import closing
import copy
import json
import unittest
from unittest import mock

import card_agent_lane_epoch as progression
import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_epoch_repair as repair
import card_agent_repair_replan as replan
import card_agent_supervisor_contract as contract
import test_card_agent_lane_repair as fixtures


class RepairClaimWaitTests(unittest.TestCase):
    def setUp(self):
        self.f = fixtures.LaneRepairTests()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        self.db = self.f.db

    def controller(self, lane):
        return progression.LaneEpoch(self.db, lane, 1, self.f.owner, self.f.repo,
            self.f.root / (lane + "-controller"), {"prompt": "test"}, 4)

    def snapshot(self):
        with closing(store.connect(self.db)) as db:
            return {name: [tuple(row) for row in db.execute(f"SELECT * FROM {name} ORDER BY rowid")]
                    for name in ("jobs", "attempts", "claims", "lane_jobs", "epoch_candidates", "job_supersessions")}

    def replan(self):
        admitted = self.f.apply_b()
        self.peer = admitted["jobs"][0]
        self.f.peer_lease(self.peer)
        plan = replan.enqueue(self.db, self.f.a, **self.f.scope("a"))
        result = copy.deepcopy(self.f.first.first_result)
        grant = result["replacements"][0]["assignment"]["path_grant"]
        grant["exact"].append("cards/archers.txt")
        grant["max_changed_files"] += 1
        self.f.finish_replan(plan, result)
        self.plan = plan
        return self.controller("a")

    def tick(self, controller):
        # Only the existing synthetic cards/*.txt path-policy seam is mocked.
        with mock.patch.object(contract, "allowed_path", return_value=True):
            return controller.tick()

    def test_replan_waits_without_spend_then_retries_exact_approval_once(self):
        controller = self.replan()
        before = self.snapshot()
        with mock.patch.object(progression.time, "monotonic", return_value=100):
            waiting = self.tick(controller)
        self.assertEqual(waiting["status"], "waiting-claims", waiting)
        self.assertEqual(waiting["claim_owner"], self.peer)
        self.assertEqual(waiting["claim_key"], "path:cards/archers.txt")
        self.assertEqual(self.snapshot(), before)  # Includes old repair claims rolled back.
        self.assertEqual(self.tick(self.controller("a")), waiting)  # Restart is a checked retry, not another event.
        with mock.patch.object(progression.time, "monotonic", return_value=101), mock.patch.object(
                repair, "admit", side_effect=AssertionError("cooldown must not replay admission")):
            self.assertEqual(controller.tick(), waiting)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "a")["pause_reason"], "")
            self.assertEqual(lanes.lane(db, "b")["pause_reason"], "")
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='lane-repair-ownership-wait'").fetchone()[0], 1)
            receipt = db.execute("SELECT result_json FROM jobs WHERE id=?", (self.plan["job_id"],)).fetchone()[0]
            attempts = db.execute("SELECT COUNT(*) FROM attempts").fetchone()[0]
        # The external publisher/settlement owns release. This focused admission
        # test supplies its resulting ownership boundary, never a fake accepted
        # epoch or permission for the waiting lane to perform that release.
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE attempts SET stage='needs_review',finished_at=? WHERE job_id=? AND finished_at IS NULL",
                       (store.now(), self.peer))
            db.execute("UPDATE jobs SET status='needs_review',worker=NULL,lease_expires_at=NULL WHERE id=?", (self.peer,))
        with mock.patch.object(progression.time, "monotonic", return_value=131):
            self.assertEqual(self.tick(controller)["status"], "waiting-claims")
        self.assertEqual(self.snapshot()["claims"], before["claims"])  # Terminal alone cannot transfer peer ownership.
        with closing(store.connect(self.db)) as db, db:
            db.execute("DELETE FROM claims WHERE claim_key=? AND job_id=?", (waiting["claim_key"], self.peer))
        with mock.patch.object(progression.time, "monotonic", return_value=162):
            with mock.patch.object(controller, "clear_claim_wait"):
                admitted = self.tick(controller)  # Simulate restart after successful admission, before clear.
        self.assertEqual(admitted["status"], "waiting-repair", admitted)
        self.assertEqual(self.tick(self.controller("a"))["status"], "waiting-repair")
        self.assertEqual(self.tick(controller)["status"], "waiting-repair")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='epoch-repair-replan-enqueued'").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='epoch-repair-replan-applied'").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts").fetchone()[0], attempts)
            self.assertEqual(db.execute("SELECT result_json FROM jobs WHERE id=?", (self.plan["job_id"],)).fetchone()[0], receipt)
            self.assertEqual(lanes.lane(db, "a")["pause_reason"], "")
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='lane-repair-ownership-cleared'").fetchone()[0], 1)
            cleared = json.loads(db.execute("SELECT payload_json FROM events WHERE event_type='lane-repair-ownership-cleared'").fetchone()[0])
            self.assertEqual(cleared["job_id"], self.plan["job_id"])
            self.assertEqual(cleared["claim_owner"], self.peer)

    def test_initial_supervisor_waits_and_restart_keeps_same_receipt(self):
        peer = self.f.first.old_job
        self.f.peer_lease(peer)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE claims SET job_id=? WHERE claim_key='path:cards/archers.txt'", (peer,))
        controller = self.controller("b")
        before = self.snapshot()
        self.assertEqual(self.tick(controller)["status"], "waiting-claims")
        self.assertEqual(self.tick(self.controller("b"))["status"], "waiting-claims")
        self.assertEqual(self.snapshot(), before)
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(repair.pending(db, self.f.b))
            self.assertEqual(lanes.lane(db, "b")["pause_reason"], "")

    def test_reservation_hold_and_stale_or_malformed_authority_still_fail_closed(self):
        controller = self.controller("b")
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO owner_reservations VALUES('path:cards/archers.txt','external-owner','retained',NULL,?,?)",
                       (store.now(), store.now()))
        waiting = self.tick(controller)
        self.assertEqual(waiting["status"], "waiting-claims", waiting)
        self.assertEqual(waiting["reservation_owner"], "external-owner")
        with closing(store.connect(self.db)) as db, db:
            lanes.pause_lane(db, "b", 1, "operator hold", self.f.owner)
        self.assertEqual(controller.tick()["status"], "paused")
        with closing(store.connect(self.db)) as db, db:
            lanes.resume_lane(db, "b", 1, self.f.owner)
            receipt = db.execute("SELECT result_json FROM jobs WHERE id=?", (self.f.b_plan["job_id"],)).fetchone()[0]
            db.execute("UPDATE jobs SET result_json='{}' WHERE id=?", (self.f.b_plan["job_id"],))
        controller.claim_retry_at = 0
        self.assertEqual(self.tick(controller)["status"], "paused")
        with closing(store.connect(self.db)) as db, db:
            self.assertNotEqual(lanes.lane(db, "b")["pause_reason"], "")
            self.assertEqual(lanes.lane(db, "a")["pause_reason"], "")
            db.execute("UPDATE jobs SET result_json=? WHERE id=?", (receipt, self.f.b_plan["job_id"],))
        stale = self.controller("b")
        stale.generation = 2
        self.assertEqual(stale.tick()["status"], "stale")


if __name__ == "__main__":
    unittest.main()
