"""Generation hands checked private inputs to the real runner loader."""
from contextlib import redirect_stdout
import importlib.util
import io
import os
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
sys.path.insert(0, str(ROOT / "compliance/runner"))
from mtg_compliance import cli, corpus
from mtg_compliance.syntax import Limits

spec = importlib.util.spec_from_file_location("integrated_prepare", ROOT / "scripts/prepare-compliance-corpus.py")
prepare = importlib.util.module_from_spec(spec)
spec.loader.exec_module(prepare)


class IntegratedPreparationTests(unittest.TestCase):
    def setUp(self):
        directory = self.enterContext(tempfile.TemporaryDirectory())
        self.source = Path(directory).resolve() / "source"
        self.output = Path(directory).resolve() / "output"
        self.relative = Path("cases/foundation/01-life/bolt-damages-player.mtg")
        case = self.source / "compliance" / self.relative
        case.parent.mkdir(parents=True)
        for suffix in (".mtg", ".check"):
            shutil.copyfile((ROOT / "compliance" / self.relative).with_suffix(suffix), case.with_suffix(suffix))
        shutil.copyfile(ROOT / "compliance/corpus.conf", self.source / "compliance/corpus.conf")
        coverage = self.source / "compliance/coverage"
        coverage.mkdir()
        (coverage / "comprehensive-source.conf").write_text(
            'rules_release = "mcr-2026-08-07"\nrules_sha256 = "fixture"\n'
            + ''.join(f'[[rules]]\nnumber = "{number}"\ndisposition = "pending"\n'
                      for number in ("119.2", "120.3a", "601.2")))
        (coverage / "sets.conf").write_text(
            'coverage_version = 1\noracle_release = "oracle-2026-08-22"\nsets = []\n')
        (self.source / "fixtures/card-support").mkdir(parents=True)
        self.enterContext(mock.patch.dict(os.environ, {"VIZIER_GENERATION_CACHE": "off",
                            "VIZIER_COMPREHENSIVE_RULES": str(self.source / "absent-rules")}))
        self.enterContext(mock.patch.object(prepare, "ROOT", self.source))
        # Small synthetic roots exercise handoff plumbing, not bulk process workers.
        self.enterContext(mock.patch.object(prepare.os, "cpu_count", return_value=1))

    def test_generator_outputs_match_the_separate_process(self):
        with redirect_stdout(io.StringIO()):
            with mock.patch.object(prepare, "ROOT", ROOT):
                original = prepare.generate(self.source, self.output / "separate", [])
            shutil.copytree(self.source / "compliance", self.output / "together/compliance")
            retained = []
            actual = prepare.generate_in_process(
                self.source, self.output / "together", [], on_cases=lambda cases, limits: retained.append((cases, limits)))
        self.assertEqual(actual, original)
        cases, limits = retained[0]
        self.assertEqual(limits, Limits())
        self.assertEqual(len(cases), 1)
        case = next(iter(cases.values()))
        self.assertEqual(case.input_path, self.output / "together/compliance" / self.relative)
        self.assertEqual(case.input_document.statements[0].span.source, str(case.input_path))
        for relative, contents in actual["outputs"].items():
            self.assertEqual((self.output / "together" / relative).read_text(), contents)

    def test_private_copy_keeps_bytes_and_isolates_writes_and_deletion(self):
        source = self.source / "compliance"
        case = source / self.relative
        # Generation must be able to rewrite private inputs even when the
        # original fixtures are read-only. Links remain independent copies.
        case.chmod(0o444)
        link = source / "linked.mtg"
        link.symlink_to(case)
        before = {path.relative_to(source): path.read_bytes()
                  for path in source.rglob("*") if path.is_file()}
        prepare.prepare(self.source, self.output, [], producer=lambda *args: None)
        copied = self.output / "compliance"
        self.assertEqual(before, {path.relative_to(copied): path.read_bytes()
                                 for path in copied.rglob("*") if path.is_file()})
        self.assertFalse((copied / "linked.mtg").is_symlink())
        (copied / self.relative).write_text("changed")
        (copied / "linked.mtg").write_text("changed link")
        shutil.rmtree(copied)
        self.assertEqual(case.read_bytes(), before[self.relative])
        self.assertEqual(link.read_bytes(), before[self.relative])

    def test_integrated_command_parses_each_case_once_and_preserves_runner_exit(self):
        def consume(arguments, *, prepared_cases):
            root = Path(arguments[arguments.index("--root") + 1])
            self.assertEqual(arguments[-2:], ["test", "all"])
            self.assertIsNotNone(prepared_cases)
            cases = corpus._load_cases(root, prepared_cases.limits, prepared_cases)
            self.assertEqual(len(cases), 1)
            return 23
        with (mock.patch.object(cli, "main", side_effect=consume),
              mock.patch.object(corpus, "_parse_case", wraps=corpus._parse_case.__wrapped__) as parse,
              redirect_stdout(io.StringIO())):
            status = prepare.main(["--output-root", str(self.output), "--run", "test", "all"])
        self.assertEqual(status, 23)
        self.assertEqual(parse.call_count, 1)

    def test_pending_cases_stay_in_the_validation_handoff(self):
        case = self.source / "compliance" / self.relative
        pending = case.with_name("pending.mtg")
        pending.write_text(case.read_text().replace(
            "foundation.life.bolt_damages_player", "set.ARN.pending"))
        shutil.copyfile(case.with_suffix(".check"), pending.with_suffix(".check"))
        shutil.copytree(self.source / "compliance", self.output / "compliance")
        retained = []
        with redirect_stdout(io.StringIO()):
            record = prepare.generate_in_process(
                self.source, self.output, ["set.ARN.pending"],
                on_cases=lambda cases, limits: retained.append(cases))
        self.assertEqual(len(retained[0]), 2)
        self.assertIn("from 1 cases", record["summary"])
        self.assertNotIn('"set.ARN.pending"', record["outputs"]["compliance/coverage/comprehensive.conf"])

    def test_cache_hit_has_no_prior_run_case_handoff(self):
        observed = []
        with (mock.patch.dict(os.environ, {"VIZIER_GENERATION_CACHE": "use",
                                          "VIZIER_GENERATION_CACHE_DIR": str(self.source / "cache")}),
              mock.patch.object(prepare, "input_key", return_value={"fixture": "same"}),
              mock.patch.object(cli, "main", side_effect=lambda args, **kw: observed.append(kw["prepared_cases"]) or 0),
              mock.patch.object(prepare, "generate_in_process", wraps=prepare.generate_in_process) as generate,
              redirect_stdout(io.StringIO())):
            for name in ("first", "second"):
                self.assertEqual(prepare.main(["--output-root", str(self.output / name),
                                               "--run", "check"]), 0)
        self.assertEqual(generate.call_count, 1)
        self.assertIsNotNone(observed[0])
        self.assertIsNone(observed[1])

    def test_other_worktrees_cannot_run_with_the_wrong_imported_grammar(self):
        other = self.source / "other"
        with self.assertRaisesRegex(ValueError, "grammar"):
            prepare.generate_in_process(other, self.output, [])
        with (self.assertRaises(SystemExit) as error, mock.patch.object(prepare, "prepare") as produce):
            prepare.main(["--source-root", str(other), "--run", "check"])
        self.assertEqual(error.exception.code, 2)
        produce.assert_not_called()


if __name__ == "__main__":
    unittest.main()
