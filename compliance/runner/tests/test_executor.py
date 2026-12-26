from dataclasses import replace
from pathlib import Path
import sys
import time
import tempfile
import os
import unittest
from unittest.mock import patch

from mtg_compliance.corpus import Case, Suite
from mtg_compliance.executor import ExecutionConfig, run_batch, run_single
from mtg_compliance.check_format import deserialize_check
from mtg_compliance.syntax import parse_document
from support import Corpus


ROOT = Path(__file__).resolve().parents[2]
FAKE = Path(__file__).resolve().parent / "fake_adapter.py"


def synthetic(case_id: str) -> Case:
    source = f"""compliance = 3;
id = "{case_id}";
case = "Synthetic runner case";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
state {{}}
actions {{ A pass priority; }}
""".encode()
    expected = b"legal; A.life = 17;\n"
    path = Path(f"cases/{case_id}.mtg")
    return Case(
        case_id,
        path,
        path.with_suffix(".check"),
        source,
        expected,
        parse_document(source.decode(), "input", str(path)),
        deserialize_check(expected, str(path.with_suffix(".check"))),
        (),
        (),
    )


class ExecutorTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.corpus = Corpus.load(ROOT)
        cls.command = (sys.executable, str(FAKE))

    def test_single_and_batch_pass_same_legal_case(self) -> None:
        suite = Suite(
            "transport-contract",
            "portability",
            Path("transport-contract.conf"),
            ("foundation.life.bolt_damages_player",),
        )
        single = run_single(self.corpus, suite, ExecutionConfig(self.command, 2, "single", 2))
        batch = run_batch(self.corpus, suite, ExecutionConfig(self.command, 2, "batch", 2))
        self.assertTrue(all(result.passed for result in single))
        self.assertEqual(
            [(result.case_id, result.result_code, result.failures) for result in single],
            [(result.case_id, result.result_code, result.failures) for result in batch],
        )

    def test_legacy_adapters_do_not_receive_oracle_id_cases(self) -> None:
        suite = Suite(
            "transport-contract",
            "portability",
            Path("transport-contract.conf"),
            ("foundation.life.bolt_damages_player", "foundation.casting.bolt_targets_controller"),
        )
        for runner, transport in ((run_single, "single"), (run_batch, "batch")):
            with self.subTest(transport=transport):
                config = ExecutionConfig((*self.command, "--legacy"), 1, transport, 2)
                results = {result.case_id: result for result in runner(self.corpus, suite, config)}
                refusal = results["foundation.life.bolt_damages_player"]
                self.assertEqual(refusal.result_code, 3)
                self.assertIn("oracle_id_v1", refusal.result_diagnostic)
                self.assertTrue(results["foundation.casting.bolt_targets_controller"].passed)

    def test_outside_game_ids_require_the_specific_capability(self) -> None:
        original = synthetic("fake.outside_ids")
        source = original.source.replace(b"compliance = 3", b"compliance = 5").replace(
            b"state {}",
            b'state { player A { outside_game = [oracle "4457ed35-7c10-48c8-9776-456485fdf070"]; } }',
        )
        outside = replace(original, source=source, input_document=parse_document(source.decode(), "input"))
        bolt = self.corpus.cases["foundation.life.bolt_damages_player"]
        corpus = replace(self.corpus, cases={outside.case_id: outside, bolt.case_id: bolt})
        suite = Suite("outside-ids", "portability", Path("outside.conf"), tuple(corpus.cases))
        for runner, transport in ((run_single, "single"), (run_batch, "batch")):
            with self.subTest(transport=transport):
                results = {result.case_id: result for result in runner(
                    corpus, suite, ExecutionConfig(self.command, 1, transport, 2)
                )}
                self.assertEqual(results[outside.case_id].result_code, 3)
                self.assertIn("oracle_id_outside_game_v1", results[outside.case_id].result_diagnostic)
                self.assertTrue(results[bolt.case_id].passed)

    def test_case_budgets_read_the_adapter_process_cpu_on_both_transports(self) -> None:
        """A loaded host stretches wall time; the budget reads what the case cost.

        The single transport reaps its child, so its rusage is the cost; a
        batch worker lives on, so its process clock is read around the request.
        """
        suite = Suite(
            "transport-contract",
            "portability",
            Path("transport-contract.conf"),
            ("foundation.life.bolt_damages_player",),
        )
        for runner, transport in ((run_single, "single"), (run_batch, "batch")):
            with self.subTest(transport=transport):
                [result] = runner(self.corpus, suite, ExecutionConfig(self.command, 1, transport, 2))
                self.assertTrue(result.passed)
                self.assertEqual(result.clock, "process-cpu")
                self.assertGreater(result.wall_seconds, 0.0)
                self.assertGreaterEqual(result.elapsed_seconds, 0.0)
                self.assertLessEqual(result.elapsed_seconds, result.wall_seconds + 0.02)

    def test_crashed_batch_worker_is_a_case_failure_and_restarts(self) -> None:
        crash = synthetic("fake.crash")
        legal = synthetic("fake.legal")
        corpus = replace(
            self.corpus,
            cases={**self.corpus.cases, crash.case_id: crash, legal.case_id: legal},
        )
        suite = Suite(
            "synthetic",
            "foundation",
            Path("synthetic.conf"),
            (crash.case_id, legal.case_id),
        )
        results = run_batch(corpus, suite, ExecutionConfig(self.command, 1, "batch", 1))
        by_id = {result.case_id: result for result in results}
        self.assertFalse(by_id["fake.crash"].passed)
        self.assertTrue(by_id["fake.legal"].passed)

    def test_hung_batch_worker_respects_timeout(self) -> None:
        case = synthetic("fake.hang")
        corpus = replace(self.corpus, cases={**self.corpus.cases, case.case_id: case})
        suite = Suite("synthetic", "foundation", Path("synthetic.conf"), (case.case_id,))
        started = time.monotonic()
        results = run_batch(corpus, suite, ExecutionConfig(self.command, 1, "batch", 0.1))
        self.assertLess(time.monotonic() - started, 2)
        self.assertFalse(results[0].passed)
        self.assertIn("timed out", results[0].failures[0].message)

    def test_a_timed_out_case_runs_once_more_on_a_fresh_worker(self) -> None:
        """An overloaded host timed out deterministic cases (2026-10-17); one rerun passes them, a hang still fails."""
        case = synthetic("fake.hang-once")
        corpus = replace(self.corpus, cases={**self.corpus.cases, case.case_id: case})
        suite = Suite("synthetic", "foundation", Path("synthetic.conf"), (case.case_id,))
        with tempfile.TemporaryDirectory() as directory, patch.dict(
                os.environ, {"FAKE_ADAPTER_HANG_ONCE": str(Path(directory) / "hung")}):
            # The limit also covers the start of each worker, which took more than half a second at load 100.
            results = run_batch(corpus, suite, ExecutionConfig(self.command, 1, "batch", 4))
            self.assertTrue((Path(directory) / "hung").exists())
        self.assertTrue(results[0].passed, results[0].failures)

    def test_malformed_adapter_output_is_a_typed_case_failure(self) -> None:
        case = synthetic("fake.malformed")
        corpus = replace(self.corpus, cases={**self.corpus.cases, case.case_id: case})
        suite = Suite("synthetic", "foundation", Path("synthetic.conf"), (case.case_id,))
        for runner, transport in ((run_single, "single"), (run_batch, "batch")):
            with self.subTest(transport=transport):
                results = runner(
                    corpus,
                    suite,
                    ExecutionConfig(self.command, 1, transport, 1),
                )
                self.assertFalse(results[0].passed)
                self.assertIn("expected observation header", results[0].failures[0].message)


if __name__ == "__main__":
    unittest.main()
