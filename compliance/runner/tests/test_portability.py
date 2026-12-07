from pathlib import Path
import subprocess
import sys
import unittest

from mtg_compliance.executor import (
    ExecutionConfig,
    adapter_capabilities,
    run_batch,
    run_single,
)
from mtg_compliance.protocol import read_ready, read_result, write_case
from support import Corpus


ROOT = Path(__file__).resolve().parents[2]
EXAMPLE = ROOT / "example_adapter.py"


class PortabilityTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.corpus = Corpus.load(ROOT)
        cls.command = (sys.executable, str(EXAMPLE))

    def test_independent_adapter_passes_named_portability_suite_in_both_modes(self) -> None:
        suite = self.corpus.suite("portability")
        single = run_single(
            self.corpus,
            suite,
            ExecutionConfig(self.command, len(suite.case_ids), "single", 2),
        )
        batch = run_batch(
            self.corpus,
            suite,
            ExecutionConfig(self.command, 1, "batch", 2),
        )
        self.assertTrue(all(result.passed for result in single))
        self.assertEqual(
            [(result.case_id, result.result_code, result.failures) for result in single],
            [(result.case_id, result.result_code, result.failures) for result in batch],
        )

    def test_capabilities_are_portable(self) -> None:
        metadata = adapter_capabilities(self.command, 2)
        self.assertIn("portability_seed_v1", metadata["capabilities"])
        self.assertIn("oracle_id_v1", metadata["capabilities"])
        self.assertIn(5, metadata["grammar_versions"])

    def test_typed_unsupported_results_are_portable(self) -> None:
        source = self.corpus.cases["foundation.life.bolt_damages_player"].source.replace(
            b"4457ed35-7c10-48c8-9776-456485fdf070", b"d4a3c9a5-3c91-4135-a19d-98eb5bcf5e00"
        )
        single = subprocess.run(
            [*self.command, "run"],
            input=source,
            capture_output=True,
            check=False,
            timeout=2,
        )
        self.assertEqual(single.returncode, 3)
        self.assertIn(b"unsupported portability fixture", single.stdout)

        process = subprocess.Popen(
            [*self.command, "batch"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        assert process.stdin is not None
        assert process.stdout is not None
        process.stdin.write(b"MTCB 2\n")
        process.stdin.flush()
        ready = read_ready(process.stdout, 4096, 65_536)
        self.assertEqual(ready.version, 2)
        write_case(process.stdin, 7, source)
        result = read_result(process.stdout, 4096, 1_048_576)
        self.assertEqual((result.request_id, result.result_code), (7, 3))
        process.stdin.close()
        process.wait(timeout=2)
        assert process.stderr is not None
        process.stderr.close()
        process.stdout.close()

    def test_oracle_id_errors_preserve_missing_card_distinction(self) -> None:
        source = self.corpus.cases["foundation.life.bolt_damages_player"].source
        bolt = b"4457ed35-7c10-48c8-9776-456485fdf070"
        self.assertIn(bolt, source)
        cases = {
            "known but absent": (source.replace(bolt, b"d4a3c9a5-3c91-4135-a19d-98eb5bcf5e00"), 3),
            "unknown": (source.replace(bolt, b"ffffffff-ffff-ffff-ffff-ffffffffffff"), 2),
            "wrong release": (source.replace(b"oracle-2026-08-22", b"oracle-1900-01-01"), 2),
        }
        for label, (fixture, code) in cases.items():
            with self.subTest(label=label):
                result = subprocess.run(
                    [*self.command, "run"], input=fixture, capture_output=True,
                    check=False, timeout=2,
                )
                self.assertEqual(result.returncode, code, result.stdout)

if __name__ == "__main__":
    unittest.main()
