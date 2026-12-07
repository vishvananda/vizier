from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_test_budget as budget
import card_agent_policy_evidence as policy
import card_agent_validation_publication as publication


class TestBudgetMigrationTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.repo = self.root / "repo"
        self.repo.mkdir()
        self.git("init", "-q")
        self.git("config", "user.name", "Test")
        self.git("config", "user.email", "test@example.invalid")
        for name in policy.FILES:
            path = self.repo / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text('{"limit_seconds": 2}\n')
        self.git("add", ".")
        self.git("commit", "-qm", "Old policy")
        for name in policy.FILES:
            (self.repo / name).write_text('{"limit_seconds": 10}\n')
        (self.repo / "design/test-lanes.md").write_text("The owner approved this headroom.\n")
        self.git("commit", "-qam", "Approve timing policy")
        revision = self.git("rev-parse", "HEAD")
        for module in (budget, policy):
            override = patch.multiple(module, ROOT=self.repo, POLICY_COMMIT=revision)
            override.start()
            self.addCleanup(override.stop)
        self.git("switch", "--detach", "HEAD^")

    def git(self, *args):
        return publication.git(self.repo, *args)

    def test_migration_is_atomic_idempotent_and_preserves_other_files(self):
        original = self.git("rev-parse", "HEAD")
        result = budget.apply(self.repo)
        self.assertEqual(result["status"], "applied")
        self.assertEqual(self.git("rev-parse", "HEAD^"), original)
        self.assertEqual(self.git("status", "--porcelain"), "")
        self.assertIn('"limit_seconds": 10', (self.repo / "scripts/run-rust-tests.py").read_text())
        self.assertEqual(budget.apply(self.repo)["status"], "already-applied")
        self.assertEqual(self.git("rev-parse", "HEAD"), result["commit"])

    def test_unfamiliar_or_dirty_policy_does_not_get_overwritten(self):
        path = self.repo / "scripts/run-rust-tests.py"
        path.write_text(path.read_text().replace('"limit_seconds": 2', '"limit_seconds": 17'))
        with self.assertRaisesRegex(ValueError, "clean disposable"):
            budget.apply(self.repo)
        self.git("commit", "-am", "Other policy")
        original = self.git("rev-parse", "HEAD")
        with self.assertRaises(subprocess.CalledProcessError):
            budget.apply(self.repo)
        self.assertEqual(self.git("rev-parse", "HEAD"), original)
        self.assertEqual(self.git("status", "--porcelain"), "")

    def test_current_policy_needs_no_historical_commit(self):
        (self.repo / "scripts/validation_limits.py").write_text("PRIMARY_TEST_TIMEOUT_SECONDS = 300\n")
        self.git("add", "scripts/validation_limits.py")
        self.git("commit", "-qm", "Current timing policy")
        with patch.object(budget, "POLICY_COMMIT", "f" * 40):
            self.assertEqual(budget.apply(self.repo), {"status": "current-policy"})
        self.assertEqual(self.git("status", "--porcelain"), "")

    def test_validator_retains_policy_receipt_and_restores_candidate_on_failure(self):
        candidate = {"commit": self.git("rev-parse", "HEAD"), "tree": self.git("rev-parse", "HEAD^{tree}")}
        output = self.root / "evidence"
        output.mkdir()
        with self.assertRaisesRegex(ValueError, "behavior failed"):
            with publication.prepared(self.repo, output, candidate, lambda _: None) as artifacts:
                self.assertIn('"limit_seconds": 10', (self.repo / "scripts/run-rust-tests.py").read_text())
                self.assertEqual(self.git("status", "--porcelain"), "")
                self.assertTrue(artifacts)
                raise ValueError("behavior failed")
        self.assertEqual(self.git("rev-parse", "HEAD"), candidate["commit"])
        self.assertEqual(self.git("status", "--porcelain"), "")
        self.assertIn(budget.POLICY_COMMIT, (output / "validation-publication.json").read_text())
