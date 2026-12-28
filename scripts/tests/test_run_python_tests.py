from __future__ import annotations

import importlib.util
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock


SCRIPT = Path(__file__).resolve().parents[1] / "run-python-tests.py"
SPEC = importlib.util.spec_from_file_location("vizier_python_tests", SCRIPT)
assert SPEC is not None and SPEC.loader is not None
runner = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = runner
SPEC.loader.exec_module(runner)


class PythonTestRunnerTests(unittest.TestCase):
    def test_discovery_and_results_are_stably_ordered(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            later = root / "test_z.py"
            earlier = root / "test_a.py"
            later.write_text("print('later')\n", encoding="utf-8")
            earlier.write_text("print('earlier')\n", encoding="utf-8")

            results = runner.execute(runner.discover(root), jobs=2)

            self.assertEqual(
                [result.path.name for result in results], ["test_a.py", "test_z.py"]
            )
            self.assertEqual([result.output for result in results], ["earlier\n", "later\n"])

    def test_discovery_includes_python_and_javascript_modules(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in ("test_b.mjs", "test_a.py", "helper.py"):
                (root / name).write_text("", encoding="utf-8")
            self.assertEqual(
                [path.name for path in runner.discover(root)],
                ["test_a.py", "test_b.mjs"],
            )

    def test_module_failure_is_preserved(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "test_failure.py"
            path.write_text("raise SystemExit(7)\n", encoding="utf-8")

            [result] = runner.execute([path], jobs=1)

            self.assertEqual(result.returncode, 7)

    def test_a_module_without_an_entry_point_still_runs_its_cases(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "test_no_entry_point.py"
            path.write_text(
                "import unittest\n\n\nclass Cases(unittest.TestCase):\n"
                "    def test_fails(self):\n        self.fail('reached')\n",
                encoding="utf-8",
            )
            result = runner.run_module(path)

            self.assertNotEqual(result.returncode, 0, result.output)
            self.assertIn("reached", result.output)

    def test_repository_imports_work_without_an_operator_pythonpath(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "test_pipeline_import.py"
            path.write_text(
                "import repository_paths\nprint('repository import works')\n",
                encoding="utf-8",
            )
            with mock.patch.dict("os.environ", {"PYTHONPATH": ""}):
                result = runner.run_module(path)

            self.assertEqual(result.returncode, 0, result.output)
            self.assertEqual(result.output, "repository import works\n")



if __name__ == "__main__":
    unittest.main()
