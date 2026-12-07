"""Foundation admission needs owned execution on unchanged source and binaries."""

import json
import os
from pathlib import Path
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import card_agent_foundation_proof as proof


class FoundationProofTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        self.git("init", "--quiet")
        self.git("config", "user.name", "Foundation tests")
        self.git("config", "user.email", "foundation@example.invalid")
        self.put(".gitignore", "target/\n")
        self.put("engine.rs", "engine one\n")
        self.put("policy/proven-features.json", "{}\n")
        self.ids = ("foundation.example.first", "foundation.example.second")
        cases = {}
        for case in self.ids:
            path = self.put(f"compliance/cases/foundation/{case}.mtg", "case source\n")
            expected = self.put(f"compliance/cases/foundation/{case}.check", "expectations\n")
            cases[case] = SimpleNamespace(input_path=path, expected_path=expected)
        suite = SimpleNamespace(case_ids=self.ids)
        corpus = SimpleNamespace(cases=cases, suite=lambda name: suite)
        self.git("add", ".")
        self.git("commit", "--quiet", "-m", "Seed foundation inputs")
        self.adapter = self.put("target/adapter", "adapter one\n")
        for name, value in (("_build_adapter", self.adapter), ("_execute_cases", frozenset(self.ids)),
                            ("_prepare_corpus", self.root / "compliance")):
            mocked = patch.object(proof, name, return_value=value)
            setattr(self, name, mocked.start())
            self.addCleanup(mocked.stop)
        mocked = patch.object(proof.Corpus, "load", return_value=corpus)
        mocked.start()
        self.addCleanup(mocked.stop)

    def git(self, *arguments):
        return subprocess.check_output(("git", *arguments), cwd=self.root, text=True)

    def put(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        return path

    def test_one_execution_releases_only_complete_nonempty_requirements(self):
        self._execute_cases.return_value = frozenset(self.ids[:1])
        run = proof.execute(self.root, (*self.ids, "foundation.missing"))
        self.assertEqual(run.passed, frozenset(self.ids[:1]))
        self.assertEqual(run.failed, frozenset(self.ids[1:]))
        self.assertEqual(run.missing, frozenset({"foundation.missing"}))
        self.assertEqual(run.admit({"first": self.ids[:1], "both": self.ids, "empty": (),
                                    "missing": ("foundation.missing",)}),
                         {"first": True, "both": False, "empty": False, "missing": False})
        self._build_adapter.assert_called_once_with(self.root)
        self._execute_cases.assert_called_once_with(self.root, self.adapter, frozenset(self.ids),
                                                   self.root / "compliance")

    def test_missing_proof_never_builds_or_passes_an_empty_selection(self):
        run = proof.execute(self.root, ("foundation.missing",))
        self.assertEqual(run.admit({"card": ("foundation.missing",)}), {"card": False})
        self._build_adapter.assert_not_called()
        self._execute_cases.assert_not_called()

    def test_set_evidence_requires_committed_authored_oracle_pair_in_its_suite(self):
        identity = "set.TST.real"
        source = self.put("compliance/cases/sets/TST/real.mtg", "printed source\n")
        check = self.put("compliance/cases/sets/TST/real.check", "legal;\n")
        self.git("add", str(source.relative_to(self.root)), str(check.relative_to(self.root)))
        self.git("commit", "--quiet", "-m", "Add set evidence")
        case = SimpleNamespace(input_path=source, expected_path=check, tags=("set:TST",))
        suite = SimpleNamespace(kind="set", case_ids=(identity,))
        corpus = SimpleNamespace(cases={identity: case}, limits=object(), suite=lambda _: suite)
        with patch.object(proof.OracleNameIndex, "from_catalog", return_value=object()), \
             patch.object(proof, "_require_oracle_ids") as identities:
            self.assertEqual(proof._available_set(self.root, corpus, self.root / "compliance", frozenset({identity})),
                             {"TST": frozenset({identity})})
            identities.side_effect = proof.OracleMaterializationError("synthetic")
            self.assertEqual(proof._available_set(self.root, corpus, self.root / "compliance", frozenset({identity})), {})
            identities.side_effect = None
            case.tags = ("class:generated",)
            self.assertEqual(proof._available_set(self.root, corpus, self.root / "compliance", frozenset({identity})), {})
            case.tags = ("class:instance",)
            self.assertEqual(proof._available_set(self.root, corpus, self.root / "compliance", frozenset({identity})), {})
            case.tags = ("set:TST",)
            case.input_path = source.with_name("alias.mtg")
            case.expected_path = check.with_name("alias.check")
            self.assertEqual(proof._available_set(self.root, corpus, self.root / "compliance", frozenset({identity})), {})
            case.input_path, case.expected_path = source, check
            suite.kind = "foundation"
            self.assertEqual(proof._available_set(self.root, corpus, self.root / "compliance", frozenset({identity})), {})
            suite.kind = "set"
            self.git("rm", "--cached", "--quiet", str(check.relative_to(self.root)))
            self.git("commit", "--quiet", "-m", "Remove expectation")
            self.assertEqual(proof._available_set(self.root, corpus, self.root / "compliance", frozenset({identity})), {})

    def test_set_prepared_bytes_must_match_committed(self):
        identity = "set.TST.real"
        source = self.put("compliance/cases/sets/TST/real.mtg", "source\n")
        check = self.put("compliance/cases/sets/TST/real.check", "legal;\n")
        self.git("add", str(source.relative_to(self.root)), str(check.relative_to(self.root)))
        self.git("commit", "--quiet", "-m", "Add set evidence")
        base = self.root / "target/prepared/compliance"
        other = self.put("target/prepared/compliance/cases/sets/TST/real.mtg", "changed\n")
        expected = self.put("target/prepared/compliance/cases/sets/TST/real.check", "legal;\n")
        case = SimpleNamespace(input_path=other, expected_path=expected, tags=("set:TST",))
        corpus = SimpleNamespace(cases={identity: case}, limits=object(),
                                 suite=lambda _: SimpleNamespace(kind="set", case_ids=(identity,)))
        with patch.object(proof.OracleNameIndex, "from_catalog", return_value=object()):
            with self.assertRaisesRegex(ValueError, "prepared set case differs"):
                proof._available_set(self.root, corpus, base, frozenset({identity}))

    def test_mixed_foundation_pair_and_set_use_separate_suites(self):
        set_id, private = "set.TST.real", "foundation.private"
        self._prepare_corpus.return_value = self.root / "target/prepared/compliance"
        self._prepare_corpus.return_value.mkdir(parents=True)
        pair = SimpleNamespace(directory="cases/foundation", stem="pair", mtg="source", check="legal;")
        def execute_cases(root, adapter, selected, corpus, results=None, **options):
            if results is not None:
                results["pair.one"] = {"id": "pair.one"}
            return selected
        self._execute_cases.side_effect = execute_cases
        with patch.object(proof, "_available", return_value=frozenset(self.ids)), \
             patch.object(proof, "_available_set", return_value={"TST": frozenset({set_id})}), \
             patch("card_class_mutation.pair_verdict", return_value=None):
            run = proof.execute(self.root, (self.ids[0], set_id, private), pairs={"pair.one": pair})
        self.assertEqual(run.passed, frozenset({self.ids[0], set_id, "pair.one"}))
        self.assertEqual(run.missing, frozenset({private}))
        self.assertFalse(run.admit({"private": (private,)})["private"])
        self.assertEqual(self._execute_cases.call_count, 2)
        self.assertEqual(self._execute_cases.call_args_list[1].kwargs, {"suite": "TST", "oracle_ids": True})

    def test_private_proof_binary_is_bound_and_unknown_ids_remain_missing(self):
        identity, unknown = "foundation.private", "foundation.unmapped"
        binary = self.put("target/private-test", "test binary one\n")
        with patch.object(proof.private_proof, "reviewed", return_value={identity: "module::root_test"}), \
             patch.object(proof.private_proof, "build_test_binary", return_value=binary) as built, \
             patch.object(proof.private_proof, "run_selector", return_value=True) as selected:
            run = proof.execute(self.root, (identity, unknown))
        self.assertEqual(run.passed, frozenset({identity}))
        self.assertEqual(run.missing, frozenset({unknown}))
        self.assertTrue(run.admit({"private": (identity,)})["private"])
        self._build_adapter.assert_not_called()
        built.assert_called_once_with(self.root)
        selected.assert_called_once_with(self.root, binary, "module::root_test")
        self.put("target/private-test", "test binary two\n")
        self.assertFalse(run.admit({"private": (identity,)})["private"])
        self.put("target/private-test", "test binary one\n")
        self.put("engine.rs", "changed source\n")
        self.assertFalse(run.admit({"private": (identity,)})["private"])

    def test_private_selector_is_deduplicated_and_skips_fail_closed(self):
        binary = self.put("target/private-test", "test binary\n")
        mapping = {"foundation.a": "module::same", "foundation.b": "module::same"}
        with patch.object(proof.private_proof, "reviewed", return_value=mapping), \
             patch.object(proof.private_proof, "build_test_binary", return_value=binary), \
             patch.object(proof.private_proof, "run_selector", return_value=False) as selected:
            run = proof.execute(self.root, tuple(mapping))
        self.assertEqual(run.failed, frozenset(mapping))
        self.assertFalse(run.passed)
        selected.assert_called_once_with(self.root, binary, "module::same")

    def test_private_binary_mutation_during_execution_refuses_run(self):
        binary = self.put("target/private-test", "test binary\n")
        def mutate(*_):
            binary.write_text("changed binary\n")
            return True
        with patch.object(proof.private_proof, "reviewed", return_value={"foundation.a": "module::root"}), \
             patch.object(proof.private_proof, "build_test_binary", return_value=binary), \
             patch.object(proof.private_proof, "run_selector", side_effect=mutate):
            with self.assertRaisesRegex(ValueError, "private proof binary changed"):
                proof.execute(self.root, ("foundation.a",))

    def test_ignored_untracked_expectations_do_not_establish_proof(self):
        name = f"compliance/cases/foundation/{self.ids[0]}.check"
        self.git("rm", "--cached", "--quiet", name)
        self.put(".gitignore", "target/\n" + name + "\n")
        self.git("add", ".gitignore")
        self.git("commit", "--quiet", "-m", "Exclude a case expectation")
        run = proof.execute(self.root, self.ids[:1])
        self.assertEqual(run.missing, frozenset(self.ids[:1]))
        self.assertFalse(run.admit({"card": self.ids[:1]})["card"])
        self._build_adapter.assert_not_called()

    def test_prepared_cases_must_equal_the_committed_pair(self):
        prepared = self.root / "target/prepared/compliance"
        cases = {}
        for identity in self.ids:
            original = self.root / f"compliance/cases/foundation/{identity}.mtg"
            path = self.put(f"target/prepared/compliance/cases/foundation/{identity}.mtg", original.read_text())
            expected = self.put(f"target/prepared/compliance/cases/foundation/{identity}.check", "changed check\n")
            cases[identity] = SimpleNamespace(input_path=path, expected_path=expected)
        corpus = SimpleNamespace(cases=cases, suite=lambda _: SimpleNamespace(case_ids=self.ids))
        self._prepare_corpus.return_value = prepared
        with patch.object(proof.Corpus, "load", return_value=corpus):
            with self.assertRaisesRegex(ValueError, "prepared foundation case differs"):
                proof.execute(self.root, self.ids)
        self._build_adapter.assert_not_called()

    def test_modified_source_and_new_commit_invalidate_the_run(self):
        run = proof.execute(self.root, self.ids)
        self.put("engine.rs", "engine two\n")
        self.assertFalse(run.admit({"card": self.ids})["card"])
        self.git("add", "engine.rs")
        self.git("commit", "--quiet", "-m", "Change engine")
        self.assertFalse(run.admit({"card": self.ids})["card"])

    def test_same_size_same_time_hidden_case_edit_invalidates_the_run(self):
        run = proof.execute(self.root, self.ids)
        name = f"compliance/cases/foundation/{self.ids[0]}.check"
        path = self.root / name
        before = path.stat()
        self.git("update-index", "--assume-unchanged", name)
        self.put(name, "altered test\n")
        os.utime(path, ns=(before.st_atime_ns, before.st_mtime_ns))
        self.assertEqual(self.git("status", "--porcelain"), "")
        self.assertFalse(run.admit({"card": self.ids})["card"])

    def test_policy_and_binary_changes_invalidate_the_run(self):
        run = proof.execute(self.root, self.ids)
        self.put("target/adapter", "adapter two\n")
        self.assertFalse(run.admit({"card": self.ids})["card"])
        self.put("target/adapter", "adapter one\n")
        self.put("policy/proven-features.json", '{"changed":true}\n')
        self.assertFalse(run.admit({"card": self.ids})["card"])

    def test_changes_during_execution_refuse_the_run(self):
        for path, message in (("engine.rs", "source"), ("target/adapter", "adapter")):
            with self.subTest(path=path):
                previous = (self.root / path).read_text()
                self._execute_cases.side_effect = lambda *_: (self.put(path, "changed\n"), frozenset(self.ids))[1]
                with self.assertRaisesRegex(ValueError, f"foundation {message}"):
                    proof.execute(self.root, self.ids)
                self.put(path, previous)


class RunnerBoundaryTests(unittest.TestCase):
    def test_prepared_root_matches_the_corpus_canonical_path(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            actual = root / "actual"
            actual.mkdir()
            alias = root / "alias"
            alias.symlink_to(actual, target_is_directory=True)
            with patch.object(proof.subprocess, "run", return_value=subprocess.CompletedProcess([], 0)):
                self.assertEqual(proof._prepare_corpus(root, alias), actual / "compliance")

    def execute(self, rows, code=0):
        def child(command, **_):
            report = Path(command[command.index("--json-report") + 1])
            self.assertFalse(report.exists())
            report.write_text(json.dumps({"cases": rows}))
            self.assertIn("foundation", command)
            self.assertIn("--case", command)
            return subprocess.CompletedProcess(command, code)
        with patch.object(proof.subprocess, "run", side_effect=child):
            return proof._execute_cases(Path("/checkout"), Path("/adapter"), frozenset({"foundation.one"}),
                                        Path("/prepared/compliance"))

    def test_illegal_action_proof_can_pass_but_unsupported_or_fault_cannot(self):
        for code in range(5):
            passed = self.execute([{"id": "foundation.one", "passed": True, "result_code": code, "failures": []}])
            self.assertEqual(bool(passed), code in (0, 1))

    def test_failed_case_and_missing_or_duplicate_results_deny(self):
        row = {"id": "foundation.one", "passed": False, "result_code": 0, "failures": ["wrong life"]}
        self.assertFalse(self.execute([row], 1))
        for rows in ([], [row, row], [{**row, "id": "foundation.other"}], [{**row, "passed": True}]):
            with self.assertRaisesRegex(ValueError, "case results"):
                self.execute(rows, 1)
        with self.assertRaisesRegex(ValueError, "runner failed"):
            self.execute([row], 2)
        with self.assertRaisesRegex(ValueError, "status disagrees"):
            self.execute([row], 0)

    def test_set_runner_uses_strict_oracle_and_refuses_wrong_report_id(self):
        def child(command, **_):
            self.assertIn("TST", command)
            self.assertIn("--oracle-ids", command)
            report = Path(command[command.index("--json-report") + 1])
            report.write_text(json.dumps({"cases": [{"id": "set.TST.other", "passed": True,
                                                      "result_code": 0, "failures": []}]}))
            return subprocess.CompletedProcess(command, 0)
        with patch.object(proof.subprocess, "run", side_effect=child):
            with self.assertRaisesRegex(ValueError, "case results"):
                proof._execute_cases(Path("/checkout"), Path("/adapter"), frozenset({"set.TST.real"}),
                                     Path("/prepared/compliance"), suite="TST", oracle_ids=True)

    def test_adapter_path_comes_from_owned_cargo_build(self):
        messages = [
            {"reason": "compiler-artifact", "target": {"name": proof.ADAPTER, "kind": ["bin"]},
             "executable": "/build/fast/adapter"},
            {"reason": "build-finished", "success": True},
        ]
        with patch.object(proof.subprocess, "run", return_value=subprocess.CompletedProcess(
                [], 0, "\n".join(json.dumps(row) for row in messages))) as run:
            self.assertEqual(proof._build_adapter(Path("/checkout")), Path("/build/fast/adapter"))
            self.assertIn("--locked", run.call_args.args[0])
        messages[-1]["success"] = False
        with patch.object(proof.subprocess, "run", return_value=subprocess.CompletedProcess(
                [], 0, "\n".join(json.dumps(row) for row in messages))):
            with self.assertRaisesRegex(ValueError, "successful adapter"):
                proof._build_adapter(Path("/checkout"))


if __name__ == "__main__":
    unittest.main()
