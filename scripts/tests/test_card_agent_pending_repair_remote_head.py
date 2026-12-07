"""A moved publication head must not strand an already admitted pinned repair."""

from contextlib import closing, contextmanager
import json
import unittest
from unittest import mock

import test_card_agent_epoch_repair as fixtures
from test_card_agent_canary import canary, seed_frozen_review
import card_agent_epoch_repair as repair
import card_agent_store as store
from card_agent_rollout import CONTRACT


class PendingRepairRemoteHeadTests(unittest.TestCase):
    def test_moved_main_waits_for_pinned_repair_then_stops_before_epoch_work(self):
        fixture = fixtures.EpochRepairTests()
        self.addCleanup(fixture.doCleanups)
        fixture.setUp()
        fixture.admit()
        seed_frozen_review(fixture.db, fixture.root, fixture.base)
        fixtures.run(("git", "checkout", "--quiet", "--detach", fixture.base), fixture.repo)
        with closing(store.connect(fixture.db)) as db, db:
            db.execute("UPDATE workflow_reviews SET workflow_versions_json=?", (json.dumps({"prompt": "test"}),))
            db.execute("UPDATE planner_policy SET horizon_epochs=2,epoch_candidate_limit=2")
            old_candidate = dict(db.execute("SELECT * FROM candidates WHERE id=?", (fixture.candidate,)).fetchone())
            old_builds = [dict(row) for row in db.execute("SELECT * FROM epoch_builds")]
        store.set_leasing_paused(fixture.db, False, "resume pinned repair")
        seen, repaired = [], []

        @contextmanager
        def implementation(database, epoch_id, base, *_args, **kwargs):
            seen.append("implementation")
            self.assertEqual((database, epoch_id, base), (fixture.db, fixture.epoch, fixture.base))
            with closing(store.connect(database)) as db, db:
                store.require_lease_authority(db, kwargs["authority"])
                db.execute("UPDATE jobs SET status='candidate-unverified' WHERE id='repair-knights-one'")
            pump = mock.Mock()
            pump.has_candidates.return_value = False
            pump.drain.side_effect = lambda _: seen.append("drained")
            yield pump

        def validate(*_args):
            seen.append("validated")
            repaired.append(fixture.validated_replacement())

        def remote_head(*_args):
            seen.append("remote-head")
            self.assertTrue(repaired, "publication guard ran before admitted repair implementation")
            return "f" * 40

        config = {"contract": CONTRACT, "expected_main": fixture.base, "remote": "origin",
                  "branch": "refs/heads/main", "ledger_dir": str(fixture.root / "publisher")}
        with mock.patch("card_agent_staging.implementation", side_effect=implementation), \
                mock.patch("card_agent_publish.remote_head", side_effect=remote_head), \
                mock.patch.object(canary.BUILDER, "build_epoch") as build, \
                mock.patch.object(canary.BUILDER, "accept_build") as accept, \
                mock.patch("card_agent_publish.publish") as publish, \
                mock.patch.object(canary, "require_resumable_epoch") as prepare, \
                mock.patch.object(canary, "frontload_horizon") as intake:
            result = canary.run_canary(fixture.db, "arn-atq-review", fixture.base,
                fixture.root / "state", fixture.root / "slots", fixture.root / "canary.json",
                repo=fixture.repo, publication_ref=fixture.base, target_epochs=2, max_cards=2,
                command_runner=lambda *_: None, validation_runner=validate, rolling_publication=config)
        self.assertEqual(result["status"], "failed")
        self.assertIn("remote main moved", result["reason"])
        self.assertEqual(seen, ["implementation", "validated", "drained", "remote-head"])
        for operation in (build, accept, publish, prepare, intake):
            operation.assert_not_called()
        with closing(store.connect(fixture.db)) as db:
            self.assertEqual([dict(row) for row in db.execute("SELECT * FROM epoch_builds")], old_builds)
            original = dict(db.execute("SELECT * FROM candidates WHERE id=?", (fixture.candidate,)).fetchone())
            changed = {"status", "superseded_by", "updated_at"}
            self.assertEqual({k: v for k, v in original.items() if k not in changed},
                             {k: v for k, v in old_candidate.items() if k not in changed})
            self.assertEqual(original["status"], "superseded")
            self.assertEqual(original["superseded_by"], repaired[0])
            current = db.execute("SELECT * FROM candidates WHERE id=?", (repaired[0],)).fetchone()
            self.assertEqual((current["status"], current["base_commit"]), ("verified", fixture.base))
            self.assertEqual(db.execute("SELECT candidate_id FROM epoch_candidates WHERE disposition='selected'").fetchone()[0], repaired[0])
            self.assertIsNone(repair.pending(db, fixture.epoch))
            self.assertTrue(store.leasing_paused(db))
            self.assertIsNone(db.execute("SELECT lease_authority FROM queue_control").fetchone()[0])


if __name__ == "__main__":
    unittest.main()
