"""Old work gets fresh review, not implicit implementation or replay credit."""

from contextlib import closing
import unittest

from card_agent_fixtures import WORKSETS as fixtures
from test_card_agent_epoch_build import output as git
import card_agent_store as store
import card_agent_worksets as intake
from card_agent_workset_base import require_review_base


class ReviewBaseTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.WorksetTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo = self.fixture.db, self.fixture.repo
        self.old = self.fixture.base
        (self.repo / "baseline.txt").write_text("An independently reviewed baseline\n")
        git(("git", "add", "."), self.repo)
        git(("git", "commit", "-m", "Reviewed baseline"), self.repo)
        self.base = git(("git", "rev-parse", "HEAD"), self.repo)

    def seed_review(self):
        path = self.fixture.root / "review.json"
        path.write_text('{"review":"exact retained baseline"}')
        with closing(store.connect(self.db)) as db, db:
            checksum = store.register_artifact(db, path, "application/json")
            db.execute("INSERT INTO workflow_reviews(id,start_commit,end_commit,review_digest,status,created_at,updated_at) "
                "VALUES('baseline',?,?,?,'frozen',?,?)", (self.old, self.base, checksum, store.now(), store.now()))
            db.execute("INSERT INTO workflow_reconciliations VALUES(?,?,?,?,?,?,?,?)", (
                "baseline", self.base, self.old, self.old, self.base, checksum, "{}", store.now()))
        return path

    def test_ancestry_alone_does_not_authorize_review(self):
        with closing(store.connect(self.db)) as db, self.assertRaisesRegex(ValueError, "reviewed ancestor baseline"):
            require_review_base(db, self.old, self.base, self.repo)

    def test_recorded_review_allows_new_intake_without_changing_the_old_job(self):
        self.seed_review()
        with closing(store.connect(self.db)) as db:
            before = intake.supersession.snapshot(db, self.fixture.source["job_id"])
            proof = require_review_base(db, self.old, self.base, self.repo)
            self.assertFalse(proof["candidate_credit"])
            self.assertEqual(proof["review_id"], "baseline")
        plan = intake.enqueue(self.db, self.fixture.source["job_id"], self.base, repo=self.repo)
        self.assertEqual(plan["base_ref"], self.base)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(intake.supersession.snapshot(db, self.fixture.source["job_id"]), before)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM job_supersessions").fetchone()[0], 0)

    def test_changed_retained_review_fails_closed(self):
        path = self.seed_review()
        path.write_text("Changed")
        with closing(store.connect(self.db)) as db, self.assertRaises(ValueError):
            require_review_base(db, self.old, self.base, self.repo)

    def test_unreviewed_descendant_target_is_not_a_green_execution_base(self):
        self.seed_review()
        (self.repo / "baseline.txt").write_text("Ungated runtime revision\n")
        git(("git", "commit", "-am", "Not admitted"), self.repo)
        target = git(("git", "rev-parse", "HEAD"), self.repo)
        with closing(store.connect(self.db)) as db, self.assertRaises(ValueError):
            require_review_base(db, self.old, target, self.repo)
