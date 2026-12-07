from __future__ import annotations

import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_test_inventory as inventory

spec = importlib.util.spec_from_file_location("card_inventory_verify", SCRIPTS / "verify.py")
verify = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = verify
spec.loader.exec_module(verify)


class TestInventoryTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.path = self.root / inventory.POLICY
        self.path.parent.mkdir()
        self.old = "vizier_magic::game::old_test"
        self.new = "vizier_magic::game::new_test"
        self.original = {"schema_version": 1, "canonical_stage": "workspace-tests",
                         "required": [self.old], "selected_tests": [self.old],
                         "selected_test_count": 1, "selected_tests_sha256": inventory.digest([self.old]),
                         "extra_policy": "preserve"}
        self.path.write_text(json.dumps(self.original))
        self.jobs = [{"evidence": {"runtime_tests": ["vizier-magic::game::new_test"]}}]

    def failures(self, selected):
        stage = mock.Mock(name="workspace stage", selected_tests=selected)
        stage.name = "workspace-tests"
        with mock.patch.object(verify, "TEST_SELECTION", self.path):
            return verify.test_selection_failures([stage])[1]

    def test_accepts_only_declared_additions_and_preserves_policy(self):
        result = inventory.extend(self.root, self.jobs)
        self.assertEqual(result["added"], [self.new])
        updated = json.loads(self.path.read_text())
        for field in ("schema_version", "canonical_stage", "required", "extra_policy"):
            self.assertEqual(updated[field], self.original[field])
        self.assertEqual(self.failures(sorted([self.old, self.new])), [])
        self.assertEqual(inventory.extend(self.root, self.jobs)["added"], [])

    def test_removals_remain_rejected_by_unchanged_gate(self):
        inventory.extend(self.root, self.jobs)
        self.assertTrue(any("removed accepted" in failure for failure in self.failures([self.new])))

    def test_undeclared_additions_remain_rejected(self):
        inventory.extend(self.root, self.jobs)
        failures = self.failures(sorted([self.old, self.new, "vizier_magic::game::undeclared"]))
        self.assertTrue(any("unaccepted test" in failure for failure in failures))

    def test_declared_but_missing_test_remains_rejected(self):
        inventory.extend(self.root, self.jobs)
        self.assertTrue(any("removed accepted" in failure for failure in self.failures([self.old])))

    def test_corrupt_baseline_is_not_repaired_implicitly(self):
        self.path.write_text(json.dumps({**self.original, "selected_test_count": 9}))
        with self.assertRaisesRegex(ValueError, "inconsistent"):
            inventory.extend(self.root, self.jobs)

    def test_rejects_nonexact_or_unbounded_names(self):
        for names in (["vizier-magic::game::*"], ["../../policy::test"], ["test"] * 25):
            with self.subTest(names=names), self.assertRaises(ValueError):
                inventory.declared_tests([{"evidence": {"runtime_tests": names}}])

    def test_cli_and_empty_jobs(self):
        jobs = self.root / "jobs.json"
        jobs.write_text(json.dumps(self.jobs))
        process = subprocess.run([sys.executable, str(SCRIPTS / "card_agent_test_inventory.py"), str(jobs)],
                                 cwd=self.root, capture_output=True, text=True, check=True)
        self.assertEqual(json.loads(process.stdout)["added"], [self.new])
        self.assertEqual(inventory.extend(self.root, []), {"added": []})

    def test_integration_names_match_the_workspace_binary_inventory(self):
        jobs = [{"evidence": {"compiler_tests": [
            "vizier-content-magic-compiler@vizier_content_compiler_pronoun_tests::roundtrip",
            "vizier-content-magic-compiler::existing::roundtrip"]}}]
        self.assertEqual(inventory.declared_tests(jobs), [
            "vizier_content_compiler_pronoun_tests::roundtrip",
            "vizier_content_magic_compiler::existing::roundtrip"])

    def test_exact_tests_preserve_previous_policy_and_are_byte_idempotent(self):
        specifications = ["vizier-magic::game::new_test", "vizier-magic@inventory_tests::expanded"]
        result = inventory.extend_tests(self.root, specifications)
        self.assertEqual(result["added"], ["inventory_tests::expanded", self.new])
        updated = json.loads(self.path.read_text())
        for field in ("schema_version", "canonical_stage", "required", "extra_policy"):
            self.assertEqual(updated[field], self.original[field])
        self.assertEqual(updated["selected_tests"], sorted([self.old, self.new, "inventory_tests::expanded"]))
        self.assertEqual(result["previous_sha256"], self.original["selected_tests_sha256"])
        self.assertEqual(result["expected_sha256"], updated["selected_tests_sha256"])
        accepted_bytes = self.path.read_bytes()
        self.assertEqual(inventory.extend_tests(self.root, specifications)["added"], [])
        self.assertEqual(self.path.read_bytes(), accepted_bytes)
        self.assertTrue(self.failures([self.old]))  # Expected additions are not passing evidence.

    def test_exact_tests_reject_malformed_empty_and_oversized_before_writing(self):
        original = self.path.read_bytes()
        invalid = [[], ["vizier-magic::test"] * 9, "vizier-magic::test", None,
                   ["vizier-magic::game::*"], ["../../policy::test"], ["test"],
                   ["vizier-magic::valid", "vizier-magic@bad-target::invalid"], [None]]
        for specifications in invalid:
            with self.subTest(specifications=specifications), self.assertRaises(ValueError):
                inventory.extend_tests(self.root, specifications)
            self.assertEqual(self.path.read_bytes(), original)

    def test_exact_tests_preserve_all_existing_inventory_checks(self):
        invalid = [
            {"schema_version": 2}, {"canonical_stage": "different-stage"},
            {"selected_tests": None}, {"selected_tests": [self.old, self.old]},
            {"selected_test_count": 9}, {"selected_tests_sha256": "0" * 64},
            {"required": None}, {"required": [self.new]},
        ]
        for changes in invalid:
            self.path.write_text(json.dumps({**self.original, **changes}))
            original = self.path.read_bytes()
            with self.subTest(changes=changes), self.assertRaisesRegex(ValueError, "inconsistent"):
                inventory.extend_tests(self.root, ["vizier-magic::game::new_test"])
            self.assertEqual(self.path.read_bytes(), original)

    def test_exact_tests_reject_symlink_policy(self):
        retained = self.root / "retained-policy.json"
        self.path.rename(retained)
        self.path.symlink_to(retained)
        original = retained.read_bytes()
        with self.assertRaisesRegex(ValueError, "regular repository file"):
            inventory.extend_tests(self.root, ["vizier-magic::game::new_test"])
        self.assertEqual(retained.read_bytes(), original)

    def test_exact_cli_accepts_eight_only_in_current_directory(self):
        specifications = [f"vizier-magic::game::new_test_{index}" for index in range(8)]
        result = subprocess.run([sys.executable, str(SCRIPTS / "card_agent_test_inventory.py"),
                                 "--tests", *specifications], cwd=self.root,
                                capture_output=True, text=True, check=True)
        report = json.loads(result.stdout)
        self.assertEqual(report["added"], [f"vizier_magic::game::new_test_{index}" for index in range(8)])
        self.assertEqual(set(report), {"added", "previous_sha256", "expected_sha256"})
        updated = json.loads(self.path.read_text())
        self.assertEqual(updated["selected_test_count"], 9)
        self.assertEqual(updated["required"], [self.old])
        accepted_bytes = self.path.read_bytes()
        for arguments in (["--tests"], ["--tests", *specifications, "vizier-magic::ninth"],
                          ["--tests", "not-exact"], ["--tests", "--repo", str(self.root), specifications[0]]):
            with self.subTest(arguments=arguments):
                invalid = subprocess.run([sys.executable, str(SCRIPTS / "card_agent_test_inventory.py"),
                                          *arguments], cwd=self.root, capture_output=True, text=True)
                self.assertNotEqual(invalid.returncode, 0)
                self.assertEqual(invalid.stdout, "")
                self.assertEqual(self.path.read_bytes(), accepted_bytes)

    def test_exact_cli_matches_legacy_job_mode_bytes(self):
        initial = self.path.read_bytes()
        jobs = self.root / "jobs.json"
        jobs.write_text(json.dumps(self.jobs))
        command = [sys.executable, str(SCRIPTS / "card_agent_test_inventory.py")]
        legacy = subprocess.run([*command, str(jobs)], cwd=self.root, capture_output=True, check=True)
        legacy_policy = self.path.read_bytes()
        self.path.write_bytes(initial)
        exact = subprocess.run([*command, "--tests", "vizier-magic::game::new_test"],
                               cwd=self.root, capture_output=True, check=True)
        self.assertEqual(exact.stdout, legacy.stdout)
        self.assertEqual(self.path.read_bytes(), legacy_policy)


if __name__ == "__main__":
    unittest.main()
