"""Fault windows around durable acceptance, without running models or gates."""

from contextlib import closing
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock


SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_store as store
import card_agent_canary_crash as crash
from card_agent_canary_crash import recover_accepted_prefix
from card_agent_epoch_checkpoint import artifact

SPEC = importlib.util.spec_from_file_location("canary_crash_fixtures", SCRIPTS / "tests/test_card_agent_canary.py")
fixtures = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(fixtures)
canary, helpers = fixtures.canary, fixtures.helpers


class CanaryCrashTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.repo, self.base = helpers.create_repo(self.root / "repo")
        self.database = self.root / "queue.sqlite"
        self.candidate = helpers.seed_candidate(self.database, self.root, self.repo, self.base,
                                                helpers.job("DRK", "a", helpers.ORACLES[0], "cards/a.txt"))
        helpers.builder.git(self.repo, *("checkout", "--quiet", "--detach", self.base))
        fixtures.seed_frozen_review(self.database, self.root, self.base)
        for module, name in ((canary, "review_foundations"), (canary.BUILDER, "review_epoch"),
                             (canary.BUILDER, "require_delivery_review"), (canary.BUILDER, "materialize_snapshots")):
            patch = mock.patch.object(module, name, return_value={"test_only": True})
            patch.start()
            self.addCleanup(patch.stop)
        disk = mock.patch("card_agent_resources.shutil.disk_usage", return_value=mock.Mock(free=64 * 1024 ** 3))
        disk.start()
        self.addCleanup(disk.stop)
        self.stages = []
        self.gate = self.root / "gate.json"
        self.gate.write_text(json.dumps({"schema_version": 1, "verification_lane": "production-integration", "failures": []}))

    def run_canary(self, number):
        store.set_leasing_paused(self.database, False, "test resume")
        def runner(command, cwd, log, stage):
            self.stages.append(stage)
            if stage == "production-gate":
                self.gate.write_text(json.dumps({"schema_version": 1, "verification_lane": "production-integration",
                    "failures": [], "git": {"commit": helpers.builder.git(cwd, *("rev-parse", "HEAD"))}}))
            return {"stage": stage, "status": "passed", **(
                {"gate_report": helpers.builder.reports.describe(self.gate)} if stage == "production-gate" else {})}
        return canary.run_canary(
            self.database, "arn-atq-review", self.base, self.root / "state", self.root / "slots",
            self.root / f"canary-{number}.json", repo=self.repo, publication_ref=self.base,
            target_epochs=1, max_cards=1, command_runner=lambda *_: None,
            validation_runner=lambda *_: None, build_stage_runner=runner,
        )

    def crash(self, window="before-link"):
        target = "finish_canary_epoch" if window == "before-link" else "manual_interventions"
        with mock.patch.object(canary, target, side_effect=SystemExit("simulated process death")):
            with self.assertRaises(SystemExit):
                self.run_canary(0)
        with closing(store.connect(self.database)) as db:
            run = dict(db.execute("SELECT * FROM canary_runs").fetchone())
            self.canary_id = run["id"]
            self.build = dict(db.execute("SELECT * FROM epoch_builds").fetchone())
        self.assertEqual(run["status"], "running")
        self.assertIsNone(run["report_digest"])
        self.assertEqual(self.build["status"], "accepted")
        store.set_leasing_paused(self.database, True, "explicit crashed-canary boundary")

    def recover(self, review=None):
        return recover_accepted_prefix(self.database, self.canary_id, self.root / "state",
                                       "process died at a durable boundary", self.repo,
                                       review or canary.BUILDER.require_delivery_review)

    def snapshot(self, tables):
        with closing(store.connect(self.database)) as db:
            return {table: [tuple(row) for row in db.execute(f"SELECT * FROM {table} ORDER BY rowid")]
                    for table in tables}

    def check_recovery(self, window):
        self.crash(window)
        tables = ("epochs", "epoch_builds", "epoch_candidates", "candidates", "jobs", "claims")
        before = self.snapshot(tables)
        stages = list(self.stages)
        result = self.recover()
        self.assertEqual(result["recovered_links"], int(window == "before-link"))
        self.assertEqual(result["accepted_epoch_ids"], [self.build["epoch_id"]])
        self.assertEqual(result["accepted_build_ids"], [self.build["id"]])
        self.assertEqual(self.snapshot(tables), before)
        with closing(store.connect(self.database)) as db:
            retained = json.loads(artifact(db, result["report_digest"]).read_text())
            original = json.loads(artifact(db, self.build["report_digest"]).read_text())
            self.assertEqual(db.execute("SELECT status FROM canary_runs").fetchone()[0], "running")
        self.assertEqual(retained["status"], "failed")
        self.assertEqual(retained["epochs"], [original])
        self.assertNotIn("performance", retained)
        self.assertEqual(retained["crash_recovery"]["build_report_digests"], [self.build["report_digest"]])
        again = self.recover()
        self.assertEqual(again["recovered_links"], 0)
        self.assertEqual(again["report_digest"], result["report_digest"])
        canary.abandon_canary(self.database, self.canary_id, self.root / "state", "crashed", self.repo)
        self.assertEqual(self.snapshot(tables), before)
        with mock.patch.object(canary.EPOCH, "freeze_epoch", side_effect=AssertionError("must not freeze again")), \
                mock.patch.object(canary.BUILDER, "build_epoch", side_effect=AssertionError("must not build again")), \
                mock.patch.object(canary.BUILDER, "review_epoch", side_effect=AssertionError("must not dispatch another review")):
            resumed = self.run_canary(1)
        self.assertEqual(resumed["status"], "ready-for-publication", resumed["reason"])
        self.assertEqual(resumed["resumed_from"], self.canary_id)
        self.assertEqual(resumed["resumed_epochs"], 1)
        self.assertEqual(resumed["current_base"], self.build["delivery_commit"])
        self.assertEqual(self.stages, stages)
        self.assertEqual(self.snapshot(tables), before)

    def test_death_after_acceptance_before_canary_link_preserves_prefix_on_resume(self):
        self.check_recovery("before-link")

    def test_death_after_link_before_final_report_preserves_prefix_on_resume(self):
        self.check_recovery("after-link")

    def test_already_published_prefix_and_receipt_are_not_modified(self):
        self.crash("after-link")
        helpers.builder.git(self.repo, *("update-ref", "refs/remotes/origin/main", self.build["delivery_commit"]))
        receipt = self.root / "publication-receipt.json"
        receipt.write_text(json.dumps({"build_id": self.build["id"], "observed_main": self.build["delivery_commit"]}))
        with closing(store.connect(self.database)) as db, db:
            digest = store.register_artifact(db, receipt, "application/json")
            store.record_event(db, "epoch-build", self.build["id"], "main-published", {"receipt_digest": digest})
        contents = receipt.read_bytes()
        self.recover()
        canary.abandon_canary(self.database, self.canary_id, self.root / "state", "crashed", self.repo)
        self.assertEqual(receipt.read_bytes(), contents)
        self.assertEqual(helpers.builder.git(self.repo, *("rev-parse", "refs/remotes/origin/main")), self.build["delivery_commit"])
        with closing(store.connect(self.database)) as db:
            self.assertEqual(artifact(db, digest), receipt.resolve())
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='main-published'").fetchone()[0], 1)

    def test_corrupt_gate_is_refused_without_recovering_any_link(self):
        self.crash()
        before = self.snapshot(("canary_runs", "canary_epochs", "epoch_builds", "epochs"))
        self.gate.write_text("{}")
        with self.assertRaisesRegex(ValueError, "evidence changed"):
            self.recover()
        self.assertEqual(self.snapshot(tuple(before)), before)

    def test_revoked_review_is_refused_without_recovering_any_link(self):
        self.crash()
        before = self.snapshot(("canary_runs", "canary_epochs"))
        review = mock.Mock(side_effect=ValueError("exact delivery review is not approved"))
        with self.assertRaisesRegex(ValueError, "review is not approved"):
            self.recover(review)
        review.assert_called_once()
        self.assertEqual(self.snapshot(tuple(before)), before)

    def test_completed_epoch_with_only_ready_build_requires_reconciliation(self):
        self.crash()
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE epoch_builds SET status='ready'")
        before = self.snapshot(("canary_runs", "canary_epochs", "epoch_builds", "epochs"))
        with self.assertRaisesRegex(ValueError, "explicit acceptance reconciliation"):
            self.recover()
        self.assertEqual(self.snapshot(tuple(before)), before)

    def test_changed_delivery_chain_is_refused(self):
        self.crash()
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE epoch_builds SET frozen_base=?", ("0" * 40,))
        with self.assertRaisesRegex(ValueError, "broken delivery chain"):
            self.recover()

    def test_unpaused_queue_is_refused(self):
        self.crash()
        store.set_leasing_paused(self.database, False, "still running")
        with self.assertRaisesRegex(ValueError, "paused and quiescent"):
            self.recover()

    def test_interrupted_report_publication_cannot_leave_partial_immutable_bytes(self):
        state = self.root / "state"
        retained = {"status": "failed", "epochs": []}
        with mock.patch.object(crash.os, "link", side_effect=SystemExit("process died before report link")):
            with self.assertRaises(SystemExit):
                crash._write_report(state, retained)
        self.assertEqual(list((state / "canary-crash-recovery").iterdir()), [])
        path = crash._write_report(state, retained)
        self.assertEqual(path.read_text(), store.canonical_json(retained))
        self.assertEqual(crash._write_report(state, retained), path)

    def test_legacy_unaccepted_abandonment_keeps_candidate_available(self):
        self.canary_id = canary.start_canary(self.database, {
            "review_id": "arn-atq-review", "base_commit": self.base, "target_epochs": 1})
        manifest = canary.EPOCH.freeze_epoch(self.database, self.base, {"prompt": "test"},
                                             self.root / "epoch.json", candidate_ids=[self.candidate], max_cards=1)
        canary.record_canary_epoch(self.database, self.canary_id, 1, manifest["epoch_id"])
        store.set_leasing_paused(self.database, True, "explicit legacy abandonment")
        result = self.recover()
        self.assertEqual(result["accepted_epoch_ids"], [])
        self.assertIsNone(result["report_digest"])
        canary.abandon_canary(self.database, self.canary_id, self.root / "state", "legacy stop", self.repo)
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT status FROM epochs").fetchone()[0], "abandoned")
            self.assertEqual(db.execute("SELECT disposition FROM epoch_candidates").fetchone()[0], "abandoned")
            self.assertEqual(db.execute("SELECT status FROM candidates").fetchone()[0], "verified")
            self.assertIsNone(db.execute("SELECT report_digest FROM canary_runs").fetchone()[0])


if __name__ == "__main__":
    unittest.main()
