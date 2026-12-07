"""Intake sees current tools and exact failed cases without restoring a draft."""

from contextlib import closing
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_store as store
import card_agent_workset_evidence as evidence
from card_agent_review_evidence import decode_attachment, materialize


class WorksetEvidenceTests(unittest.TestCase):
    def setUp(self):
        from test_card_agent_draft_queue import DraftQueueTests
        self.fixture = DraftQueueTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)

    def test_current_executor_explains_canonical_preparation_before_cases(self):
        data = json.loads(evidence.executor()["content"])
        self.assertEqual(data["version"], evidence.VERSION)
        self.assertIn("check_implementation_obligations(", data["check_implementation_job"])
        check = data["check_implementation_obligations"]
        self.assertLess(check.index("canonical_sources.prepared"), check.index('"build"'))
        self.assertLess(check.index("canonical_sources.prepared"), check.index('"test", "all"'))
        self.assertIn("restore before promotion", data["canonical_source_preparation"])
        self.assertIn("Local @ substitutes do not count", data["official_card_witness"])

    def test_retained_cases_are_bound_readonly_evidence_not_retry_authority(self):
        f = self.fixture
        f.finish()
        before = f.fixture.read_bytes()
        with closing(store.connect(f.database)) as db:
            attempts = [dict(row) for row in db.execute("SELECT * FROM attempts")]
            result = evidence.retained(db, f.job, f.job["base_ref"], f.repo)
            self.assertEqual(attempts, [dict(row) for row in db.execute("SELECT * FROM attempts")])
        name, data = decode_attachment(result)
        packet = json.loads(data)
        self.assertEqual(name, "retained-draft.json")
        self.assertFalse(packet["restore_authorized"])
        self.assertEqual(packet["verification"], "unverified")
        self.assertEqual(packet["checkpoint_digest"], f.checkpoint_digest)
        self.assertEqual(packet["case_files"][0]["content"], "retained incomplete case\n")
        self.assertEqual(f.fixture.read_bytes(), before)
        materialize([result], f.root / "evidence", target_commit=f.job["base_ref"],
                    target_tree=f.git("rev-parse", "HEAD^{tree}").strip())
        with self.assertRaisesRegex(ValueError, "different target"):
            materialize([result], f.root / "wrong-target", target_commit="f" * 40, target_tree="a" * 40)

    def test_missing_and_corrupt_checkpoints_never_look_like_complete_evidence(self):
        f = self.fixture
        with closing(store.connect(f.database)) as db:
            self.assertEqual(json.loads(evidence.retained(db, f.job, f.job["base_ref"], f.repo)["content"])["status"], "unavailable")
        f.finish()
        f.checkpoint_path.write_text("corrupt")
        with closing(store.connect(f.database)) as db:
            with self.assertRaisesRegex(ValueError, "missing or corrupt"):
                evidence.retained(db, f.job, f.job["base_ref"], f.repo)


if __name__ == "__main__":
    unittest.main()
