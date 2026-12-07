"""Last-check feedback is bounded, fresh and separate from verification credit."""

from contextlib import redirect_stdout
import io
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

from test_card_agent_store import parsed_job
from test_card_agent_workflow import card_tools, investigation_job
import card_agent_check_status as status
import card_agent_provenance as provenance
from card_agent_process import OperationalFailure


class CheckStatusTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.root = self.directory / "repo"
        self.root.mkdir()
        self.job = parsed_job()
        self.fixture = self.root / self.job["path_grant"]["exact"][0]
        self.fixture.parent.mkdir(parents=True)
        self.fixture.write_text("original case\n")
        self.git("init", "-q")
        self.git("config", "user.name", "Check Status Test")
        self.git("config", "user.email", "status@example.invalid")
        self.git("add", ".")
        self.git("commit", "-qm", "Fixture base")
        self.job["base_ref"] = self.git("rev-parse", "HEAD").strip()
        self.path = self.directory / "tool-state.json"
        self.environment = mock.patch.dict(os.environ, {
            "VIZIER_CARD_AGENT_TOOL_STATE": str(self.path), "VIZIER_CARD_AGENT_EXECUTOR": "0",
        })
        self.environment.start()
        self.addCleanup(self.environment.stop)
        self.output = io.StringIO()

    def git(self, *arguments):
        return subprocess.check_output(("git", *arguments), cwd=self.root, text=True)

    def run_check(self, action=None):
        def checked(root, job, arguments):
            card_tools.claim_agent_check()
            self.assertEqual(status.status(root, job)["status"], "running")
            if action:
                action()
        with mock.patch.object(card_tools, "check_job_locked", side_effect=checked), \
                mock.patch.object(card_tools, "format_job"), \
                mock.patch.object(card_tools, "exclusive_check_lock"), \
                mock.patch.object(card_tools, "check_environment", return_value={}), \
                redirect_stdout(self.output):
            card_tools.check_job(self.root, self.job, [])

    def test_missing_and_running_check_cannot_print_completed_template(self):
        with self.assertRaisesRegex(ValueError, "check-status=not-run"):
            card_tools.guarded_result_template(self.root, self.job, ["completed"])
        with status.track(self.root, self.job):
            self.assertEqual(status.status(self.root, self.job)["status"], "running")
            with self.assertRaisesRegex(ValueError, "check-status=running"):
                card_tools.guarded_result_template(self.root, self.job, ["completed"])

    def test_pass_receipt_captures_generated_files_and_reads_cost_no_check(self):
        self.run_check(lambda: self.fixture.write_text("case plus generated check evidence\n"))
        before = self.path.read_bytes()
        for _ in range(3):
            result = status.status(self.root, self.job)
            self.assertEqual(result["status"], "passed")
            self.assertTrue(result["current_tree"])
        self.assertEqual(self.path.read_bytes(), before)
        with redirect_stdout(io.StringIO()) as output:
            card_tools.guarded_result_template(self.root, self.job, ["completed"])
        self.assertEqual(json.loads(output.getvalue())["decision"], "completed")
        self.assertEqual(json.loads(before)["candidate_checks"], 1)

    def test_granted_file_edit_or_head_change_makes_pass_stale(self):
        self.run_check()
        self.fixture.write_text("changed after check\n")
        self.assertEqual(status.status(self.root, self.job)["status"], "stale")
        with self.assertRaisesRegex(ValueError, "check-status=stale"):
            status.require_passed(self.root, self.job)
        self.fixture.write_text("original case\n")
        self.assertEqual(status.status(self.root, self.job)["status"], "passed")
        self.git("commit", "--allow-empty", "-qm", "Different HEAD")
        self.assertEqual(status.status(self.root, self.job)["status"], "stale")

    def retain(self, kind, result, finished_at):
        """Write the record a finished run of that kind would have left."""
        status.save({"kind": kind, "status": result, "check_id": f"{kind}-run",
                     "binding": status.draft.job_binding(self.job),
                     "worktree": str(self.root.resolve()),
                     "fingerprint": status.fingerprint(self.root, self.job),
                     "finished_at": finished_at}, starting=True, path=self.path)

    def spend(self, **counters):
        state = status.read_state(self.path)
        state.update(counters)
        status.write_state(self.path, state)

    def open_grant_attempt(self):
        self.job["base_commit"] = self.job["base_ref"]
        self.job["allowed_roots"] = ["compliance/"]
        self.retain("gates", "failed", "2026-09-12T09:10:45.248985+00:00")
        self.retain("check", "passed", "2026-09-12T09:22:26.621170+00:00")

    def test_abandon_refuses_while_a_gates_run_could_still_finish_the_attempt(self):
        """An editor that miscounts its own budget must not throw the run away.

        ice-cap-b6084e29 read `gate_runs: 15 of 16 spent, 1 left`, wrote that
        the gate budget was exhausted, passed its check twelve minutes later
        and abandoned 83 retained paths with that run still unspent.
        """
        self.open_grant_attempt()
        self.spend(gate_runs=card_tools.OPEN_BUDGETS['gate_runs'] - 1)

        with self.assertRaisesRegex(ValueError, r"abandon refused.*1 gates run"):
            card_tools.abandon_job(self.root, self.job, [])

        # One run answers the question; a fresh failure is a verdict, not a gap.
        self.retain("gates", "failed", "2026-09-12T09:26:00.000000+00:00")
        with redirect_stdout(io.StringIO()):
            card_tools.abandon_job(self.root, self.job, [])

    def test_abandon_is_accepted_once_no_gates_run_is_left_to_spend(self):
        """The refusal must not trap an attempt that really has nothing left."""
        self.open_grant_attempt()
        self.spend(gate_runs=card_tools.OPEN_BUDGETS['gate_runs'])

        with self.assertRaisesRegex(ValueError, "abandon refused.*closing gates run"):
            card_tools.abandon_job(self.root, self.job, [])

        self.spend(closing_gate_run=True)
        with redirect_stdout(io.StringIO()):
            card_tools.abandon_job(self.root, self.job, [])

    def test_record_cannot_satisfy_another_assignment_or_worktree(self):
        self.run_check()
        other = {**self.job, "job_id": "other-assignment"}
        self.assertEqual(status.status(self.root, other)["status"], "not-run")
        self.assertEqual(status.status(self.directory, self.job)["status"], "not-run")

    def test_older_check_cannot_overwrite_a_later_running_receipt(self):
        with redirect_stdout(self.output), status.track(self.root, self.job):
            older = dict(status.ACTIVE)
            newer = {**older, "check_id": "later-check", "stage": "waiting for build lock"}
            status.save(newer, starting=True)
        self.assertEqual(status.status(self.root, self.job)["status"], "running")
        self.assertEqual(status.status(self.root, self.job)["check_id"], "later-check")

    def test_real_failed_stage_retains_category_tail_and_invalidates_previous_pass(self):
        self.run_check()
        command = (sys.executable, "-c", "import sys; print('FAIL case.mtg'); print('expected legal; adapter returned category 2'); sys.exit(1)")
        with self.assertRaises(subprocess.CalledProcessError):
            self.run_check(lambda: card_tools.checked(command, self.root))
        receipt = status.status(self.root, self.job)
        self.assertEqual(receipt["status"], "failed")
        self.assertIn("category 2", receipt["stage_tail"])
        self.assertIn("FAIL case.mtg", receipt["stage_tail"])
        self.assertEqual(receipt["exit_code"], 1)
        self.assertIn("Do not report completed", self.output.getvalue())
        self.assertIn("audit does not override", self.output.getvalue())
        with self.assertRaisesRegex(ValueError, "check-status=failed"):
            card_tools.guarded_result_template(self.root, self.job, ["completed"])
        self.assertEqual(json.loads(self.path.read_text())["candidate_checks"], 2)

    def test_failed_preflight_and_interruption_have_terminal_diagnostics(self):
        for error in (ValueError("No relevant foundation cases"),
                      OperationalFailure("timeout", ("check",), "stage deadline exceeded"), KeyboardInterrupt()):
            with self.subTest(error=type(error).__name__):
                with self.assertRaises(type(error)):
                    self.run_check(lambda: (_ for _ in ()).throw(error))
                receipt = status.status(self.root, self.job)
                self.assertEqual(receipt["status"], "failed")
                self.assertIn(type(error).__name__, receipt["diagnostic"])
                self.assertIsNotNone(receipt["finished_at"])

    def test_output_tail_and_serialized_state_remain_bounded(self):
        command = (sys.executable, "-c", "import sys; print('x'*100000); print('FAIL final case: category 2'); sys.exit(1)")
        with self.assertRaises(subprocess.CalledProcessError):
            self.run_check(lambda: card_tools.checked(command, self.root))
        receipt = status.status(self.root, self.job)
        self.assertLessEqual(len(receipt["stage_tail"].encode()), status.MAX_TAIL_BYTES)
        self.assertIn("FAIL final case: category 2", receipt["stage_tail"])
        self.assertLess(self.path.stat().st_size, status.MAX_STATE_BYTES)
        self.assertLess(len(self.output.getvalue()), status.MAX_STAGE_OUTPUT_BYTES + 2500)

    def test_multibyte_tail_never_expands_past_its_byte_bound_or_hides_failed_footer(self):
        for offset in range(3):
            command = (sys.executable, "-c",
                       f"import sys; print('€'*10000 + 'x'*{offset}); print('FAIL unicode category 2'); sys.exit(1)")
            with self.subTest(offset=offset), self.assertRaises(subprocess.CalledProcessError):
                self.run_check(lambda: card_tools.checked(command, self.root))
            receipt = status.status(self.root, self.job)
            self.assertLessEqual(len(receipt["stage_tail"].encode()), status.MAX_TAIL_BYTES)
            self.assertIn("FAIL unicode category 2", receipt["stage_tail"])
            self.assertNotIn("\ufffd", receipt["stage_tail"])
            self.assertIn("CHECK FAILED:", self.output.getvalue())
            self.assertTrue(self.output.getvalue().endswith(
                "Do not report completed. Run check-status; audit does not override this failure.\n"))

    def test_budget_exhaustion_does_not_leave_a_previous_pass_as_latest(self):
        for _ in range(3):
            self.run_check()
        with self.assertRaisesRegex(ValueError, "budget exhausted"):
            self.run_check()
        self.assertEqual(status.status(self.root, self.job)["status"], "failed")
        self.assertEqual(json.loads(self.path.read_text())["candidate_checks"], 3)

    def test_independent_checks_do_not_mint_editor_status_or_change_counters(self):
        self.path.write_text('{"candidate_checks": 3}\n')
        before = self.path.read_bytes()
        with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_EXECUTOR": "1"}), \
                mock.patch.object(card_tools, "check_job_with_lock") as check:
            card_tools.check_job(self.root, self.job, [])
        check.assert_called_once()
        self.assertEqual(self.path.read_bytes(), before)

    def test_pure_templates_and_readonly_outcomes_need_no_check_receipt(self):
        with redirect_stdout(io.StringIO()) as output:
            card_tools.show_result_template(self.job, ["completed"])
        self.assertEqual(json.loads(output.getvalue())["decision"], "completed")
        with redirect_stdout(io.StringIO()):
            card_tools.guarded_result_template(self.root, investigation_job(), ["completed"])
            card_tools.guarded_result_template(self.root, self.job, ["needs_review"])
        self.assertFalse(self.path.exists())

    def test_cli_dispatch_guards_completed_and_exposes_failed_status_without_rerun(self):
        job_path = self.directory / "job.json"
        job_path.write_text(json.dumps(self.job))
        command = (sys.executable, str(Path(card_tools.__file__)), "--job", str(job_path))
        result = subprocess.run((*command, "result-template", "completed"), cwd=self.root, text=True, capture_output=True)
        self.assertEqual(result.returncode, 2)
        self.assertIn("check-status=not-run", result.stderr)
        self.run_check()
        before = self.path.read_bytes()
        result = subprocess.run((*command, "check-status"), cwd=self.root, text=True, capture_output=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["status"], "passed")
        self.assertEqual(self.path.read_bytes(), before)

    def pass_record(self, kind):
        with redirect_stdout(self.output), status.track(self.root, self.job, kind):
            pass

    def test_a_change_outside_the_exact_list_makes_a_pass_stale(self):
        # Open roots let an editor change files its exact list never names.
        self.job["path_grant"] = {**self.job["path_grant"], "roots": ["crates/"], "max_changed_files": 40}
        leaf = self.root / "crates/vizier-magic/src/new_leaf.rs"
        leaf.parent.mkdir(parents=True)
        leaf.write_text("pub fn first() {}\n")
        self.pass_record("check")
        self.assertEqual(status.status(self.root, self.job)["status"], "passed")
        leaf.write_text("pub fn edited_after_check() {}\n")
        self.assertEqual(status.status(self.root, self.job)["status"], "stale")
        leaf.write_text("pub fn first() {}\n")
        self.assertEqual(status.status(self.root, self.job)["status"], "passed")
        (self.root / "crates/vizier-magic/src/second_leaf.rs").write_text("pub fn late() {}\n")
        self.assertEqual(status.status(self.root, self.job)["status"], "stale")

    def test_index_residue_alone_leaves_a_pass_current(self):
        """corpus-fnd-f5ecccdf-rebase (2026-10-10): the editor staged its rebase seed with `git apply --3way --index`
        in a sandbox whose index the executor never sees; a staged path restored to HEAD made the runner read the
        passing check and gates as stale. The candidate is `git add --all` of the working tree, so only that counts."""
        other = self.root / "tracked-other.txt"
        other.write_text("tracked\n")
        self.git("add", str(other))
        self.git("commit", "-qm", "Another tracked file")
        self.job["base_ref"] = self.git("rev-parse", "HEAD").strip()
        self.pass_record("check")
        other.write_text("staged then restored\n")
        self.git("add", str(other))
        other.write_text("tracked\n")   # working copy equals HEAD; only the index differs
        self.assertEqual(status.status(self.root, self.job)["status"], "passed")
        other.write_text("a real edit\n")
        self.assertEqual(status.status(self.root, self.job)["status"], "stale")

    def test_deleting_a_tracked_file_after_a_pass_is_stale(self):
        other = self.root / "tracked-other.txt"
        other.write_text("tracked\n")
        self.git("add", str(other))
        self.git("commit", "-qm", "Another tracked file")
        self.job["base_ref"] = self.git("rev-parse", "HEAD").strip()
        self.pass_record("check")
        other.unlink()
        self.assertEqual(status.status(self.root, self.job)["status"], "stale")

    def test_a_symlinked_change_cannot_be_current(self):
        self.pass_record("check")
        (self.root / "link.txt").symlink_to(self.fixture)
        result = status.status(self.root, self.job)
        self.assertEqual(result["status"], "stale")
        self.assertIn("freshness", result["diagnostic"])

    def test_gates_are_a_separate_record_and_both_are_exit_criteria(self):
        self.assertEqual([item.split(":")[0] for item in status.exit_criteria(self.root, self.job)],
                         ["check-status=not-run", "gates-status=not-run"])
        self.run_check()
        self.assertEqual(status.status(self.root, self.job, "gates")["status"], "not-run")
        self.assertEqual([item.split(":")[0] for item in status.exit_criteria(self.root, self.job)],
                         ["gates-status=not-run"])
        self.pass_record("gates")
        self.assertEqual(status.exit_criteria(self.root, self.job), [])
        self.assertEqual(status.status(self.root, self.job)["status"], "passed")
        self.assertIn("GATES PASSED", self.output.getvalue())
        self.fixture.write_text("edited after both passed\n")
        self.assertEqual([item.split(":")[0] for item in status.exit_criteria(self.root, self.job)],
                         ["check-status=stale", "gates-status=stale"])

    def test_a_failed_gate_run_does_not_touch_the_check_record(self):
        self.run_check()
        with self.assertRaises(ValueError), redirect_stdout(self.output), status.track(self.root, self.job, "gates"):
            raise ValueError("clippy found a warning")
        self.assertEqual(status.status(self.root, self.job)["status"], "passed")
        gates = status.status(self.root, self.job, "gates")
        self.assertEqual(gates["status"], "failed")
        self.assertIn("clippy found a warning", gates["diagnostic"])
        self.assertIn("run gates again", self.output.getvalue())

    def test_exit_criteria_read_an_explicit_state_path(self):
        self.run_check()
        self.pass_record("gates")
        moved = self.directory / "persisted-tool-state.json"
        moved.write_bytes(self.path.read_bytes())
        with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_TOOL_STATE": str(self.directory / "absent.json")}):
            self.assertEqual(status.exit_criteria(self.root, self.job, path=moved), [])
            self.assertEqual(len(status.exit_criteria(self.root, self.job)), 2)

    def test_provenance_pins_status_helper_and_keeps_pre_helper_history_valid(self):
        scripts = self.root / "scripts"
        scripts.mkdir()
        required = (
            provenance.PROMPTS["parsed-consumer"], provenance.GOALS["parsed-consumer"],
            "card_agent_tools.py", "card_agent_context.py", "card_agent_contract.py",
            "card_agent_dossier.py", "card_agent_snapshots.py",
        )
        for name in required:
            (scripts / name).write_text("original trusted helper\n")
        self.git("add", "scripts")
        self.git("commit", "-qm", "Prior workflow")
        previous = self.git("rev-parse", "HEAD").strip()
        path = scripts / "card_agent_check_status.py"
        path.write_text("new bounded check status\n")
        self.git("add", str(path))
        self.git("commit", "-qm", "Pin check status")
        current = self.git("rev-parse", "HEAD").strip()
        receipt = provenance.capture_commit(self.root, "parsed-consumer", current)
        self.assertEqual(receipt["check_status_sha256"], hashlib.sha256(path.read_bytes()).hexdigest())
        self.assertEqual(provenance.capture(self.root, "parsed-consumer"), receipt)
        provenance.validate(receipt, self.root, "parsed-consumer")
        old = provenance.capture_commit(self.root, "parsed-consumer", previous)
        self.assertNotIn("check_status_sha256", old)
        provenance.validate(old, self.root, "parsed-consumer")
        with self.assertRaisesRegex(ValueError, "differs"):
            provenance.validate({**receipt, "check_status_sha256": "0" * 64}, self.root, "parsed-consumer")


class AttemptStateTests(unittest.TestCase):
    def test_another_attempts_state_file_is_refused_before_any_command(self):
        import os, tempfile
        from pathlib import Path
        from unittest import mock
        import card_agent_check_status as status
        with tempfile.TemporaryDirectory() as directory:
            job = Path(directory) / "job.json"
            job.write_text("{}")
            mine, parents = Path(directory) / "mine.json", Path(directory) / "parent.json"
            environment = {"VIZIER_CARD_AGENT_JOB": str(job), "VIZIER_CARD_AGENT_TOOL_STATE": str(parents)}
            with mock.patch.dict(os.environ, environment):
                status.require_attempt_state()  # An attempt that records no path keeps working.
                job.with_name(status.ATTEMPT_STATE).write_text(str(mine) + "\n")
                with self.assertRaisesRegex(ValueError, "another attempt's state file.*" + mine.name):
                    status.require_attempt_state()
            with mock.patch.dict(os.environ, {**environment, "VIZIER_CARD_AGENT_TOOL_STATE": str(mine)}):
                status.require_attempt_state()


if __name__ == "__main__":
    unittest.main()
