"""A packet's gates hold its measured bench board keys while the tests run; the integrator re-records them."""

from contextlib import contextmanager, nullcontext, redirect_stdout
import io
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
REPO = SCRIPTS.parent
sys.path.insert(0, str(SCRIPTS))

import card_agent_gate_bench_keys as gate  # noqa: E402
import card_agent_tools as tools  # noqa: E402

BASE = {"combat": "a" * 64, "opening": "b" * 64}
PACKAGES = ["vizier-content-magic", "vizier-magic"]


class RerecordedTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.path = self.root / gate.FIXTURE
        self.path.parent.mkdir(parents=True)
        self.original = gate.bench.render(BASE).encode()
        self.path.write_bytes(self.original)
        for command in (("init", "-q"), ("add", "."), ("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "base")):
            subprocess.run(("git", *command), cwd=self.root, check=True, capture_output=True)

    def measuring(self, keys):
        return mock.patch.object(gate, "measure", return_value=keys)

    def test_a_profile_bump_runs_the_tests_on_the_measured_keys_and_the_base_record_returns(self):
        measured = {"combat": "c" * 64, "opening": "d" * 64}
        with self.measuring(measured), gate.rerecorded(self.root, {}, PACKAGES) as note:
            self.assertIn("moves 2 bench board key(s) (combat, opening)", note)
            self.assertIn("not a needs_foundation or needs_review result", note)
            self.assertEqual(self.path.read_text(), gate.bench.render(measured))
        self.assertEqual(self.path.read_bytes(), self.original)

    def test_the_base_record_returns_when_the_tests_fail(self):
        with self.measuring({**BASE, "combat": "c" * 64}):
            with self.assertRaisesRegex(RuntimeError, "tests failed"):
                with gate.rerecorded(self.root, {}, PACKAGES):
                    raise RuntimeError("tests failed")
        self.assertEqual(self.path.read_bytes(), self.original)

    def test_unchanged_keys_yield_nothing(self):
        with self.measuring(dict(BASE)), gate.rerecorded(self.root, {}, PACKAGES) as note:
            self.assertIsNone(note)
            self.assertEqual(self.path.read_bytes(), self.original)

    def test_a_diff_that_does_not_test_vizier_mtg_measures_nothing(self):
        with mock.patch.object(gate, "measure", side_effect=AssertionError("must not measure")):
            with gate.rerecorded(self.root, {}, ["vizier-content-magic"]) as note:
                self.assertIsNone(note)

    def test_a_worktree_that_carries_the_record_is_refused_before_measuring(self):
        self.path.write_text(gate.bench.render({**BASE, "opening": "e" * 64}))
        with mock.patch.object(gate, "measure", side_effect=AssertionError("must not measure")):
            with self.assertRaisesRegex(ValueError, "never carries it"):
                with gate.rerecorded(self.root, {}, PACKAGES):
                    pass

    def test_a_tree_without_the_record_has_nothing_to_measure(self):
        self.path.unlink()
        with mock.patch.object(gate, "measure", side_effect=AssertionError("must not measure")):
            with gate.rerecorded(self.root, {}, PACKAGES) as note:
                self.assertIsNone(note)


class GateTests(unittest.TestCase):
    def test_the_note_is_printed_and_the_package_tests_run_inside_it(self):
        job = {"job_kind": "typed-foundation", "base_commit": "0" * 40, "evidence": {}}
        held = []

        @contextmanager
        def rerecorded(root, environment, packages):
            held.append(True)
            yield "bench board keys: this tree moves 6 bench board key(s)"
            held.pop()

        def package_tests(*arguments):
            self.assertEqual(held, [True])

        output = io.StringIO()
        with mock.patch.object(tools, "changed_paths", return_value=["crates/vizier-magic-state/src/state/topology.rs"]), \
                mock.patch.object(tools, "checked"), \
                mock.patch.object(tools, "run_package_tests", side_effect=package_tests) as run_tests, \
                mock.patch.object(tools.gate_characterization, "rerecorded", return_value=nullcontext()), \
                mock.patch.object(tools.gate_bench_keys, "rerecorded", rerecorded), redirect_stdout(output):
            tools.run_gates(REPO, job, {}, REPO / "target")
        self.assertIn("moves 6 bench board key(s)", output.getvalue())
        run_tests.assert_called_once()

    def test_the_grant_failure_tells_how_to_restore_the_record(self):
        message = str(tools.grant_failure("paths exceed the job grant", [gate.FIXTURE]))
        self.assertIn(f"git checkout BASE -- {gate.FIXTURE}", message)
        self.assertIn("integrator re-records the bench board keys", message)


if __name__ == "__main__":
    unittest.main()
