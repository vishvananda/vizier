"""Engine edits cannot invoke workflow tests; workflow edits cannot evade them."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import workflow_test_lane as lane


class WorkflowLaneTests(unittest.TestCase):
    def test_every_repository_test_has_exactly_one_lane(self):
        paths = sorted((lane.ROOT / "scripts/tests").glob("test_*.*"))
        configuration = lane.policy()
        engine = lane.select(paths, "engine", configuration)
        workflow = lane.select(paths, "workflow", configuration)
        self.assertNotIn("meta", configuration)
        self.assertEqual(set(engine) | set(workflow), set(paths))
        self.assertFalse(set(engine) & set(workflow))
        self.assertFalse(any(p.name.startswith("test_card_agent_") for p in engine))
        self.assertTrue(any(p.suffix == ".mjs" for p in workflow))
        with self.assertRaisesRegex(ValueError, "exactly one lane"):
            lane.select([Path("test_unclassified.py")], "engine", configuration)
        ambiguous = {**configuration, "engine": [*configuration["engine"], "test_card_agent_*.py"]}
        with self.assertRaisesRegex(ValueError, "exactly one lane"):
            lane.select([Path("test_card_agent_astra.py")], "engine", ambiguous)
        # An older tree's policy with the meta lane stays valid, and its meta tests stay out of both lanes.
        three = {**configuration, "meta": ["test_product_opening.py"]}
        self.assertEqual(lane.select([Path("test_product_opening.py")], "workflow", three), [])
        self.assertEqual(lane.select([Path("test_card_agent_astra.py")], "workflow", three),
                         [Path("test_card_agent_astra.py")])

    def test_engine_changes_never_select_the_workflow_lane(self):
        paths = ["crates/vizier-magic-state/src/state/mod.rs", "Cargo.lock", "Cargo.toml",
                 "fixtures/card-support/LEG/cards/new.json", "compliance/suites/LEG/new.mtg",
                 "policy/card-scale-behavior.json", "policy/version-migrations.json"]
        self.assertEqual(lane.workflow_changes(paths, lane.policy()), [])

    def test_all_declared_workflow_inputs_select_the_lane(self):
        configuration = lane.policy()
        for pattern in configuration["workflow_inputs"]:
            name = pattern.replace("**", "nested/input.py").replace("*", "input")
            with self.subTest(path=name):
                self.assertEqual(lane.workflow_changes([name], configuration), [name])

    def repository(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        root = Path(temporary.name)
        subprocess.run(["git", "init", "-q", str(root)], check=True)
        lane.git(root, "config", "user.email", "test@vizier.invalid")
        lane.git(root, "config", "user.name", "Workflow test")
        configuration = {"schema": 1, "engine": ["test_engine.py"], "workflow": ["test_workflow.py"],
                         "workflow_inputs": ["scripts/**", lane.POLICY]}
        for name, content in [(lane.POLICY, json.dumps(configuration)),
                              ("scripts/tests/test_engine.py", "pass\n"),
                              ("scripts/tests/test_workflow.py", "pass\n"),
                              ("crates/engine.rs", "original")]:
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content)
        lane.git(root, "add", ".")
        lane.git(root, "commit", "-qm", "Initial tooling")
        return root

    def receipt(self, root):
        path = root / "receipt.json"
        path.write_text(json.dumps({
            "contract": lane.CONTRACT, "lane": "workflow", "source": lane.binding(root),
            "passed": True, "complete": True,
            "modules": [{"path": "scripts/tests/test_workflow.py", "returncode": 0}],
        }))
        return path

    def test_receipt_survives_engine_commit_but_not_changed_tooling(self):
        root = self.repository()
        receipt = self.receipt(root)
        lane.require_receipt(receipt, root)
        (root / "crates/engine.rs").write_text("engine repair")
        lane.git(root, "add", "crates/engine.rs")
        lane.git(root, "commit", "-qm", "Repair engine")
        lane.require_receipt(receipt, root)
        (root / "scripts/tests/test_workflow.py").write_text("changed tooling")
        with self.assertRaisesRegex(ValueError, "clean tooling inputs"):
            lane.require_receipt(receipt, root)
        lane.git(root, "add", "scripts")
        lane.git(root, "commit", "-qm", "Change tooling")
        with self.assertRaisesRegex(ValueError, "clean tooling inputs"):
            lane.require_receipt(receipt, root)

    def test_incomplete_failed_and_partial_receipts_are_rejected(self):
        root = self.repository()
        receipt = self.receipt(root)
        original = json.loads(receipt.read_text())
        for change in [{"complete": False}, {"passed": False}, {"lane": "engine"}, {"modules": []},
                       {"modules": [{"path": "scripts/tests/test_workflow.py", "returncode": 1}]}]:
            receipt.write_text(json.dumps({**original, **change}))
            with self.subTest(change=change), self.assertRaises(ValueError):
                lane.require_receipt(receipt, root)

    def test_changed_feature_admission_policy_invalidates_receipt(self):
        name = "policy/proven-features.json"
        self.assertEqual(lane.workflow_changes([name], lane.policy()), [name])
        root = self.repository()
        configuration = lane.policy(root)
        configuration["workflow_inputs"] = lane.policy()["workflow_inputs"]
        (root / lane.POLICY).write_text(json.dumps(configuration))
        policy = root / name
        policy.write_text(json.dumps({"schema": 1, "features": []}))
        lane.git(root, "add", "policy")
        lane.git(root, "commit", "-qm", "Bind feature admission policy")
        receipt = self.receipt(root)
        lane.require_receipt(receipt, root)
        policy.write_text(json.dumps({"schema": 1, "features": [{"name": "flying"}]}))
        with self.assertRaisesRegex(ValueError, "clean tooling inputs"):
            lane.require_receipt(receipt, root)
        lane.git(root, "add", name)
        lane.git(root, "commit", "-qm", "Change feature admission policy")
        with self.assertRaisesRegex(ValueError, "clean tooling inputs"):
            lane.require_receipt(receipt, root)

    def test_moving_a_workflow_file_into_engine_still_requires_tests(self):
        root = self.repository()
        base = lane.git(root, "rev-parse", "HEAD")
        lane.git(root, "mv", "scripts/tests/test_workflow.py", "crates/moved.py")
        lane.git(root, "commit", "-qm", "Move workflow code")
        self.assertIn("scripts/tests/test_workflow.py",
                      lane.workflow_changes(lane.changed_paths(root, base), lane.policy(root)))


if __name__ == "__main__":
    unittest.main()
