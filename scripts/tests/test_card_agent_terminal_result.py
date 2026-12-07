"""Blocked implementation outcomes must retain a usable diagnosis."""

from contextlib import redirect_stdout
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest import mock

from test_card_agent_workflow import card_tools, contract, implementation_job, runner


DECISIONS = ("needs_foundation", "needs_review", "refused")


def template(job, decision):
    output = io.StringIO()
    with redirect_stdout(output):
        card_tools.show_result_template(job, [decision])
    return json.loads(output.getvalue())


def blocked(job, decision="needs_review"):
    return {
        **template(job, decision),
        "summary": "The peer cases pass; the combat witness still fails.",
        "reason": "The second block declaration advances without available priority.",
    }


class TerminalResultTests(unittest.TestCase):
    def test_unfilled_terminal_templates_are_not_valid_results(self):
        for kind in sorted(contract.IMPLEMENTATION_KINDS):
            job = implementation_job(kind)
            for decision in DECISIONS:
                with self.subTest(kind=kind, decision=decision), self.assertRaisesRegex(
                    ValueError, "nonblank summary and reason"
                ):
                    contract.parse_result(template(job, decision), job)

    def test_each_diagnostic_rejects_empty_or_whitespace_only_content(self):
        job = implementation_job()
        for decision in DECISIONS:
            for key in ("summary", "reason"):
                for empty in ("", " ", "\n\t", "\u2003"):
                    result = {**blocked(job, decision), key: empty}
                    with self.subTest(decision=decision, key=key, empty=empty), self.assertRaisesRegex(
                        ValueError, "nonblank summary and reason"
                    ):
                        contract.parse_result(result, job)

    def test_descriptive_terminal_results_keep_their_decision_and_text(self):
        job = implementation_job()
        for decision in DECISIONS:
            result = blocked(job, decision)
            with self.subTest(decision=decision):
                self.assertEqual(contract.parse_result(result, job), result)

    def test_diagnostics_do_not_allow_noncompleted_patch_claims(self):
        job = implementation_job()
        result = blocked(job)
        result["case_ids"] = job["evidence"]["set_cases"]
        with self.assertRaisesRegex(ValueError, "non-completed result must not claim a patch"):
            contract.parse_result(result, job)

    def test_completed_result_can_still_have_no_blocker_reason(self):
        job = implementation_job()
        result = template(job, "completed")
        result["summary"] = "Implemented the assigned contract and passed every required check."
        self.assertEqual(contract.parse_result(result, job), result)
        self.assertEqual(result["reason"], "")

    def test_empty_outcome_uses_existing_single_format_correction(self):
        job = implementation_job()
        with tempfile.TemporaryDirectory() as directory:
            paths = runner.attempt_paths(Path(directory), job["job_id"])
            paths["directory"].mkdir(parents=True)
            paths["result"].write_text(json.dumps(template(job, "needs_review")))
            paths["thread"].write_text(json.dumps({"thread_id": "existing-thread"}))

            def correct(actual_paths, actual_job, environment, error):
                self.assertEqual(actual_paths, paths)
                self.assertEqual(actual_job, job)
                self.assertIn("nonblank summary and reason", error)
                paths["result"].write_text(json.dumps(blocked(job)))

            with mock.patch.object(runner, "correct_result", side_effect=correct) as correction:
                self.assertEqual(runner.validate_result_handoff(paths, job, {}), blocked(job))
            correction.assert_called_once()

    def test_still_empty_correction_fails_without_another_model_retry(self):
        job = implementation_job()
        with tempfile.TemporaryDirectory() as directory:
            paths = runner.attempt_paths(Path(directory), job["job_id"])
            paths["directory"].mkdir(parents=True)
            paths["result"].write_text(json.dumps(template(job, "needs_review")))
            paths["thread"].write_text(json.dumps({"thread_id": "existing-thread"}))
            with mock.patch.object(runner, "correct_result") as correction:
                with self.assertRaisesRegex(ValueError, "result correction failed after.*nonblank"):
                    runner.validate_result_handoff(paths, job, {})
            correction.assert_called_once()


