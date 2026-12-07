from contextlib import closing
import json
from pathlib import Path
import tempfile
import unittest

from test_card_agent_epoch_build import create_repo, run, output
from test_card_agent_canary import seed_frozen_review
import card_agent_store as store
import card_agent_workflow_upgrade as upgrade


class WorkflowUpgradeTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.repo, self.base = create_repo(self.root / "repo")
        self.db = self.root / "queue.sqlite"
        seed_frozen_review(self.db, self.root, self.base)
        report = self.root / "retained.json"
        report.write_text('{"status":"failed"}')
        self.config = {"workflow_commit": self.base, "base_commit": self.base}
        with closing(store.connect(self.db)) as db, db:
            receipt = store.register_artifact(db, report, "application/json")
            db.execute("INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,completed_epochs,"
                       "config_json,report_digest,started_at,updated_at) VALUES('stopped','failed','arn-atq-review',?,?,2,1,?,?,?,?)",
                       (self.base, self.base, json.dumps(self.config), receipt, store.now(), store.now()))
        store.set_leasing_paused(self.db, True, "quiescent")
        (self.repo / "scripts").mkdir(exist_ok=True)
        (self.repo / "scripts/repair.py").write_text("# workflow fix\n")
        run(("git", "add", "."), self.repo)
        run(("git", "commit", "-qm", "Fix workflow"), self.repo)
        self.new = output(("git", "rev-parse", "HEAD"), self.repo)

    def approve(self):
        return upgrade.approve(self.db, "stopped", self.new, self.repo, self.root / "upgrade.json", "owner", "Resume scoped repair")

    def test_exact_upgrade_preserves_config_and_rejects_other_pins(self):
        with closing(store.connect(self.db)) as db:
            prior = db.execute("SELECT * FROM canary_runs WHERE id='stopped'").fetchone()
            with self.assertRaisesRegex(ValueError, "matching workflow_commit"):
                upgrade.require_upgrade(db, prior, self.new)
        self.assertEqual(self.approve(), self.approve())
        with closing(store.connect(self.db)) as db:
            prior = db.execute("SELECT * FROM canary_runs WHERE id='stopped'").fetchone()
            self.assertEqual(json.loads(prior["config_json"]), self.config)
            upgrade.require_upgrade(db, prior, self.new)
            with self.assertRaisesRegex(ValueError, "no longer matches"):
                upgrade.require_upgrade(db, prior, "0" * 40)
        (self.root / "upgrade.json").write_text("{}")
        with closing(store.connect(self.db)) as db, self.assertRaisesRegex(ValueError, "corrupt"):
            upgrade.require_upgrade(db, prior, self.new)

    def test_live_queue_and_engine_changes_cannot_upgrade(self):
        store.set_leasing_paused(self.db, False, "running")
        with self.assertRaisesRegex(ValueError, "quiescent"):
            self.approve()
        store.set_leasing_paused(self.db, True, "stopped")
        (self.repo / "engine.rs").write_text("// changed engine\n")
        run(("git", "add", "."), self.repo)
        run(("git", "commit", "-qm", "Change engine"), self.repo)
        self.new = output(("git", "rev-parse", "HEAD"), self.repo)
        with self.assertRaisesRegex(ValueError, "cannot change engine"):
            self.approve()

    def test_superseding_an_unused_approval_requires_its_exact_pin(self):
        first = self.approve()
        (self.repo / "scripts/another.py").write_text("# follow-up fix\n")
        run(("git", "add", "."), self.repo)
        run(("git", "commit", "-qm", "Complete workflow"), self.repo)
        self.new = output(("git", "rev-parse", "HEAD"), self.repo)
        with self.assertRaisesRegex(ValueError, "supersedes"):
            self.approve()
        second = upgrade.approve(self.db, "stopped", self.new, self.repo, self.root / "upgrade-2.json",
                                 "owner", "Complete workflow", supersedes=first["new_commit"])
        self.assertIn("supersedes_digest", second)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='workflow-upgrade-authorized'").fetchone()[0], 2)
            prior = db.execute("SELECT * FROM canary_runs WHERE id='stopped'").fetchone()
            upgrade.require_upgrade(db, prior, self.new)


if __name__ == "__main__":
    unittest.main()
