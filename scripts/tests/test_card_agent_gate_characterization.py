"""A packet's gates classify characterization drift; only a moved command trace is the editor's to repair."""

from contextlib import contextmanager, nullcontext, redirect_stdout
import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
REPO = SCRIPTS.parent
sys.path.insert(0, str(SCRIPTS))

import card_agent_gate_characterization as gate  # noqa: E402
import card_agent_tools as tools  # noqa: E402


def baseline(moves=None):
    """A valid 24-case baseline; `moves` maps a case index to the keys to change."""
    moves = moves or {}
    cases = []
    for index in range(24):
        case = {"cluster": "specialized", "card": f"Card {index}", "case": f"compliance/cases/sets/TST/c{index:02d}.mtg",
                "command_trace_hash": f"{index:064x}", "event_chain_hash": f"{index + 100:064x}"}
        for key in moves.get(index, ()):
            case[key] = "f" * 64
        cases.append(case)
    return json.dumps({"schema": 1, "hash_domains": {"event": "v1"}, "cases": cases}, indent=2).encode() + b"\n"


class MovedTests(unittest.TestCase):
    def test_unchanged_and_event_chain_moves_are_told_apart(self):
        self.assertEqual(gate.moved(baseline(), baseline()), [])
        self.assertEqual(gate.moved(baseline(), baseline({3: ("event_chain_hash",), 7: ("event_chain_hash",)})),
                         ["compliance/cases/sets/TST/c03.mtg", "compliance/cases/sets/TST/c07.mtg"])

    def test_a_moved_command_trace_is_the_editors_behavior_change(self):
        with self.assertRaisesRegex(ValueError, r"command traces moved for compliance/cases/sets/TST/c05\.mtg.*never command traces"):
            gate.moved(baseline(), baseline({5: ("command_trace_hash", "event_chain_hash"), 6: ("event_chain_hash",)}))

    def test_the_lowering_reset_rerecords_a_moved_command_trace(self):
        moves = baseline({5: ("command_trace_hash", "event_chain_hash"), 6: ("event_chain_hash",)})
        self.assertEqual(gate.moved(baseline(), moves, reset=True),
                         ["compliance/cases/sets/TST/c05.mtg", "compliance/cases/sets/TST/c06.mtg"])
        with self.assertRaisesRegex(ValueError, "identity moved"):
            gate.moved(baseline(), baseline({2: ("card",)}), reset=True)

    def test_a_moved_identity_is_refused(self):
        with self.assertRaisesRegex(ValueError, "identity moved"):
            gate.moved(baseline(), baseline({2: ("card",)}))


class RerecordedTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.path = self.root / gate.BASELINE
        self.path.parent.mkdir(parents=True)
        self.path.write_bytes(baseline())
        for command in (("init", "-q"), ("add", "."), ("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "base")):
            subprocess.run(("git", *command), cwd=self.root, check=True, capture_output=True)

    def recomputing(self, value):
        def recompute(root, environment):
            (root / gate.BASELINE).write_bytes(value)
            return value
        return mock.patch.object(gate, "recompute", side_effect=recompute)

    def test_moved_event_chains_stand_in_during_the_tests_and_the_base_copy_returns(self):
        recomputed = baseline({4: ("event_chain_hash",)})
        with self.recomputing(recomputed), gate.rerecorded(self.root, {}) as note:
            self.assertIn("1 retained event chain(s) move (compliance/cases/sets/TST/c04.mtg)", note)
            self.assertIn("not a needs_foundation", note)
            self.assertEqual(self.path.read_bytes(), recomputed)
        self.assertEqual(self.path.read_bytes(), baseline())

    def test_an_unchanged_baseline_yields_nothing_and_is_restored_byte_for_byte(self):
        rewritten = json.dumps(json.loads(baseline())).encode()  # the same value, formatted otherwise
        with self.recomputing(rewritten), gate.rerecorded(self.root, {}) as note:
            self.assertIsNone(note)
            self.assertEqual(self.path.read_bytes(), baseline())

    def test_a_moved_command_trace_fails_and_still_restores_the_file(self):
        with self.recomputing(baseline({1: ("command_trace_hash",)})):
            with self.assertRaisesRegex(ValueError, "command traces moved"):
                with gate.rerecorded(self.root, {}):
                    self.fail("the tests must not run")
        self.assertEqual(self.path.read_bytes(), baseline())

    def test_the_open_reset_notes_a_moved_command_trace_instead_of_failing(self):
        policy = self.root / "policy/serialized-boundaries.json"
        policy.parent.mkdir(parents=True, exist_ok=True)
        policy.write_text(json.dumps({"reset": {"design": "d", "opened": "2026-12-11", "obligation": "o"}}))
        with self.recomputing(baseline({1: ("command_trace_hash",)})), gate.rerecorded(self.root, {}) as note:
            self.assertIn("1 retained case(s) move (compliance/cases/sets/TST/c01.mtg) while the Oracle lowering "
                          "reset is open", note)
        self.assertEqual(self.path.read_bytes(), baseline())

    def test_a_worktree_that_already_changed_the_baseline_is_refused_before_recomputing(self):
        self.path.write_bytes(baseline({0: ("event_chain_hash",)}))
        with mock.patch.object(gate, "recompute", side_effect=AssertionError("must not recompute")):
            with self.assertRaisesRegex(ValueError, "never carries it"):
                with gate.rerecorded(self.root, {}):
                    pass

    def test_a_tree_without_a_baseline_has_nothing_to_classify(self):
        self.path.unlink()
        with mock.patch.object(gate, "recompute", side_effect=AssertionError("must not recompute")):
            with gate.rerecorded(self.root, {}) as note:
                self.assertIsNone(note)


class GateTests(unittest.TestCase):
    """The tests stage prints the note, and a refused drift is one aggregated gate failure."""

    def run_gates(self, rerecorded):
        job = {"job_kind": "parsed-consumer", "base_commit": "0" * 40, "evidence": {}}
        output = io.StringIO()
        with mock.patch.object(tools, "changed_paths", return_value=["crates/vizier-magic/src/game.rs"]), \
                mock.patch.object(tools, "checked"), mock.patch.object(tools, "run_package_tests") as package_tests, \
                mock.patch.object(tools.gate_characterization, "rerecorded", rerecorded), \
                mock.patch.object(tools.gate_bench_keys, "rerecorded", return_value=nullcontext()), redirect_stdout(output):
            tools.run_gates(REPO, job, {}, REPO / "target")
        return output.getvalue(), package_tests

    def test_the_note_is_printed_before_the_package_tests_run(self):
        @contextmanager
        def rerecorded(root, environment):
            yield "characterization: 2 retained event chain(s) move"
        output, package_tests = self.run_gates(rerecorded)
        self.assertIn("2 retained event chain(s) move", output)
        package_tests.assert_called_once()

    def test_a_moved_command_trace_is_reported_with_the_other_gate_findings(self):
        @contextmanager
        def rerecorded(root, environment):
            raise ValueError("characterization: command traces moved for compliance/cases/sets/TST/c01.mtg")
            yield
        with self.assertRaisesRegex(ValueError, "package tests: characterization: command traces moved"):
            self.run_gates(rerecorded)

    def test_the_grant_failure_tells_how_to_restore_an_interrupted_recompute(self):
        message = str(tools.grant_failure("paths exceed the job grant", [gate.BASELINE]))
        self.assertIn(f"git checkout BASE -- {gate.BASELINE}", message)
        self.assertIn("not a needs_foundation", message)


if __name__ == "__main__":
    unittest.main()
