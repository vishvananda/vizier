"""Private proof ownership and exact root-test execution fail closed."""
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import card_agent_private_proof as private


class PrivateProofTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.git("init", "--quiet")
        self.git("config", "user.name", "Proof Test")
        self.git("config", "user.email", "proof@example.invalid")
        self.row = {
            "case": "foundation.casting.blitz_zero_cost",
            "owner": "crates/vizier-compliance/src/blitz_foundation_tests.rs",
            "input": "crates/vizier-compliance/src/testdata/blitz-zero-cost.mtg",
            "check": "crates/vizier-compliance/src/testdata/blitz-zero-cost.check",
            "selector": "blitz_foundation_tests::hypothetical_blitz_costs_keep_the_exact_paid_shape_and_pending_trigger",
        }
        self.write(self.row["owner"], '#[test]\nfn hypothetical_blitz_costs_keep_the_exact_paid_shape_and_pending_trigger() {\n'
                                       '    include_str!("testdata/blitz-zero-cost.mtg");\n'
                                       '    include_str!("testdata/blitz-zero-cost.check");\n}\n')
        self.write(str(private.CRATE / "lib.rs"), "#[cfg(test)]\nmod blitz_foundation_tests;\n")
        self.write(self.row["input"], 'id = "foundation.casting.blitz_zero_cost";\n')
        self.write(self.row["check"], "legal;\n")
        self.write(private.MANIFEST, json.dumps({"schema": 1, "proofs": [self.row]}))
        self.write(private.PACKETS, json.dumps({"unit_tests": [[self.row["case"], self.row["owner"]]]}) + "\n")
        self.write(private.POLICY, "{}\n")
        self.git("add", ".")
        self.git("commit", "--quiet", "-m", "Proof inputs")
        self.templates = patch.object(private, "_public_templates", return_value=set())
        self.templates.start()
        self.addCleanup(self.templates.stop)

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.root, text=True)

    def write(self, name, data):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(data, encoding="utf-8")
        return path

    def reviewed(self):
        return private.reviewed(self.root, frozenset({self.row["case"]}))

    def test_only_reviewed_exact_owner_and_original_pair_are_accepted(self):
        self.assertEqual(self.reviewed(), {self.row["case"]: self.row["selector"]})
        self.assertEqual(private.reviewed(self.root, frozenset({"foundation.unknown"})), {})
        self.templates.stop()
        with patch.object(private, "_public_templates", return_value={self.row["case"]}):
            self.assertEqual(self.reviewed(), {})
        self.templates.start()
        self.write(private.PACKETS, json.dumps({"unit_tests": [[self.row["case"], "wrong.rs"]]}) + "\n")
        self.assertEqual(self.reviewed(), {})

    def test_nested_aliased_module_resolves_from_the_actual_crate_root(self):
        lib = str(private.CRATE / "lib.rs")
        module = str(private.CRATE / "timing_tests.rs")
        test = self.row["selector"].rsplit("::", 1)[1]
        self.row["selector"] = f"timing_tests::payment::{test}"
        self.write(lib, "mod timing_tests;\n")
        self.write(module, '#[path = "blitz_foundation_tests.rs"]\npub(crate) mod payment;\n')
        self.write(private.MANIFEST, json.dumps({"schema": 1, "proofs": [self.row]}))
        self.git("add", ".")
        self.git("commit", "--quiet", "-m", "Declare aliased module")
        self.assertEqual(self.reviewed(), {self.row["case"]: self.row["selector"]})
        other = str(private.CRATE / "alternate.rs")
        self.write(other, (self.root / self.row["owner"]).read_text())
        self.write(module, '#[path = "alternate.rs"]\nmod payment;\n')
        self.git("add", ".")
        self.git("commit", "--quiet", "-m", "Move alias to a different module")
        self.assertEqual(self.reviewed(), {})

    def test_conditional_path_cannot_silently_redirect_the_proof_owner(self):
        lib = str(private.CRATE / "lib.rs")
        self.write(lib, '#[cfg_attr(test, path = "other.rs")]\nmod blitz_foundation_tests;\n')
        self.assertEqual(self.reviewed(), {})

    def test_untracked_or_inline_module_does_not_bind_an_external_owner(self):
        lib = str(private.CRATE / "lib.rs")
        self.write(lib, 'mod unrelated { #[path = "blitz_foundation_tests.rs"] mod blitz_foundation_tests; }\n')
        self.assertEqual(self.reviewed(), {})
        self.git("rm", "--cached", "--quiet", lib)
        self.write(lib, "mod blitz_foundation_tests;\n")
        self.git("commit", "--quiet", "-m", "Remove tracked crate root")
        self.assertEqual(self.reviewed(), {})

    def test_nested_include_bytes_pair_is_accepted_and_traversal_is_rejected(self):
        source = "crates/vizier-compliance/src/testdata/nested/cost.mtg"
        check = "crates/vizier-compliance/src/testdata/nested/cost.check"
        self.row.update(input=source, check=check)
        self.write(source, 'id = "foundation.casting.blitz_zero_cost";\n')
        self.write(check, "legal;\n")
        self.write(self.row["owner"], '#[test]\nfn hypothetical_blitz_costs_keep_the_exact_paid_shape_and_pending_trigger() {\n'
                                     '    include_bytes!(\n        "testdata/nested/cost.mtg",\n    );\n'
                                     '    include_str!("testdata/nested/cost.check");\n}\n')
        self.write(private.MANIFEST, json.dumps({"schema": 1, "proofs": [self.row]}))
        self.git("add", ".")
        self.git("commit", "--quiet", "-m", "Add nested proof")
        self.assertEqual(self.reviewed(), {self.row["case"]: self.row["selector"]})
        self.row["input"] = "crates/vizier-compliance/src/testdata/nested/../nested/cost.mtg"
        self.write(private.MANIFEST, json.dumps({"schema": 1, "proofs": [self.row]}))
        self.assertEqual(self.reviewed(), {})

    def test_fixture_in_another_test_or_comment_does_not_bind_selector(self):
        chosen = "hypothetical_blitz_costs_keep_the_exact_paid_shape_and_pending_trigger"
        source = 'include_str!("testdata/blitz-zero-cost.mtg");'
        check = 'include_str!("testdata/blitz-zero-cost.check");'
        for body in (
            f'#[test]\nfn {chosen}() {{}}\n#[test]\nfn unrelated() {{ {source} {check} }}\n',
            f'#[test]\nfn {chosen}() {{ /* {source} {check} */ }}\n',
            f'#[test]\nfn {chosen}() {{ let _ = r#"{source} {check}"#; }}\n',
            f'fn {chosen}() {{ {source} {check} }}\n',
        ):
            with self.subTest(body=body):
                self.write(self.row["owner"], body)
                self.assertEqual(self.reviewed(), {})

    def test_nested_fixture_symlink_is_rejected(self):
        source = "crates/vizier-compliance/src/testdata/nested/cost.mtg"
        check = "crates/vizier-compliance/src/testdata/nested/cost.check"
        self.row.update(input=source, check=check)
        self.write(source, 'id = "foundation.casting.blitz_zero_cost";\n')
        self.write(check, "legal;\n")
        self.write(self.row["owner"], '#[test]\nfn hypothetical_blitz_costs_keep_the_exact_paid_shape_and_pending_trigger() {\n'
                                     '    include_bytes!("testdata/nested/cost.mtg");\n'
                                     '    include_str!("testdata/nested/cost.check");\n}\n')
        self.write(private.MANIFEST, json.dumps({"schema": 1, "proofs": [self.row]}))
        self.git("add", ".")
        self.git("commit", "--quiet", "-m", "Add nested proof")
        path = self.root / source
        target = path.with_name("target.mtg")
        target.write_bytes(path.read_bytes())
        path.unlink()
        path.symlink_to(target.name)
        self.assertEqual(self.reviewed(), {})

    def test_ignored_untracked_owner_cannot_establish_a_proof(self):
        self.git("rm", "--cached", "--quiet", self.row["owner"])
        self.write(".gitignore", self.row["owner"] + "\n")
        self.git("add", ".gitignore")
        self.git("commit", "--quiet", "-m", "Hide owner")
        self.assertEqual(self.reviewed(), {})

    def test_wrong_fixture_id_or_missing_check_is_rejected(self):
        self.write(self.row["input"], 'id = "foundation.other";\n')
        self.assertEqual(self.reviewed(), {})
        (self.root / self.row["check"]).unlink()
        self.assertEqual(self.reviewed(), {})

    def test_build_identifies_one_owned_test_binary(self):
        artifact = {"reason": "compiler-artifact", "target": {"name": "vizier_compliance"},
                    "profile": {"test": True}, "executable": "/build/private-tests"}
        done = {"reason": "build-finished", "success": True}
        completed = subprocess.CompletedProcess([], 0, "\n".join(map(json.dumps, [artifact, done])), "")
        with patch.object(private.subprocess, "run", return_value=completed) as run:
            self.assertEqual(private.build_test_binary(self.root), Path("/build/private-tests"))
        command = run.call_args.args[0]
        for required in ("--locked", "--lib", "--features", "oracle-grammar", "--no-run"):
            self.assertIn(required, command)
        for messages in ([done], [artifact, artifact, done], [artifact, {**done, "success": False}]):
            completed.stdout = "\n".join(map(json.dumps, messages))
            with patch.object(private.subprocess, "run", return_value=completed):
                with self.assertRaisesRegex(ValueError, "one successful test binary"):
                    private.build_test_binary(self.root)

    def test_selector_requires_exact_discovery_and_success(self):
        name = self.row["selector"]
        listed = subprocess.CompletedProcess([], 0, f"{name}: test\n\n1 test, 0 benchmarks\n", "")
        passed = subprocess.CompletedProcess([], 0, f"\nrunning 1 test\ntest {name} ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 44 filtered out; finished in 0.02s\n", "")
        with patch.object(private.subprocess, "run", side_effect=[listed, passed]):
            self.assertTrue(private.run_selector(self.root, Path("/binary"), name))
        for changed in (
            subprocess.CompletedProcess([], 0, "\n0 tests, 0 benchmarks\n", ""),
            subprocess.CompletedProcess([], 0, f"{name}: test\n\n2 tests, 0 benchmarks\n", ""),
        ):
            with patch.object(private.subprocess, "run", return_value=changed):
                self.assertFalse(private.run_selector(self.root, Path("/binary"), name))
        for changed in (
            subprocess.CompletedProcess([], 0, "\nrunning 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 44 filtered out; finished in 0.00s\n", ""),
            subprocess.CompletedProcess([], 0, f"\nrunning 1 test\ntest {name} ... ignored\n\ntest result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s\n", ""),
        ):
            with patch.object(private.subprocess, "run", side_effect=[listed, changed]):
                self.assertFalse(private.run_selector(self.root, Path("/binary"), name))


if __name__ == "__main__":
    unittest.main()
