from contextlib import closing
import json
import unittest
from unittest import mock

import test_card_agent_epoch_repair as fixture
import card_agent_repair_continuation as continuation
import card_agent_epoch_repair as repair
import card_agent_semantic_gate as semantic
import card_agent_store as store


class RepairContinuationTests(unittest.TestCase):
    setUp = fixture.EpochRepairTests.setUp
    build_once = fixture.EpochRepairTests.build_once
    admit = fixture.EpochRepairTests.admit
    validated_replacement = fixture.EpochRepairTests.validated_replacement

    def exhaust(self):
        with closing(store.connect(self.db)) as db, db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (self.manifest["review_id"],)).fetchone()
            value = json.loads(row["job_json"])
            value["job_id"] = "earlier-review"
            db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                       "VALUES(?,?,'semantic-review','D',0,'failed',?,?,?)",
                       (value["job_id"], row["wave_id"], json.dumps(value), store.now(), store.now()))
            return continuation.history(db, self.epoch)

    def authorize(self, history):
        return continuation.authorize(
            self.db, self.epoch, self.manifest["failed_build_id"], self.manifest["review_id"],
            history, "integration-owner", "Fix the exact semantic counterexample once.",
        )

    def test_explicit_continuation_preserves_history_and_allows_only_one_review(self):
        history = self.exhaust()
        receipt = self.authorize(history)
        self.assertEqual(receipt, self.authorize(history))
        self.assertEqual(self.admit()["status"], "admitted")
        self.validated_replacement()
        self.assertEqual(repair.complete(self.db, self.epoch)["status"], "applied")
        require = semantic.require_review
        from test_card_agent_epoch_build import builder
        with mock.patch.object(builder, "materialize_snapshots"), mock.patch.object(
            semantic, "require_review", side_effect=lambda *args: require(*args, timeout=0),
        ):
            rebuilt = self.build_once("continued")
        self.assertEqual(rebuilt["status"], "waiting-review", rebuilt["reason"])
        with closing(store.connect(self.db)) as db:
            self.assertEqual(len(continuation.history(db, self.epoch)), 3)
            self.assertFalse(continuation.permits(db, self.manifest))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='review-owner-authorized'").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type=?", (continuation.EVENT,)).fetchone()[0], 1)

    def test_pause_history_and_exact_failure_are_required(self):
        history = self.exhaust()
        with self.assertRaisesRegex(ValueError, "current review history"):
            self.authorize(history[:1])
        store.set_leasing_paused(self.db, False, "")
        with self.assertRaisesRegex(ValueError, "paused, quiescent"):
            self.authorize(history)
        store.set_leasing_paused(self.db, True, "operator")
        self.manifest["failed_build_id"] = "wrong"
        with self.assertRaisesRegex(ValueError, "latest failed build"):
            self.authorize(history)

    def test_continuation_is_not_an_approval_or_duplicate_authorization(self):
        history = self.exhaust()
        self.authorize(history)
        with self.assertRaisesRegex(ValueError, "immutable continuation"):
            continuation.authorize(self.db, self.epoch, self.manifest["failed_build_id"],
                                   self.manifest["review_id"], history, "other-owner", "new reason")
        with closing(store.connect(self.db)) as db:
            job = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (self.manifest["review_id"],)).fetchone()[0])
            self.assertIsNone(continuation.review_authorization(db, job))
        self.admit()
        with self.assertRaisesRegex(ValueError, "pending repair"):
            self.authorize(history)

    def test_unenqueueable_lengths_fail_before_immutable_ticket_is_recorded(self):
        history = self.exhaust()
        for approver, reason in (("x" * 201, "repair"), ("owner", "x" * 1701)):
            with self.assertRaises(ValueError):
                continuation.authorize(self.db, self.epoch, self.manifest["failed_build_id"],
                                       self.manifest["review_id"], history, approver, reason)
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(continuation.retained(db, self.epoch))
        receipt = self.authorize(history)
        self.assertEqual(receipt["prior_review_ids"], history)
