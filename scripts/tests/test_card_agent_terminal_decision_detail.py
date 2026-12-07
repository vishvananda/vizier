"""A runner that fails after writing a decision must not hide that decision.

The runner writes the editor's terminal non-patch decision and can still exit
non-zero afterwards: leftover worktree residue fails `require_clean` on the way
out. The incident then recorded only a `CalledProcessError` naming a long argv.
Packet review ice-cap-7da2b44c stopped that way on 2026-09-19 -- it returned
`needs_foundation` about an architecture census, and the incident said only that
a command exited 2, so the reason had to be dug out of a 29 MB transcript.
"""

import json
import sqlite3
from pathlib import Path
import subprocess
import tempfile
import unittest

import card_agent_draft as draft
import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_optimistic_dispatch_recovery as recovery


class TerminalDecisionDetailTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.directory = Path(self.temp.name)

    def write_result(self, decision="needs_foundation", reason="census is out of grant"):
        (self.directory / "result.json").write_text(json.dumps({
            "contract": "card-edit-result-v1", "schema_version": 1,
            "job_id": "ice-cap-test", "decision": decision, "reason": reason,
            "summary": "", "case_ids": [], "test_filters": [], "changed_semantics": [],
            "changed_serialization": [], "remaining_clauses": [], "commit_message": "",
        }))

    def test_a_written_decision_is_carried_into_the_failure(self):
        self.write_result()
        original = subprocess.CalledProcessError(2, ["card-agent-runner.py", "--quiet"])
        detail = str(execution.terminal_decision_detail(self.directory, original))
        self.assertIn("needs_foundation", detail)
        self.assertIn("census is out of grant", detail)
        self.assertIn("the runner then failed", detail)

    def test_no_result_leaves_the_original_error_untouched(self):
        original = subprocess.CalledProcessError(2, ["card-agent-runner.py"])
        self.assertIs(execution.terminal_decision_detail(self.directory, original), original)

    def test_a_candidate_is_not_a_blocked_decision(self):
        self.write_result()
        (self.directory / "candidate.json").write_text("{}")
        original = subprocess.CalledProcessError(2, ["card-agent-runner.py"])
        self.assertIs(execution.terminal_decision_detail(self.directory, original), original)

    def test_an_already_named_decision_is_not_repeated(self):
        self.write_result()
        original = ValueError("packet review returned needs_foundation: census is out of grant")
        self.assertIs(execution.terminal_decision_detail(self.directory, original), original)

    def test_a_completed_decision_is_not_treated_as_blocked(self):
        self.write_result(decision="completed", reason="")
        original = subprocess.CalledProcessError(2, ["card-agent-runner.py"])
        self.assertIs(execution.terminal_decision_detail(self.directory, original), original)

    def test_the_detail_stays_bounded(self):
        self.write_result(reason="x" * 4000)
        original = subprocess.CalledProcessError(2, ["y" * 4000])
        detail = str(execution.terminal_decision_detail(self.directory, original))
        # blocked_outcome bounds the reason at 1500 and the runner error at 600.
        self.assertLess(len(detail), 2400)


class ReviewRetryBasePinTests(unittest.TestCase):
    """`retry packet-review --resume-draft` must rebuild the pinned review base.

    A review is pinned to the staging base of its first start, which is later
    than the packet's admitted `base_ref` whenever the base advanced between
    admission and review, and the retained draft was made under that pin.
    `retry` rebuilt the assignment from the packet row alone, so `job_binding`
    differed on `base_commit` and every such resume died with "retained draft
    original assignment changed" -- ice-cap-7da2b44c on 2026-09-19, whose draft
    sat on 2350b5d69 while its row said a55bfc63c.
    """

    ADMITTED = "a" * 40
    PINNED = "b" * 40

    def job(self, base):
        case = "compliance/cases/sets/ICE/x.mtg"
        grant = {"exact": [case], "required": [case], "max_changed_files": 1}
        return {
            "contract": draft.contract.JOB_CONTRACT, "schema_version": 1,
            "job_id": "ice-cap-test", "base_ref": base, "set_code": "ICE",
            "job_kind": "parsed-consumer", "route": "A", "delivery_scope": "card-local",
            "cards": [{"name": "X", "oracle_id": "c5ca2df3-6fd9-478d-9bc6-48695a4600fb", "case_id": "set.ICE.x",
                       "case_path": case, "proof": "p", "blockers": [],
                       "source": {"set": "ICE", "collector_number": "1", "mana_cost": "{W}",
                                  "type_line": "Instant", "oracle_text": "Draw a card.",
                                  "power": None, "toughness": None, "keywords": []}}],
            "examples": [], "capability_id": "ice.cap.test",
            "contract_spec": "spec", "dependencies": [],
            "claims": {"semantic": [], "source_domains": ["d"], "serialized_boundaries": []},
            "path_grant": grant, "allowed_paths": [case],
            "evidence": {"compiler_tests": [], "foundation_cases": [], "set_cases": ["set.ICE.x"],
                         "roundtrip_tests": [], "runtime_tests": [], "performance_workloads": []},
            "execution_profile": "opus-packet-review",
        }

    def test_the_pin_is_what_makes_the_binding_match(self):
        drafted = draft.job_binding(self.job(self.PINNED))
        unpinned = draft.job_binding(self.job(self.ADMITTED))
        pinned = draft.job_binding({**self.job(self.ADMITTED), "base_ref": self.PINNED})
        self.assertNotEqual(drafted, unpinned, "the unpinned rebuild is the old bug")
        self.assertEqual(drafted, pinned)
        self.assertEqual(drafted["base_commit"], self.PINNED)

    def test_recorded_review_base_reads_the_first_start(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "staging.sqlite"
            with sqlite3.connect(path) as db:
                db.execute("CREATE TABLE history(id INTEGER PRIMARY KEY, at REAL, kind TEXT, payload TEXT)")
                for base in (self.PINNED, "c" * 40):
                    db.execute("INSERT INTO history(at,kind,payload) VALUES(0,'packet-review-started',?)",
                               (json.dumps({"job_id": "ice-cap-test", "review_base": base}),))
                self.assertEqual(staging.recorded_review_base(db, "ice-cap-test"), self.PINNED)
                self.assertIsNone(staging.recorded_review_base(db, "ice-cap-other"))



class DispatchRecoveryBasePinTests(unittest.TestCase):
    """An unrecoverable launch holds a worker slot and blocks all dispatch.

    The recovery's binding check rebuilt the expected review assignment from the
    packet row without the pinned review base, so the retained assignment.json
    never matched for a packet admitted before the base advanced. The driver
    reported held_count 1 and status repair-required, and no packet could start.
    """

    def test_recovery_rebuilds_the_pinned_review_assignment(self):
        source = Path(recovery.__file__).read_text()
        start = source.index("expected_assignment = json.loads(row['job'])")
        block = source[start:start + 900]
        self.assertIn("recorded_review_base(db, intent['job_id'])", block)
        self.assertIn("expected_assignment['base_ref'] = pinned", block)

    def test_an_implement_launch_is_not_given_a_review_pin(self):
        source = Path(recovery.__file__).read_text()
        start = source.index("expected_assignment = json.loads(row['job'])")
        block = source[start:start + 900]
        self.assertLess(block.index("if role == 'review':"), block.index("recorded_review_base"))


if __name__ == "__main__":
    unittest.main()
