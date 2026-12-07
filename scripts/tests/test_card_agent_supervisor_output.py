"""Supervisor terminal-format feedback never restarts semantic planning."""

import copy
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest import mock

from test_card_agent_astra import review, review_job
from test_card_agent_epoch_build import create_repo, job as card_job, ORACLES
import card_agent_supervisor as supervisor
import card_agent_supervisor_contract as contract
import card_agent_supervisor_output as output


class SupervisorOutputTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        # The supervisor role is placed on the local host, and these tests run
        # on whichever executor produces the workflow receipt.
        host = mock.patch.dict("os.environ", {"VIZIER_CARD_AGENT_HOST": "local"})
        host.start()
        self.addCleanup(host.stop)
        original = card_job("DRK", "sample", ORACLES[0], "cards/sample.txt")
        self.plan = {**review_job(), "contract": contract.CONTRACT, "job_kind": "supervisor",
                     "execution_profile": "astra-supervise", "evidence": [
                         supervisor.evidence("repair-context", {"authority": contract.AUTHORITY, "green_base": original["base_ref"]}),
                         supervisor.evidence("candidate-0", {"candidate_id": "candidate-1", "job": original})]}
        self.valid = {"decision": "repair", "summary": "Keep the blocking shared-owner finding.",
                      "replacements": [{"candidate_id": "candidate-1", "assignment": {
                          key: copy.deepcopy(original[key]) for key in contract.ASSIGNMENT_FIELDS}}]}
        self.invalid = copy.deepcopy(self.valid)
        self.invalid["replacements"][0]["assignment"]["examples"] = [f"fixtures/example-{i}.json" for i in range(10)]
        self.valid["replacements"][0]["assignment"]["examples"] = self.invalid["replacements"][0]["assignment"]["examples"][:8]
        self.path = self.root / "result.json"
        self.path.write_text(json.dumps(self.invalid))
        self.command = ["codex", "exec", "--model", "gpt-6-astra", "--sandbox", "read-only",
                        "--config", "model_reasoning_effort=xhigh", "--output-last-message", str(self.path), "-"]
        self.usage = {"thread_id": "11111111-1111-4111-8111-111111111111", "input_tokens": 1000,
                      "output_tokens": 100, "models": [{"model": "gpt-6-astra", "requests": 18}]}
        for patch in (mock.patch.object(output, "collect", return_value=self.usage),
                      mock.patch.object(output, "require_sandbox"),
                      mock.patch.object(output.time, "monotonic", return_value=800)):
            patch.start()
            self.addCleanup(patch.stop)

    def correct(self, command, **kwargs):
        Path(command[command.index("--output-last-message") + 1]).write_text(json.dumps(self.valid))
        return subprocess.CompletedProcess(command, 0)

    def validate(self):
        return output.validate(self.plan, self.root, self.root, self.command, 0, 900, {"PATH": "/test/bin"})

    def test_ten_examples_get_one_same_thread_correction_with_original_deadline(self):
        before = self.path.read_bytes()
        with mock.patch.object(output, "bounded_run", side_effect=self.correct) as run:
            self.assertEqual(self.validate(), self.valid)
        run.assert_called_once()
        command, = run.call_args.args
        kwargs = run.call_args.kwargs
        self.assertEqual(command[-3:], ["resume", self.usage["thread_id"], "-"])
        self.assertEqual(command[:command.index("--output-last-message")], self.command[:self.command.index("--output-last-message")])
        self.assertEqual(kwargs["timeout"], 100)
        self.assertEqual(kwargs["env"], {"PATH": "/test/bin"})
        self.assertEqual(Path(kwargs["stdin"].name), self.root / "result-correction.txt")
        self.assertNotIn("input", kwargs)
        self.assertIn("Do not call tools", (self.root / "result-correction.txt").read_text())
        self.assertEqual((self.root / "result-invalid.json").read_bytes(), before)
        self.assertEqual(self.path.read_bytes(), before)
        self.assertEqual(json.loads((self.root / "result-corrected.json").read_text()), self.valid)
        record = json.loads((self.root / "result-correction.json").read_text())
        self.assertEqual(record["usage_before"], self.usage)
        self.assertIn("examples has an invalid item count", record["error"])

    def test_real_process_receives_retained_correction_prompt_on_stdin(self):
        binary = self.root / "bin"
        binary.mkdir()
        executable = binary / "codex"
        executable.write_text(
            f"#!{sys.executable}\n"
            "import sys\nfrom pathlib import Path\n"
            "prompt = sys.stdin.read()\n"
            "assert 'Do not call tools' in prompt\n"
            "assert sys.argv[-3] == 'resume'\n"
            f"assert sys.argv[-2] == {self.usage['thread_id']!r}\n"
            "output = Path(sys.argv[sys.argv.index('--output-last-message') + 1])\n"
            f"output.write_text({json.dumps(self.valid)!r})\n"
            "print('retained stdin delivered')\n"
        )
        executable.chmod(0o700)
        with mock.patch.object(output, "bounded_run", wraps=output.bounded_run) as run:
            result = output.validate(self.plan, self.root, self.root, self.command, 0, 900,
                                     {"PATH": str(binary)})
        self.assertEqual(result, self.valid)
        run.assert_called_once()
        self.assertEqual((self.root / "result-correction.log").read_text(), "retained stdin delivered\n")

    def test_valid_repair_refusal_defer_and_owner_review_never_spend_again(self):
        for decision in ("repair", "refused", "defer", "owner-review"):
            result = {**self.valid, "decision": decision,
                      "replacements": self.valid["replacements"] if decision == "repair" else []}
            self.path.write_text(json.dumps(result))
            with mock.patch.object(output, "bounded_run") as run:
                self.assertEqual(self.validate(), result)
            run.assert_not_called()
        self.assertFalse((self.root / "result-correction.json").exists())

    def test_second_invalid_result_is_terminal_and_cannot_correct_twice(self):
        self.valid = copy.deepcopy(self.invalid)
        with mock.patch.object(output, "bounded_run", side_effect=self.correct) as run:
            with self.assertRaisesRegex(ValueError, "format correction failed.*examples"):
                self.validate()
            with self.assertRaisesRegex(ValueError, "budget exhausted"):
                self.validate()
        run.assert_called_once()
        self.assertTrue((self.root / "result-corrected.json").is_file())

    def test_contract_may_preserve_equivalent_fields_against_exact_job(self):
        bound = mock.Mock()
        fallback = mock.Mock(side_effect=AssertionError("bound contract must check the exact job"))
        specific = SimpleNamespace(parse_job=contract.parse_job, parse_result=contract.parse_result,
            preserve_result=fallback, preserve_result_for_job=bound)
        with mock.patch.object(output, "bounded_run", side_effect=self.correct):
            actual = output.validate(self.plan, self.root, self.root, self.command, 0, 900,
                                     {"PATH": "/test/bin"}, result_contract=specific)
        self.assertEqual(actual, self.valid)
        bound.assert_called_once_with(self.invalid, self.valid, self.plan)
        fallback.assert_not_called()

    def test_correction_cannot_soften_decision_or_drop_proofs(self):
        for change in ("decision", "evidence", "contract_spec", "path_grant"):
            with self.subTest(change=change), tempfile.TemporaryDirectory() as temporary:
                self.root = Path(temporary)
                self.path = self.root / "result.json"
                self.path.write_text(json.dumps(self.invalid))
                self.command[self.command.index("--output-last-message") + 1] = str(self.path)
                candidate = copy.deepcopy(self.valid)
                if change == "decision":
                    candidate.update(decision="defer", replacements=[])
                elif change == "evidence":
                    candidate["replacements"][0]["assignment"]["evidence"]["foundation_cases"] = ["foundation.effects.another"]
                elif change == "contract_spec":
                    candidate["replacements"][0]["assignment"][change] = "Weaker obligations."
                else:
                    candidate["replacements"][0]["assignment"][change]["exact"].append("cards/another.txt")
                def changed(command, **kwargs):
                    Path(command[command.index("--output-last-message") + 1]).write_text(json.dumps(candidate))
                with mock.patch.object(output, "bounded_run", side_effect=changed):
                    with self.assertRaisesRegex(ValueError, "format correction.*changed"):
                        self.validate()

    def test_expired_deadline_and_missing_thread_never_start_a_new_thread(self):
        with mock.patch.object(output.time, "monotonic", return_value=901), mock.patch.object(output, "bounded_run") as run:
            with self.assertRaisesRegex(ValueError, "no original deadline"):
                self.validate()
        run.assert_not_called()
        with tempfile.TemporaryDirectory() as temporary:
            self.root = Path(temporary)
            (self.root / "result.json").write_text(json.dumps(self.invalid))
            with mock.patch.object(output, "collect", return_value=None), mock.patch.object(output, "bounded_run") as run:
                with self.assertRaisesRegex(ValueError, "original resumable thread"):
                    self.validate()
            run.assert_not_called()

    def test_remaining_deadline_is_rechecked_after_preflight(self):
        with mock.patch.object(output.time, "monotonic", side_effect=(899, 901)), mock.patch.object(output, "bounded_run") as run:
            with self.assertRaisesRegex(ValueError, "deadline before dispatch"):
                self.validate()
        run.assert_not_called()

    def test_prompt_states_parser_and_authority_limits(self):
        prompt = (Path(__file__).resolve().parents[1] / "card-agent-astra-supervisor-prompt-v1.txt").read_text()
        for text in ("at most 8", "at most 24", "at most 4000", "12 added paths", "48 total exact"):
            self.assertIn(text, prompt)
        prompt = (Path(__file__).resolve().parents[1] / "card-agent-workset-prompt-v1.txt").read_text()
        for text in ("at most 4000", "at most 2000", "at most eight"):
            self.assertIn(text, prompt)

    def test_invalid_review_retains_a_failure_bound_to_the_job(self):
        self.valid = copy.deepcopy(self.invalid)
        with self.assertRaises(review.ReviewOutputRejected):
            self.check_executor_hook(False)
        directory = self.root / "attempt"
        self.assertFalse((directory / "review.json").exists())
        self.assertFalse((directory / "source").exists())
        failure = json.loads((directory / "failure.json").read_text())
        self.assertEqual(failure["job_digest"], review.digest(self.plan))
        self.assertEqual(failure["kind"], "invalid-result")
        self.assertIn("examples", failure["reason"])

    def test_executor_hook_keeps_same_thread_usage_once_and_rechecks_tree(self):
        self.check_executor_hook(False)

    def test_executor_hook_rejects_source_changes_during_correction(self):
        self.check_executor_hook(True)

    def check_executor_hook(self, change_source):
        repo, base = create_repo(self.root / "repo")
        self.plan["base_ref"] = base
        scripts = repo / "scripts"
        scripts.mkdir()
        (scripts / "card-agent-astra-supervisor-prompt-v1.txt").write_text("Read-only bounded planning.")
        usage_after = {**self.usage, "input_tokens": 1100,
                       "models": [{"model": "gpt-6-astra", "requests": 19}]}
        def first(command, **kwargs):
            Path(command[command.index("--output-last-message") + 1]).write_text(json.dumps(self.invalid))
        def corrected(command, **kwargs):
            self.correct(command, **kwargs)
            if change_source:
                (kwargs["cwd"] / "unexpected.txt").write_text("forbidden reviewer edit")
        with mock.patch.object(review.sys, "platform", "darwin"), \
                mock.patch.object(review, "ROOT", repo), mock.patch.object(review, "require_sandbox"), \
                mock.patch.object(review, "materialize", return_value=[]), \
                mock.patch.object(review, "git", side_effect=lambda checkout, *args: subprocess.check_output(
                    ("git", *args), cwd=checkout, text=True).strip()), \
                mock.patch.object(review, "bounded_run", side_effect=first), \
                mock.patch.object(output, "bounded_run", side_effect=corrected), \
                mock.patch.object(review, "collect", return_value=usage_after):
            if change_source:
                with self.assertRaisesRegex(ValueError, "correction changed the source tree"):
                    review.run(self.plan, self.root / "attempt")
                self.assertFalse((self.root / "attempt/review.json").exists())
            else:
                receipt = review.run(self.plan, self.root / "attempt")
                self.assertNotIn("usage", receipt["execution"])
                state = json.loads((self.root / "attempt/state.json").read_text())
                self.assertEqual(state["usage"], usage_after)
                self.assertEqual(receipt["result"], self.valid)
        self.assertFalse((self.root / "attempt/source").exists())


if __name__ == "__main__":
    unittest.main()
