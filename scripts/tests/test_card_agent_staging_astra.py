from contextlib import closing
import copy
import json
from pathlib import Path
import sys
import time
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import card_agent_staging as staging
import card_agent_epoch_repair as repair
import card_agent_store as store
from card_agent_process import OperationalFailure
from test_card_agent_astra import bridge
from test_card_agent_canary import canary, seed_frozen_review
from test_card_agent_epoch_build import job
import test_card_agent_epoch_repair as repair_tests
from test_card_agent_staging import coordinator


class AstraStagingTests(unittest.TestCase):
    def setUp(self):
        self.fixture = repair_tests.EpochRepairTests()
        self.addCleanup(self.fixture.doCleanups)
        self.fixture.setUp()
        self.fixture.admit()
        self.db, self.base, self.epoch = self.fixture.db, self.fixture.base, self.fixture.epoch
        self.authority = "canary-staging-test"
        self.names = []
        seed_frozen_review(self.db, self.fixture.root, self.base)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE planner_policy SET epoch_candidate_limit=6,horizon_epochs=2")
            store.acquire_lease_authority(db, self.authority)
            db.execute("INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,"
                       "config_json,started_at,updated_at) VALUES(?,'running','arn-atq-review',?,?,2,?,?,?)",
                       (self.authority, self.base, self.base,
                        # These scenarios count slots: a repair lease, one background job, one kept free.
                        store.canonical_json({"rolling_publication": {"contract": "test"},
                                              "fleet_limits": {"astra": 3}}), store.now(), store.now()))
        store.set_leasing_paused(self.db, False, "")

    def queued(self, name, *, profile="astra-implement", dependencies=()):
        value = job("FEM", name, f"00000000-0000-0000-0000-{700 + len(self.names):012d}", f"cards/{name}.txt")
        value.update(job_id=name, base_ref=self.base, dependencies=list(dependencies), execution_profile=profile)
        with closing(store.connect(self.db)) as db, db:
            coordinator.insert_job(db, "fem-wave", value)
            db.execute("UPDATE jobs SET automatic_edit_retries=1 WHERE id=?", (name,))
        self.names.append(name)
        return value

    def context(self, workers=4):
        return staging.implementation(self.db, self.epoch, self.base, self.fixture.root / "state", workers, 6,
                                      authority=self.authority, repo=self.fixture.repo)

    def claim(self, worker):
        return bridge.dispatch(self.db, self.fixture.root / "artifacts",
                               {"operation": "claim", "worker": worker, "follow_canary": True, "slots": 99})

    def terminal(self, *names, status="needs_review"):
        with closing(store.connect(self.db)) as db, db:
            for name in names:
                db.execute("UPDATE jobs SET status=?,worker=NULL,lease_expires_at=NULL WHERE id=?", (status, name))

    def scope(self):
        with closing(store.connect(self.db)) as db:
            return staging.astra_scope(db, self.authority)

    def test_repair_and_exact_siblings_preserve_the_reserved_slot_and_budgets(self):
        first, second = self.queued("first"), self.queued("second")
        repair = self.claim("repair-mac")
        self.assertEqual(repair["job"]["job_id"], "repair-knights-one")
        self.assertIsNone(self.claim("early-mac"))
        with self.context() as pump:
            self.queued("outside")  # Admission after the snapshot cannot expand it.
            scope = self.scope()
            self.assertEqual(set(scope["jobs"]), {first["job_id"], second["job_id"]})
            first_claim = self.claim("mac-two")
            self.assertIn(first_claim["job"]["job_id"], scope["jobs"])
            # Shared accounting reserves one critical slot even with a legacy
            # repair lease active. The second background job waits its turn.
            self.assertIsNone(self.claim("mac-three"))
            self.assertIsNone(self.claim("mac-four"))
            self.assertFalse(pump.running)
            self.terminal(first_claim["job"]["job_id"])
            second_claim = self.claim("mac-next")
            self.assertEqual({item["job"]["job_id"] for item in (first_claim, second_claim)},
                             set(scope["jobs"]))
            self.terminal(second_claim["job"]["job_id"], status="candidate-unverified")
            self.assertIsNone(self.claim("late-mac"))  # No outside-job handoff.
            self.assertTrue(pump.has_candidates())
            pump.drain(time.monotonic() + 1)
        self.assertIsNone(self.scope())
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE job_id IN ('first','second')").fetchone()[0], 2)
            self.assertEqual(db.execute("SELECT SUM(automatic_edit_retries) FROM jobs WHERE id IN ('first','second')").fetchone()[0], 2)
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id='outside'").fetchone()[0], "queued")
            self.assertEqual(db.execute("SELECT COUNT(*) FROM epoch_candidates WHERE disposition='selected'").fetchone()[0], 1)

    def test_closed_phase_is_rechecked_inside_claim_transaction(self):
        self.queued("first")
        with self.context():
            with closing(store.connect(self.db)) as db:
                kwargs = staging.astra_claim(db, self.authority, "astra-implement")
            self.terminal("first")
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='queued' WHERE id='first'")
        with self.assertRaisesRegex(ValueError, "staging phase"):
            coordinator.claim_job(self.db, "late", None, 3600, authority=self.authority,
                                  execution_profile="astra-implement", **kwargs)

    def test_changed_grant_or_profile_cannot_use_retained_permission(self):
        original = self.queued("first")
        with self.context():
            for field in ("path_grant", "execution_profile"):
                with self.subTest(field=field):
                    changed = copy.deepcopy(original)
                    if field == "path_grant":
                        changed[field]["max_changed_files"] += 1
                    else:
                        changed[field] = "astra-review"
                    with closing(store.connect(self.db)) as db, db:
                        db.execute("UPDATE jobs SET job_json=? WHERE id='first'", (json.dumps(changed),))
                    with self.assertRaisesRegex(ValueError, "staged Astra job changed"):
                        self.scope()
                    with closing(store.connect(self.db)) as db, db:
                        db.execute("UPDATE jobs SET job_json=? WHERE id='first'", (json.dumps(original),))
            self.terminal("first")

    def test_stale_canary_epoch_or_base_and_review_roles_have_no_permission(self):
        self.queued("first")
        with self.context():
            with closing(store.connect(self.db)) as db:
                for profile in ("astra-review", "astra-supervise", "luna-edit"):
                    self.assertIsNone(staging.astra_claim(db, self.authority, profile))
                self.assertIsNone(staging.astra_scope(db, "another-canary"))
            mutations = [("canary_runs", "current_base", "f" * 40, self.base),
                         ("canary_runs", "status", "failed", "running"),
                         ("epochs", "status", "completed", "frozen")]
            for table, field, changed, original in mutations:
                with self.subTest(table=table, field=field), closing(store.connect(self.db)) as db, db:
                    db.execute(f"UPDATE {table} SET {field}=?", (changed,))
                    self.assertIsNone(staging.astra_scope(db, self.authority))
                    db.execute(f"UPDATE {table} SET {field}=?", (original,))
            self.terminal("first")

    def test_claim_rechecks_transferred_claims_and_unintegrated_dependencies(self):
        self.queued("first")
        with self.context():
            with closing(store.connect(self.db)) as db:
                kwargs = staging.astra_claim(db, self.authority, "astra-implement")
            with closing(store.connect(self.db)) as db, db:
                db.execute("DELETE FROM claims WHERE job_id='first' AND claim_kind='path'")
            with self.assertRaisesRegex(ValueError, "staging phase"):
                coordinator.claim_job(self.db, "late", None, 3600, authority=self.authority,
                                      execution_profile="astra-implement", **kwargs)
            self.terminal("first")
        dependent = self.queued("dependent", dependencies=[self.fixture.original["job_id"]])
        with closing(store.connect(self.db)) as db:
            selected, _ = staging.selection(db, self.epoch, self.base, 6, profiles=staging.ASTRA_PROFILES)
        self.assertNotIn(dependent["job_id"], selected)

    def test_fresh_zero_floor_stages_once_without_receiving_an_implicit_retry(self):
        self.queued("first")
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET automatic_edit_retries=0 WHERE id='first'")
        self.claim("repair-mac")
        with self.context():
            claimed = self.claim("mac-two")
            self.assertEqual(claimed["job"]["job_id"], "first")
            with closing(store.connect(self.db)) as db, db:
                self.assertEqual(db.execute("SELECT automatic_edit_retries FROM jobs WHERE id='first'").fetchone()[0], 0)
                db.execute("UPDATE jobs SET status='queued',worker=NULL WHERE id='first'")
            with self.assertRaisesRegex(ValueError, "cannot redispatch"):
                self.scope()
            self.terminal("first")

    def test_idle_external_scope_times_out_and_failure_closes_without_releasing_remote_lease(self):
        self.queued("first")
        with self.assertRaisesRegex(OperationalFailure, "overlap deadline"):
            with self.context() as pump:
                pump.drain(time.monotonic() + .02)
        self.assertIsNone(self.scope())
        self.claim("repair-mac")
        with self.assertRaisesRegex(ValueError, "repair failed"):
            with self.context():
                claimed = self.claim("mac-two")
                self.assertEqual(claimed["job"]["job_id"], "first")
                raise ValueError("repair failed")
        self.assertIsNone(self.scope())
        with closing(store.connect(self.db)) as db:
            row = db.execute("SELECT status,worker FROM jobs WHERE id='first'").fetchone()
            self.assertEqual(tuple(row), ("leased", "mac-two"))
        report = dict(status="failed", reason="repair failed", current_base=self.base, completed_epochs=0)
        path = self.fixture.root / "failed-canary.json"
        path.write_text(json.dumps(report))
        canary.finish_canary(self.db, self.authority, path, report)
        with self.assertRaisesRegex(ValueError, "own"):
            bridge.dispatch(self.db, self.fixture.root / "artifacts", {
                "operation": "heartbeat", "worker": "mac-two", "job_id": "first",
                "attempt_id": claimed["attempt_id"], "authority": self.authority})
        with closing(store.connect(self.db)) as db:
            self.assertEqual(store.live_lease_count(db), 0)
            self.assertIsNone(db.execute("SELECT lease_authority FROM queue_control").fetchone()[0])

    def test_external_pending_joins_before_return_and_operational_failure_is_not_success(self):
        self.queued("first")
        with self.context() as pump:
            with mock.patch.object(staging.time, "sleep", side_effect=lambda _: self.terminal("first", status="candidate-unverified")):
                pump.drain(time.monotonic() + 1)
            self.assertTrue(pump.has_candidates())
        self.queued("second")
        with self.assertRaisesRegex(ValueError, "failed operationally"):
            with self.context() as pump:
                self.terminal("second", status="failed")
                pump.tick()  # Fail while the repair is still pending, not only at drain.
        self.assertIsNone(self.scope())

    def test_pending_repair_joins_external_editor_then_uses_the_same_validator_callback(self):
        self.queued("first")
        replacement = self.fixture.validated_replacement()
        validations = []

        def finish_editor(_):
            # complete() has applied the verified repair. Its sibling remains
            # permitted until this bounded phase joins, without initial prefill.
            self.assertEqual(self.claim("mac-two")["job"]["job_id"], "first")
            self.terminal("first", status="candidate-unverified")

        def validate():
            validations.append("same-pool")
            self.terminal("first", status="verified-candidate")

        with mock.patch.object(staging.time, "sleep", side_effect=finish_editor):
            repair.finish_pending(self.db, self.base, {"prompt": "test"}, validate,
                                  authority=self.authority, timeout=5, poll=.01,
                                  implementation=lambda _: self.context())
        self.assertEqual(validations, ["same-pool"])
        self.assertIsNone(self.scope())
        with closing(store.connect(self.db)) as db:
            self.assertEqual([row[0] for row in db.execute(
                "SELECT candidate_id FROM epoch_candidates WHERE disposition='selected'")], [replacement])


if __name__ == "__main__":
    unittest.main()
