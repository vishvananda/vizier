from contextlib import redirect_stdout
from dataclasses import replace
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest

from mtg_compliance.check_format import deserialize_check
from mtg_compliance.cli import _print_report, _write_json
from mtg_compliance.corpus import Suite
from mtg_compliance.executor import (
    CaseResult,
    ExecutionConfig,
    RESULT_DIAGNOSTIC_LIMIT,
    _failure_diagnostic,
    run_batch,
    run_single,
    stderr_excerpt,
)
from mtg_compliance.expectation import MatchFailure
from support import Corpus
from test_executor import FAKE, ROOT, synthetic


class FailureDiagnosticTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.corpus = Corpus.load(ROOT)

    def run_cases(self, cases, transport, diagnostic_limit=None):
        manifest = self.corpus.manifest
        if diagnostic_limit is not None:
            manifest = {
                **manifest,
                "limits": {**manifest["limits"], "diagnostic_bytes": diagnostic_limit},
            }
        corpus = replace(
            self.corpus,
            manifest=manifest,
            cases={**self.corpus.cases, **{case.case_id: case for case in cases}},
        )
        suite = Suite("diagnostics", "foundation", Path("diagnostics.conf"),
                      tuple(case.case_id for case in cases))
        runner = run_single if transport == "single" else run_batch
        return runner(corpus, suite, ExecutionConfig((sys.executable, str(FAKE)), 1, transport, 1))

    def test_failure_payloads_preserve_categories_and_match_failures(self):
        values = [
            ("illegal", 1, "fake typed rejection"),
            ("invalid", 2, "fake invalid fixture"),
            ("unsupported", 3, "fake unsupported capability"),
            ("fault", 4, "fake engine fault"),
        ]
        cases = [synthetic(f"fake.{suffix}") for suffix, _, _ in values]
        for transport in ("single", "batch"):
            with self.subTest(transport=transport):
                results = {result.case_id: result for result in self.run_cases(cases, transport)}
                for suffix, category, diagnostic in values:
                    result = results[f"fake.{suffix}"]
                    self.assertEqual(result.result_code, category)
                    self.assertEqual(result.failures, (
                        MatchFailure(f"expected legal; adapter returned category {category}"),
                    ))
                    self.assertEqual(result.result_diagnostic, diagnostic)

    def test_passing_cases_and_category_zero_never_retain_payloads(self):
        illegal = replace(synthetic("fake.expected.illegal"),
                          expected_document=deserialize_check(b"illegal;", "<check>"))
        mismatch = replace(synthetic("fake.assertion_mismatch"),
                           expected_document=deserialize_check(b"legal; A.life = 99;", "<check>"))
        for transport in ("single", "batch"):
            with self.subTest(transport=transport):
                results = self.run_cases([illegal, mismatch, synthetic("fake.legal")], transport)
                self.assertEqual(sum(result.passed for result in results), 2)
                self.assertTrue(all(result.result_diagnostic == "" for result in results))
                output = io.StringIO()
                with redirect_stdout(output):
                    _print_report(results)
                self.assertNotIn("Adapter RESULT diagnostic", output.getvalue())
                with tempfile.TemporaryDirectory() as directory:
                    path = Path(directory) / "report.json"
                    _write_json(path, results)
                    self.assertTrue(all("result_diagnostic" not in case
                                        for case in json.loads(path.read_text())["cases"]))

    def test_console_and_report_show_bounded_escaped_exact_response(self):
        for transport in ("single", "batch"):
            with self.subTest(transport=transport):
                results = self.run_cases([synthetic("fake.hostile_diagnostic")], transport)
                diagnostic = results[0].result_diagnostic
                self.assertIn("activation choice must be a mana kind", diagnostic)
                self.assertIn(r"\n\u001b[31mFORGED\r\u0000\t", diagnostic)
                self.assertIn(r"\\xff\u202e", diagnostic)
                self.assertTrue(diagnostic.endswith("... [truncated]"))
                self.assertLessEqual(len(diagnostic.encode("ascii")), RESULT_DIAGNOSTIC_LIMIT)
                self.assertTrue(all(32 <= ord(character) < 127 for character in diagnostic))
                output = io.StringIO()
                with redirect_stdout(output):
                    _print_report(results)
                self.assertIn("Adapter RESULT diagnostic: " + diagnostic, output.getvalue())
                self.assertEqual(len(output.getvalue().splitlines()), 4)
                with tempfile.TemporaryDirectory() as directory:
                    path = Path(directory) / "report.json"
                    _write_json(path, results)
                    report = json.loads(path.read_text())
                    self.assertEqual(report["cases"][0]["result_diagnostic"], diagnostic)
                    self.assertFalse(report["cases"][0]["passed"])
                    self.assertEqual(report["cases"][0]["result_code"], 2)

    def test_manifest_limit_applies_after_escaping_in_both_transports(self):
        for transport in ("single", "batch"):
            with self.subTest(transport=transport):
                results = self.run_cases([synthetic("fake.hostile_diagnostic")], transport, 64)
                self.assertLessEqual(len(results[0].result_diagnostic), 64)
                self.assertTrue(results[0].result_diagnostic.endswith("... [truncated]"))
                self.assertEqual(results[0].result_code, 2)

    def test_default_and_tiny_diagnostics_are_backward_compatible(self):
        result = CaseResult("old", Path("old.mtg"), 0, (), 0.0, 0.0, "wall")
        self.assertEqual(result.result_diagnostic, "")
        failure = (MatchFailure("category mismatch"),)
        for limit in range(20):
            diagnostic = _failure_diagnostic(2, failure, b"\x1b" * 100, limit)
            self.assertLessEqual(len(diagnostic), limit)
            self.assertTrue(all(32 <= ord(character) < 127 for character in diagnostic))
        self.assertEqual(_failure_diagnostic(2, failure, b"", 1024), "")
        self.assertEqual(_failure_diagnostic(0, failure, b"state", 1024), "")
        self.assertEqual(_failure_diagnostic(1, (), b"expected illegal", 1024), "")

    def test_a_crashed_worker_reports_its_stderr_and_not_only_the_closed_pipe(self):
        """A worker that dies before its RESULT frame leaves stderr as the only cause.

        ice-cap-69d62d6d spent two 120-minute attempts on a case whose whole
        console account was `batch worker failure: cannot read batch result:
        unexpected EOF while reading frame header`. That names the pipe the
        panic closed, never the panic.
        """
        panic = b"thread 'main' panicked at crates/vizier-magic/src/game/x.rs:12:\nindex out of bounds\n"
        crashed = CaseResult(
            "fake.crash", Path("crash.mtg"), 4,
            (MatchFailure("batch worker failure: cannot read batch result: "
                          "unexpected EOF while reading frame header"),),
            0.0, 0.0, "wall", panic,
        )

        output = io.StringIO()
        with redirect_stdout(output):
            _print_report([crashed])

        self.assertIn("index out of bounds", output.getvalue())
        self.assertIn("Adapter stderr: ", output.getvalue())
        self.assertNotIn("Adapter RESULT diagnostic", output.getvalue())

    def test_stderr_excerpt_keeps_the_tail_escaped_and_bounded(self):
        """The panic lands at the end, so the tail is the part worth keeping."""
        self.assertEqual(stderr_excerpt(b""), "")
        self.assertEqual(stderr_excerpt(b"panic", 0), "")
        noise = b"\x1b[31m\xff" * 400 + b"panicked here\n"
        for limit in (16, 64, RESULT_DIAGNOSTIC_LIMIT):
            excerpt = stderr_excerpt(noise, limit)
            self.assertLessEqual(len(excerpt), limit)
            self.assertTrue(all(32 <= ord(character) < 127 for character in excerpt))
        self.assertTrue(stderr_excerpt(noise).endswith("panicked here\\n"))
        self.assertIn("[earlier stderr dropped]", stderr_excerpt(noise))


if __name__ == "__main__":
    unittest.main()
