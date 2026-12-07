"""Reserve the mandatory next review before spending automatic repair work."""

from contextlib import closing
import json
import unittest
from unittest import mock

import test_card_agent_epoch_repair as fixture
import card_agent_epoch_repair as repair
import card_agent_repair_continuation as continuation
import card_agent_semantic_gate as semantic
import card_agent_store as store
import card_agent_supervisor as supervisor
import card_agent_supervisor_contract as contract


class SupervisorReviewBudgetTests(unittest.TestCase):
    setUp = fixture.EpochRepairTests.setUp
    build_once = fixture.EpochRepairTests.build_once
    admit = fixture.EpochRepairTests.admit
    validated_replacement = fixture.EpochRepairTests.validated_replacement

    def retain_reviews(self, count):
        with closing(store.connect(self.db)) as db, db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (self.manifest["review_id"],)).fetchone()
            for index in range(count - 1):
                job = json.loads(row["job_json"])
                job["job_id"] = f"earlier-review-{index}"
                db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                           "VALUES(?,?,'semantic-review','D',5,'failed',?,'2000','2000')",
                           (job["job_id"], row["wave_id"], json.dumps(job)))
            return continuation.history(db, self.epoch)

    def test_five_reviews_allow_one_automatic_planner(self):
        history = self.retain_reviews(5)
        plan = supervisor.enqueue(self.db, self.epoch)
        self.assertEqual(supervisor.enqueue(self.db, self.epoch), plan)
        self.assertEqual(contract.context(plan)[0]["review_id"], self.manifest["review_id"])
        with closing(store.connect(self.db)) as db:
            self.assertEqual(continuation.history(db, self.epoch), history)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE kind='supervisor'").fetchone()[0], 1)

    def test_six_reviews_refuse_planning_without_mutating_history(self):
        self.retain_reviews(6)
        with closing(store.connect(self.db)) as db:
            before = list(db.iterdump())
        for _ in range(2):
            with self.assertRaisesRegex(ValueError, "automatic semantic repair budget exhausted"):
                supervisor.enqueue(self.db, self.epoch)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(list(db.iterdump()), before)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE kind='supervisor'").fetchone()[0], 0)

    def test_explicit_owner_continuation_at_six_still_authorizes_one_review(self):
        history = self.retain_reviews(6)
        continuation.authorize(self.db, self.epoch, self.manifest["failed_build_id"],
                               self.manifest["review_id"], history, "integration-owner",
                               "Repair this exact boundary once beyond the automatic cap.")
        self.assertEqual(self.admit()["status"], "admitted")
        self.validated_replacement()
        self.assertEqual(repair.complete(self.db, self.epoch)["status"], "applied")
        require = semantic.require_review
        with mock.patch.object(fixture.builder, "materialize_snapshots"), mock.patch.object(
            semantic, "require_review", side_effect=lambda *args: require(*args, timeout=0),
        ):
            built = self.build_once("owner-continued")
        self.assertEqual(built["status"], "waiting-review", built.get("reason"))
        with closing(store.connect(self.db)) as db:
            self.assertEqual(len(continuation.history(db, self.epoch)), 7)
            self.assertFalse(continuation.permits(db, self.manifest))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='review-owner-authorized'").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='review-supervisor-authorized'").fetchone()[0], 0)


if __name__ == "__main__":
    unittest.main()
