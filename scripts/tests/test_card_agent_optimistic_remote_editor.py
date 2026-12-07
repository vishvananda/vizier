"""A packet editor whose role is placed on another host (alpha, 2026-09-30), over the staging host's queue."""

from contextlib import closing
import dataclasses
import hashlib
import json
from pathlib import Path
import sqlite3
import unittest
from unittest.mock import patch

import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_optimistic_remote_editor as remote
import card_agent_profiles as profiles
from card_agent_profiles import lane_receipt
from card_agent_fixtures import OPTIMISTIC_RESOURCES as fixtures


class RemoteEditorTests(unittest.TestCase):
    git = fixtures.OptimisticResourceTests.git
    job = fixtures.OptimisticResourceTests.job
    active = fixtures.OptimisticResourceTests.active

    def setUp(self):
        fixtures.OptimisticResourceTests.setUp(self)
        hold = patch.object(execution.backend, "capacity_hold", return_value=None)
        hold.start()
        self.addCleanup(hold.stop)
        self.workers = (self.root / "driver" / "workers").resolve()

    def placed(self, host):
        """Bind every editor role to `host`, as the deployment's bindings file would."""
        real = profiles.resolve
        return patch.object(profiles, "resolve",
                            lambda name="luna-edit", **kw: dataclasses.replace(real(name, **kw), placement=host))

    def stopped(self, prepared):
        reservation = prepared["fleet_resource"]["reservation"]
        return {"contract": remote.STOP_CONTRACT, "token": reservation["token"], "owner": reservation["owner"],
                "host": "alpha-test", "executor": "a" * 40, "stopped": True, "groups": [],
                "no_child_started": True}

    def candidate(self, directory):
        """What the remote runner leaves at the attempt path: a candidate and its bundle."""
        job = self.jobs[0]
        self.git("checkout", "--detach", self.base)
        (self.repo / self.path).write_text("edited on alpha\n")
        self.git("add", ".")
        self.git("commit", "-qm", "candidate")
        output = Path(directory) / "jobs" / self.identity
        output.mkdir(parents=True)
        bundle = output / "candidate.bundle"
        self.git("bundle", "create", str(bundle), "HEAD", "^" + self.base)
        value = {"contract": "card-edit-candidate-v1", "schema_version": 1, "job_id": job["job_id"],
                 "base_commit": self.base, "commit": self.git("rev-parse", "HEAD"),
                 "tree": self.git("rev-parse", "HEAD^{tree}"), "bundle": str(bundle),
                 "bundle_sha256": hashlib.sha256(bundle.read_bytes()).hexdigest(),
                 "changed_paths": [self.path], "claims": job["claims"], "verification": "unverified",
                 "executor_provenance": {}, "execution": lane_receipt("luna-edit")}
        (output / "candidate.json").write_text(json.dumps(value))
        return value

    def status(self):
        with closing(staging.connect(self.db)) as db:
            return db.execute("SELECT status FROM packets WHERE id=?", (self.identity,)).fetchone()[0]

    def history(self, kind):
        with closing(staging.connect(self.db)) as db:
            return [json.loads(row[0]) for row in db.execute(
                "SELECT payload FROM history WHERE kind=? ORDER BY id", (kind,))]

    def test_only_the_host_an_editor_is_placed_on_claims_it(self):
        with self.placed("ralph"):
            self.assertEqual(remote.prepare_next(self.db, self.workers, "alpha"), {"status": "idle"})
        self.assertEqual(self.status(), "queued")
        with self.placed("alpha"):
            prepared = remote.prepare_next(self.db, self.workers, "alpha")
        self.assertEqual((prepared["status"], prepared["job_id"], prepared["host"]),
                         ("prepared", self.identity, "alpha"))
        self.assertEqual(prepared["attempt"], str(self.workers / prepared["token"] / "attempt"))
        self.assertEqual(self.status(), "running")
        start, = self.history("editor-started")
        self.assertEqual((start["mode"], start["host"], start["token"]), ("remote", "alpha", prepared["token"]))
        self.assertEqual(start["fleet_resource"], prepared["fleet_resource"])
        self.assertEqual(len(self.active()), 1)
        # The staging host's dispatcher does not start it again, and neither does another host.
        with self.placed("alpha"), self.assertRaisesRegex(ValueError, "already started|optimistic stage"):
            remote.prepare(self.db, self.identity, self.workers, "alpha")

    def test_a_migration_takes_its_own_slot_beside_full_foundation_slots(self):
        """Both foundation slots held across hosts leave a queued foundation waiting, not a migration: it runs
        on the foundation editor in its own slot (2026-10-15, the first template-unit packet sat queued for an
        hour behind two foundations because the host counted it as a third)."""
        with closing(staging.connect(self.db)) as db, db:
            job = json.loads(db.execute("SELECT job FROM packets WHERE id=?", (self.identity,)).fetchone()[0])
            foundation = {**job, "execution_profile": profiles.FOUNDATION_EDIT}
            for index in range(remote.dispatch.FOUNDATION_SLOTS):
                db.execute("INSERT INTO packets(id,job,digest,status) VALUES(?,?,?,'running')",
                           (f"running-foundation-{index}", json.dumps(foundation), f"{index:064x}"))
            for identity, text in db.execute("SELECT id,job FROM packets WHERE status='queued'").fetchall():
                db.execute("UPDATE packets SET job=? WHERE id=?",
                           (json.dumps({**json.loads(text), "execution_profile": profiles.FOUNDATION_EDIT}), identity))
        started = []
        with self.placed("alpha"), patch.object(remote, "prepare",
                                                lambda _db, identity, *_: started.append(identity) or {
                                                    "status": "prepared", "job_id": identity}):
            self.assertEqual(remote.prepare_next(self.db, self.workers, "alpha"), {"status": "idle"})
            with closing(staging.connect(self.db)) as db, db:
                db.execute("UPDATE packets SET job=? WHERE id=?",
                           (json.dumps({**foundation, "job_kind": remote.contract.MIGRATION_KIND}), self.identity))
            self.assertEqual(remote.prepare_next(self.db, self.workers, "alpha")["job_id"], self.identity)
        self.assertEqual(started, [self.identity])

    def test_a_delivered_candidate_is_judged_here_and_its_slot_released(self):
        with self.placed("alpha"):
            prepared = remote.prepare(self.db, self.identity, self.workers, "alpha")
        value = self.candidate(prepared["attempt"])
        transport = {"job_id": self.identity, "token": prepared["token"], "error": None,
                     "stopped_evidence": self.stopped(prepared)}
        delivered = remote.deliver(self.db, self.identity, prepared["token"], transport)
        self.assertEqual((delivered["result"], delivered["resource"]), ({"status": "candidate"}, "released"))
        self.assertEqual(self.status(), "candidate")
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(json.loads(db.execute("SELECT candidate FROM packets WHERE id=?",
                                                   (self.identity,)).fetchone()[0]), value)
        self.assertEqual(self.active(), [])
        completed, = self.history(remote.COMPLETED)
        self.assertEqual((completed["token"], completed["host"]), (prepared["token"], "alpha"))
        # A resend after a lost reply keeps the verdict and releases nothing twice.
        again = remote.deliver(self.db, self.identity, prepared["token"], transport)
        self.assertEqual(again["result"], {"status": "candidate"})
        self.assertEqual(len(self.history(remote.COMPLETED)), 1)
        self.assertEqual(len(self.history(remote.RELEASED)), 1)

    def test_a_resend_repeats_a_release_the_coordinator_did_not_commit(self):
        """The staging receipt commits before the coordinator's release; a resend returned the receipt alone."""
        with self.placed("alpha"):
            prepared = remote.prepare(self.db, self.identity, self.workers, "alpha")
        self.candidate(prepared["attempt"])
        transport = {"job_id": self.identity, "token": prepared["token"], "error": None,
                     "stopped_evidence": self.stopped(prepared)}
        connect = remote.store.connect

        class Uncommitted:
            """The coordinator connection whose commit fails after the staging receipt committed."""
            def __init__(self, path):
                self.db = connect(path)

            def __getattr__(self, name):
                return getattr(self.db, name)

            def __enter__(self):
                return self

            def __exit__(self, *exc):
                self.db.rollback()
                raise sqlite3.OperationalError("disk I/O error")

        with patch.object(remote.store, "connect", Uncommitted), \
                self.assertRaisesRegex(sqlite3.OperationalError, "disk I/O"):
            remote.deliver(self.db, self.identity, prepared["token"], transport)
        self.assertEqual((len(self.history(remote.RELEASED)), len(self.active())), (1, 1))
        delivered = remote.deliver(self.db, self.identity, prepared["token"], transport)
        self.assertEqual((delivered["result"], delivered["resource"]), ({"status": "candidate"}, "released"))
        self.assertEqual(self.active(), [])
        self.assertEqual((len(self.history(remote.COMPLETED)), len(self.history(remote.RELEASED))), (1, 1))
        # A later census with other evidence finds the slot released under the first proof.
        later = {**self.stopped(prepared), "executor": "b" * 40}
        self.assertEqual(remote.complete_resource(self.db, self.identity, prepared["token"], later),
                         self.history(remote.RELEASED)[0])

    def test_a_refusal_or_an_interrupted_host_parks_and_unproven_stops_retain_the_slot(self):
        with self.placed("alpha"):
            prepared = remote.prepare(self.db, self.identity, self.workers, "alpha")
        output = Path(prepared["attempt"]) / "jobs" / self.identity
        output.mkdir(parents=True)
        (output / "result.json").write_text(json.dumps({"decision": "needs_foundation", "reason": "a new rule"}))
        running = {**self.stopped(prepared), "stopped": False,
                   "groups": [{"pgid": 7, "stopped": False, "evidence": "live"}], "no_child_started": False}
        delivered = remote.deliver(self.db, self.identity, prepared["token"],
                                   {"job_id": self.identity, "token": prepared["token"], "error": None,
                                    "stopped_evidence": running})
        self.assertEqual((delivered["result"]["status"], delivered["result"]["decision"]),
                         ("parked", "needs_foundation"))
        self.assertEqual((self.status(), delivered["resource"]), ("parked", "retained"))
        self.assertEqual(len(self.active()), 1)   # a process may still run: the slot is not freed on faith
        # The same host's later census proves the stop and releases it.
        remote.complete_resource(self.db, self.identity, prepared["token"], self.stopped(prepared))
        self.assertEqual(self.active(), [])

    def test_an_interrupted_runner_parks_with_its_reason(self):
        with self.placed("alpha"):
            prepared = remote.prepare(self.db, self.identity, self.workers, "alpha")
        delivered = remote.deliver(self.db, self.identity, prepared["token"], {
            "job_id": self.identity, "token": prepared["token"],
            "error": "the remote editor service stopped before its runner finished",
            "stopped_evidence": self.stopped(prepared)})
        self.assertEqual((delivered["result"]["status"], self.status()), ("parked", "parked"))
        parked, = self.history("editor-parked")
        self.assertIn("stopped before its runner finished", parked["error"])
        with self.assertRaisesRegex(ValueError, "another attempt"):
            remote.deliver(self.db, self.identity, prepared["token"], {"job_id": self.identity, "token": "x"})

    def test_a_parked_remote_editor_can_be_released_once_its_slot_is(self):
        """Exert's foundation (2026-10-01) parked on alpha with its slot released by the remote census; release-parked
        refused it because only the dispatcher's and a remote review's release records were read."""
        import card_agent_optimistic_release as release
        with self.placed("alpha"):
            prepared = remote.prepare(self.db, self.identity, self.workers, "alpha")
        output = Path(prepared["attempt"]) / "jobs" / self.identity
        output.mkdir(parents=True)
        (output / "result.json").write_text(json.dumps({"decision": "needs_review", "reason": "grant"}))
        remote.deliver(self.db, self.identity, prepared["token"], {
            "job_id": self.identity, "token": prepared["token"], "error": None,
            "stopped_evidence": self.stopped(prepared)})
        self.assertEqual((self.status(), self.active()), ("parked", []))
        release.release_parked(self.db, self.identity, approved_by="operator", reason="re-plan with a wider grant")
        self.assertNotEqual(self.status(), "parked")

    def test_a_capacity_wait_starts_nothing_and_leaves_no_directory(self):
        with closing(sqlite3.connect(self.legacy)) as db, db:
            db.execute("INSERT INTO jobs VALUES('{}','leased')")
        with self.placed("alpha"):
            self.assertEqual(remote.prepare(self.db, self.identity, self.workers, "alpha")["status"], "held")
        self.assertEqual((self.status(), self.active()), ("queued", []))
        self.assertFalse(self.workers.exists() and any(self.workers.iterdir()))

    def test_a_full_model_pool_holds_the_editor_and_leaves_the_integrator_its_slot(self):
        """On 2026-10-17 five editors and a review filled all six model slots and the integrator waited."""
        import card_agent_fleet_resources as fleet
        with closing(sqlite3.connect(self.legacy)) as db, db:
            db.execute("UPDATE canary_runs SET config_json=?", (json.dumps({"workers": 6, "validators": 2}),))
        with closing(sqlite3.connect(self.legacy)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            for index in range(5):
                owner = {"stage": f"optimistic-editor:{index}", "attempt": f"editor-{index}",
                         "executor": "a" * 40, "host": "alpha"}
                fleet.reserve(db, f"editor-{index}", owner, {"model": 1}, authority="authority")
        with self.placed("alpha"):
            held = remote.prepare_next(self.db, self.workers, "alpha")
        self.assertEqual((held["status"], held["reason"]), ("held", "shared fleet capacity is occupied: model 5/5"))
        self.assertEqual(self.status(), "queued")
        with closing(sqlite3.connect(self.legacy)) as db:
            self.assertTrue(fleet.available(db, {**fleet.INTEGRATOR_MODEL, "validator": 1, "integration": 1}))


if __name__ == "__main__":
    unittest.main()
