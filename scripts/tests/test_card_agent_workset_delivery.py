from contextlib import closing
import json
import unittest

from card_agent_fixtures import WORKSETS as fixtures
from test_card_agent_astra import bridge
import card_agent_store as store
import card_agent_worksets as intake
from card_agent_workset_delivery import redeliver


class DeliveryTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.WorksetTests()
        self.addCleanup(self.fixture.doCleanups)
        self.fixture.setUp()
        self.db, self.base = self.fixture.db, self.fixture.base
        self.source = self.fixture.source["job_id"]
        self.plan = self.fixture.plan()
        store.set_leasing_paused(self.db, False, "")
        self.lease = bridge.dispatch(self.db, self.fixture.root / "artifacts", {
            "operation": "claim", "worker": "never-started", "authority": None})

    def expire(self, started=False):
        with closing(store.connect(self.db)) as db, db:
            if started:
                store.record_event(db, "attempt", self.lease["attempt_id"], "attempt-stage",
                                   {"from": "leased", "to": "editing"})
            store.reclaim_expired_leases(db, at="2099-01-01T00:00:00+00:00")
        store.set_leasing_paused(self.db, True, "cancelled before delivery")

    def test_one_cancelled_delivery_preserves_attempts_and_edit_budget(self):
        self.expire()
        with closing(store.connect(self.db)) as db:
            before = dict(db.execute("SELECT * FROM attempts WHERE id=?", (self.lease["attempt_id"],)).fetchone())
            claims = [tuple(r) for r in db.execute("SELECT * FROM claims ORDER BY claim_key")]
        result = redeliver(self.db, self.source, self.base, reason="Retry cancelled transport")
        self.assertEqual(result["review_job_id"], self.plan["job_id"] + "-delivery1")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(dict(db.execute("SELECT * FROM attempts WHERE id=?", (self.lease["attempt_id"],)).fetchone()), before)
            self.assertEqual([tuple(r) for r in db.execute("SELECT * FROM claims ORDER BY claim_key")], claims)
            row = db.execute("SELECT * FROM jobs WHERE id=?", (result["review_job_id"],)).fetchone()
            self.assertEqual(json.loads(row["job_json"]), {**self.plan, "job_id": result["review_job_id"]})
            self.assertEqual(db.execute("SELECT automatic_edit_retries FROM jobs WHERE id=?", (self.source,)).fetchone()[0], 1)
        with self.assertRaisesRegex(ValueError, "retry exhausted"):
            redeliver(self.db, self.source, self.base, reason="Again")
        replacement = {**self.plan, "job_id": result["review_job_id"]}
        self.fixture.finish(replacement, self.fixture.result(replacement))
        self.assertEqual(intake.collect(self.db, self.source, self.fixture.repo)["status"], "ready")

    def test_started_review_and_stale_base_are_not_transport_retries(self):
        self.expire(started=True)
        with self.assertRaisesRegex(ValueError, "execution started"):
            redeliver(self.db, self.source, self.base, reason="Not a transport retry")
        with self.assertRaises(ValueError):
            redeliver(self.db, self.source, "f" * 40, reason="Stale base")