class NarrativeBoundTests(unittest.TestCase):
    """A long narrative is clipped; a wrong obligation still fails the result."""

    def attempt(self, directory, job, result):
        paths = runner.attempt_paths(Path(directory), job["job_id"])
        paths["directory"].mkdir(parents=True)
        paths["result"].write_text(json.dumps(result))
        paths["thread"].write_text(json.dumps({"thread_id": "existing-thread"}))
        return paths

    def test_an_overlong_summary_is_clipped_and_the_original_retained(self):
        job = implementation_job()
        long_summary = "Removed the invented owner and shared the admitted duration. " * 60
        result = {**blocked(job), "summary": long_summary}
        self.assertGreater(len(long_summary), runner.NARRATIVE_LIMITS["summary"])
        with tempfile.TemporaryDirectory() as directory:
            paths = self.attempt(directory, job, result)
            with mock.patch.object(runner, "correct_result") as correction:
                parsed = runner.validate_result_handoff(paths, job, {})
            correction.assert_not_called()
            retained = json.loads((paths["result"].parent / "result-unclipped.json").read_text())
            # A coordinator re-parses result.json on receipt; it must hold the clip.
            submitted = json.loads(paths["result"].read_text())
        self.assertEqual(submitted["summary"], parsed["summary"])
        self.assertLessEqual(len(parsed["summary"]), runner.NARRATIVE_LIMITS["summary"])
        self.assertTrue(parsed["summary"].endswith(runner.TRUNCATION))
        self.assertTrue(parsed["summary"].startswith("Removed the invented owner"))
        self.assertEqual(parsed["reason"], result["reason"])
        self.assertEqual(retained["summary"], long_summary)

    def test_a_bounded_narrative_is_left_byte_identical(self):
        job = implementation_job()
        result = blocked(job)
        with tempfile.TemporaryDirectory() as directory:
            paths = self.attempt(directory, job, result)
            original = paths["result"].read_bytes()
            with mock.patch.object(runner, "correct_result"):
                parsed = runner.validate_result_handoff(paths, job, {})
            self.assertFalse((paths["result"].parent / "result-unclipped.json").exists())
            self.assertEqual(paths["result"].read_bytes(), original)
        self.assertEqual(parsed["summary"], result["summary"])

    def test_clipping_never_rescues_a_wrong_contract_field(self):
        job = implementation_job()
        result = {**blocked(job), "summary": "x" * 5000, "case_ids": ["set.NOPE.invented"]}
        with tempfile.TemporaryDirectory() as directory:
            paths = self.attempt(directory, job, result)
            with mock.patch.object(runner, "correct_result"):
                with self.assertRaises(ValueError):
                    runner.validate_result_handoff(paths, job, {})
        long_commit = {**template(job, "completed"), "summary": "done", "commit_message": "x" * 73}
        with self.assertRaisesRegex(ValueError, "invalid commit message"):
            contract.parse_result(contract.clip_narrative(long_commit, job)[0], job)

    def test_investigations_keep_their_longer_bound(self):
        job = {"job_kind": "investigation"}
        value, clipped = contract.clip_narrative({"summary": "s" * 3000, "reason": "r" * 4001}, job)
        self.assertEqual(clipped, {"reason": 4001})
        self.assertEqual(len(value["summary"]), 3000)
        self.assertEqual(len(value["reason"]), 4000)

    def test_the_correction_prompt_states_every_narrative_bound(self):
        prompt = runner.result_correction_prompt(implementation_job(), "summary is invalid")
        self.assertIn("at most 2048 characters", prompt)
        self.assertIn("at most 72 characters", prompt)


if __name__ == "__main__":
    unittest.main()
