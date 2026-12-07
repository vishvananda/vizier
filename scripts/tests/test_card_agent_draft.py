"""Failed edits survive only as bounded drafts under explicit retry authority."""

import base64
from contextlib import ExitStack
import copy
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

from test_card_agent_workflow import implementation_job, runner, card_tools
import card_agent_draft as draft


SCRIPTS = Path(__file__).resolve().parents[1]


def exit_checks_passed(runtime_state):
    """Editor-agent code that records a genuine check and gates pass for its final tree."""
    return ("import json, os, sys\nfrom pathlib import Path\n"
            f"sys.path.insert(0, {str(SCRIPTS)!r})\n"
            f"os.environ['VIZIER_CARD_AGENT_TOOL_STATE'] = {str(runtime_state)!r}\n"
            "os.environ['VIZIER_CARD_AGENT_EXECUTOR'] = '0'\n"
            "import card_agent_check_status as status\n"
            "for kind in ('check', 'gates'):\n"
            "    with status.track(Path.cwd(), json.loads(Path(sys.argv[1]).read_text()), kind):\n"
            "        pass\n")


class DraftTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.repo = self.root / "repo"
        self.repo.mkdir()
        self.job = implementation_job()
        for relative in self.job["path_grant"]["exact"]:
            path = self.repo / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("base fixture\n")
        self.git("init", "-q")
        self.git("config", "user.name", "Draft Test")
        self.git("config", "user.email", "draft@example.invalid")
        self.git("add", ".")
        self.git("commit", "-qm", "Fixture base")
        self.base = self.git("rev-parse", "HEAD").strip()
        self.job["base_ref"] = self.base
        self.job.update(base_commit=self.base, allowed_paths=self.job["path_grant"]["exact"],
                        attempt_id="parent-attempt", executor_provenance={"workflow_commit": self.base})
        self.fixture = self.job["path_grant"]["exact"][1]
        self.paths = self.paths_for("parent")

    def git(self, *args):
        return subprocess.check_output(("git", *args), cwd=self.repo, text=True)

    def paths_for(self, name):
        paths = runner.attempt_paths(self.root / name, self.job["job_id"])
        paths["directory"].mkdir(parents=True)
        self.git("worktree", "add", "--quiet", "--detach", str(paths["worktree"]), self.base)
        paths["job"].write_text(json.dumps(self.job))
        paths["state"].write_text(json.dumps({"stage": "agent-failed"}))
        paths["analysis"].mkdir()
        paths["prompt"].write_text("Continue the fixture.")
        self.addCleanup(draft.runtime_path(paths["runtime_tool_state"]).unlink, missing_ok=True)
        self.addCleanup(paths["runtime_tool_state"].unlink, missing_ok=True)
        return paths

    def change(self, paths=None):
        paths = paths or self.paths
        (paths["worktree"] / self.fixture).write_text("partially implemented fixture\n")

    def envelope(self, checkpoint, attempt="retry-attempt"):
        data = draft.encode(checkpoint)
        return {"authorization": {"contract": draft.CONTINUATION, **draft.job_binding(self.job),
                                  "parent_attempt_id": checkpoint["attempt_id"], "attempt_id": attempt,
                                  "checkpoint_sha256": hashlib.sha256(data).hexdigest(),
                                  "authorization": {"event_id": 11, "event_type": "terminal-retry-authorized"}},
                "checkpoint_base64": base64.b64encode(data).decode()}

    def checkpoint(self):
        self.change()
        self.paths["result"].write_text('{"decision":"needs_review","reason":"fixture still fails"}')
        self.paths["tool_state"].write_text('{"focused_tests":3,"candidate_checks":1}')
        self.paths["log"].write_text("test exact_case failed: expected 2, got 1\n")
        draft.retain(self.paths, self.job)
        return json.loads(self.paths["checkpoint"].read_text())

    def test_abandon_retains_edits_and_notes_without_retaining_worktree(self):
        self.change()
        self.paths["runtime_tool_state"].write_text('{"focused_tests":3,"candidate_checks":1}')
        with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_TOOL_STATE": str(self.paths["runtime_tool_state"])}):
            card_tools.abandon_job(self.paths["worktree"], self.job, [])
        self.assertEqual((self.paths["worktree"] / self.fixture).read_text(), "base fixture\n")
        self.paths["result"].write_text('{"decision":"needs_review","reason":"fixture failure"}')
        with mock.patch.object(runner, "ROOT", self.repo):
            runner.cleanup_failed_worktree(self.paths, self.job, False)
        checkpoint = json.loads(self.paths["checkpoint"].read_text())
        self.assertEqual(checkpoint["verification"], "unverified")
        self.assertIn('"focused_tests":3', checkpoint["notes"]["tool_state"]["text"])
        self.assertIn("fixture failure", checkpoint["notes"]["result"]["text"])
        self.assertEqual(checkpoint["executor_provenance"], self.job["executor_provenance"])
        self.assertFalse(self.paths["worktree"].exists())
        self.assertFalse(self.paths["candidate"].exists())
        self.assertEqual(json.loads(self.paths["state"].read_text())["stage"], "agent-failed")

    def test_restored_fixture_is_packaged_unverified_without_reconstruction(self):
        failed_agent = self.root / "failed-agent"
        failed_agent.write_text("#!/usr/bin/env python3\nfrom pathlib import Path\n"
                                f"Path({self.fixture!r}).write_text('partially implemented fixture\\n')\n"
                                "print('fixture test failed: expected 2, got 1')\nraise SystemExit(2)\n")
        failed_agent.chmod(0o755)
        with ExitStack() as stack:
            stack.enter_context(mock.patch.object(runner, "prepare", return_value=self.paths))
            stack.enter_context(mock.patch.object(runner, "ROOT", self.repo))
            stack.enter_context(mock.patch.object(runner, "require_executor_tools"))
            stack.enter_context(mock.patch.object(runner, "agent_environment", return_value=os.environ.copy()))
            with self.assertRaises(subprocess.CalledProcessError):
                runner.run_attempt(self.paths["job"], self.root, failed_agent, stream_log=False)
        self.assertFalse(self.paths["worktree"].exists())
        self.assertFalse(self.paths["candidate"].exists())
        checkpoint = json.loads(self.paths["checkpoint"].read_text())
        self.assertIn("fixture test failed", checkpoint["notes"]["log"]["text"])
        retry = self.paths_for("retry")
        job = {**self.job, "attempt_id": "retry-attempt", "execution": {}, "model": "test", "reasoning_effort": "test"}
        retry["job"].write_text(json.dumps(job))
        envelope_path = self.root / "resume.json"
        draft.write_json(envelope_path, self.envelope(checkpoint))
        # The second worker only reads the previously edited fixture. It never
        # writes implementation code or parses a transcript to recreate it.
        agent = self.root / "resume-agent"
        result = {"contract": "card-edit-result-v1", "schema_version": 1, "job_id": job["job_id"],
                  "decision": "completed", "summary": "Retained fixture implemented", "reason": "",
                  "case_ids": sorted(job["evidence"]["set_cases"] + job["evidence"]["foundation_cases"]),
                  "test_filters": sorted(job["evidence"]["compiler_tests"] + job["evidence"]["runtime_tests"] + job["evidence"]["roundtrip_tests"]),
                  "changed_semantics": job["claims"]["semantic"],
                  "changed_serialization": job["claims"]["serialized_boundaries"],
                  "remaining_clauses": [], "commit_message": "Continue retained fixture"}
        agent.write_text("#!/usr/bin/env python3\nimport json,sys\nfrom pathlib import Path\n"
                         f"assert Path({self.fixture!r}).read_text() == 'partially implemented fixture\\n'\n"
                         + exit_checks_passed(retry["runtime_tool_state"])
                         + f"Path(sys.argv[2]).write_text(json.dumps({result!r}))\n")
        agent.chmod(0o755)
        with ExitStack() as stack:
            stack.enter_context(mock.patch.object(runner, "prepare", return_value=retry))
            stack.enter_context(mock.patch.object(runner, "ROOT", self.repo))
            stack.enter_context(mock.patch.object(runner, "require_executor_tools"))
            stack.enter_context(mock.patch.object(runner, "agent_environment", return_value=os.environ.copy()))
            checks = stack.enter_context(mock.patch.object(runner, "run_tools"))
            output = runner.run_attempt(retry["job"], self.root, agent, stream_log=False, resume_draft=envelope_path)
        self.assertEqual([call.args[2] for call in checks.call_args_list], ["audit"])
        self.assertEqual(output["status"], "candidate")
        self.assertEqual(output["candidate"]["verification"], "unverified")
        self.assertNotIn("validated", output)
        # Only this attempt's own passes, for its own worktree, met the exit criteria.
        retained = json.loads(retry["tool_state"].read_text())
        self.assertEqual({retained[slot]["worktree"] for slot in ("last_check", "last_gates")},
                         {str(retry["worktree"].resolve())})
        self.assertFalse(retry["worktree"].exists())
        self.assertEqual(json.loads(retry["continuation"].read_text())["authorization"]["event_id"], 11)

    def completed_result(self, job):
        return {"contract": "card-edit-result-v1", "schema_version": 1, "job_id": job["job_id"],
                "decision": "completed", "summary": "Fixture implemented", "reason": "",
                "case_ids": sorted(job["evidence"]["set_cases"] + job["evidence"]["foundation_cases"]),
                "test_filters": sorted(job["evidence"]["compiler_tests"] + job["evidence"]["runtime_tests"]
                                       + job["evidence"]["roundtrip_tests"]),
                "changed_semantics": job["claims"]["semantic"],
                "changed_serialization": job["claims"]["serialized_boundaries"],
                "remaining_clauses": [], "commit_message": "Implement the fixture"}

    def finished_parent(self, stage="exit-criteria-unmet"):
        """A parent that returned a completed result and then lost it to a terminal step."""
        self.change()
        self.paths["result"].write_text(json.dumps(self.completed_result(self.job)))
        self.paths["state"].write_text(json.dumps({"stage": stage}))
        draft.retain(self.paths, self.job)
        return json.loads(self.paths["checkpoint"].read_text())

    def continue_finished(self, checkpoint, tools):
        retry = self.paths_for("retry")
        job = {**self.job, "attempt_id": "retry-attempt", "execution": {}, "model": "test", "reasoning_effort": "test"}
        retry["job"].write_text(json.dumps(job))
        envelope_path = self.root / "resume.json"
        draft.write_json(envelope_path, self.envelope(checkpoint))
        started = self.root / "model-started"
        agent = self.root / "resume-agent"
        agent.write_text("#!/usr/bin/env python3\nimport json,sys\nfrom pathlib import Path\n"
                         f"Path({str(started)!r}).write_text('started')\n"
                         + exit_checks_passed(retry["runtime_tool_state"])
                         + f"Path(sys.argv[2]).write_text(json.dumps({self.completed_result(job)!r}))\n")
        agent.chmod(0o755)
        with ExitStack() as stack:
            stack.enter_context(mock.patch.object(runner, "prepare", return_value=retry))
            stack.enter_context(mock.patch.object(runner, "ROOT", self.repo))
            stack.enter_context(mock.patch.object(runner, "require_executor_tools"))
            stack.enter_context(mock.patch.object(runner, "agent_environment", return_value=os.environ.copy()))
            checks = stack.enter_context(mock.patch.object(runner, "run_tools", side_effect=tools(retry, job)))
            output = runner.run_attempt(retry["job"], self.root, agent, stream_log=False, resume_draft=envelope_path)
        return retry, output, [call.args[2] for call in checks.call_args_list], started.exists()

    def passing_tools(self, retry, job):
        import card_agent_check_status as status
        def run(_paths, _environment, command):
            if command in ("check", "gates"):
                with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_TOOL_STATE": str(retry["runtime_tool_state"]),
                                                  "VIZIER_CARD_AGENT_EXECUTOR": "0"}):
                    with status.track(retry["worktree"], job, command):
                        pass
        return run

    def test_a_finished_draft_that_still_passes_is_packaged_without_a_model(self):
        retry, output, commands, model_started = self.continue_finished(self.finished_parent(), self.passing_tools)
        self.assertFalse(model_started)
        self.assertEqual(commands, ["check", "gates", "audit"])
        self.assertEqual(output["status"], "candidate")
        self.assertEqual(output["result"]["commit_message"], "Implement the fixture")
        state = json.loads(retry["state"].read_text())
        self.assertTrue(state["certified_without_model"])
        # The parent's passes earned nothing: both slots were met by this attempt, on its own tree.
        retained = json.loads(retry["tool_state"].read_text())
        self.assertEqual({retained[slot]["worktree"] for slot in ("last_check", "last_gates")},
                         {str(retry["worktree"].resolve())})

    def test_a_finished_draft_that_no_longer_passes_starts_the_model_with_the_failure(self):
        def failing(retry, job):
            passing = self.passing_tools(retry, job)
            calls = []
            def run(paths, environment, command):
                calls.append(command)
                if calls == ["check"]:
                    raise subprocess.CalledProcessError(1, ("card-agent-tools.py", "check"))
                passing(paths, environment, command)
            return run
        retry, output, commands, model_started = self.continue_finished(self.finished_parent("verifying"), failing)
        self.assertTrue(model_started)
        self.assertEqual(commands, ["check", "audit"])
        self.assertEqual(output["status"], "candidate")
        self.assertNotIn("certified_without_model", json.loads(retry["state"].read_text()))
        self.assertIn("did not pass", retry["prompt"].read_text())

    def test_a_result_something_downstream_judged_is_never_reused(self):
        for stage, decision in (("candidate", "completed"), ("exit-criteria-unmet", "needs_review")):
            with self.subTest(stage=stage, decision=decision):
                paths = self.paths_for(f"notes-{stage}-{decision}")
                result = {**self.completed_result(self.job), "decision": decision,
                          **({"reason": "unfinished"} if decision != "completed" else {})}
                note = lambda value: {"text": json.dumps(value), "truncated": False}
                paths["continuation_notes"].write_text(json.dumps(
                    {"notes": {"state": note({"stage": stage}), "result": note(result)}}))
                self.assertIsNone(runner.retained_completed_result(paths, self.job))

    def test_failed_validation_retains_parent_lineage_and_no_candidate(self):
        checkpoint = self.checkpoint()
        retry = self.paths_for("retry-failure")
        job = {**self.job, "attempt_id": "retry-attempt"}
        draft.restore(retry, job, self.envelope(checkpoint))
        with mock.patch.object(runner, "ROOT", self.repo):
            runner.cleanup_failed_worktree(retry, job, False)
        retained = json.loads(retry["checkpoint"].read_text())
        self.assertEqual(retained["parent"], {"attempt_id": "parent-attempt", "sha256": self.envelope(checkpoint)["authorization"]["checkpoint_sha256"]})
        self.assertFalse(retry["candidate"].exists())
        self.assertTrue(self.paths["checkpoint"].exists())

    def test_failure_notes_are_available_through_the_bounded_helper(self):
        checkpoint = self.checkpoint()
        retry = self.paths_for("retry-notes")
        draft.restore(retry, {**self.job, "attempt_id": "retry-attempt"}, self.envelope(checkpoint))
        output = io.StringIO()
        state = retry["directory"] / "fresh-tool-state.json"
        with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_JOB": str(retry["job"]),
                                          "VIZIER_CARD_AGENT_TOOL_STATE": str(state)}), \
                mock.patch("sys.stdout", output):
            card_tools.show_draft_notes(self.job, [])
        notes = json.loads(output.getvalue())
        self.assertEqual(notes["verification"], "unverified")
        self.assertIn("expected 2, got 1", notes["note_tails"]["log"])
        self.assertIn('"focused_tests":3', notes["note_tails"]["tool_state"])
        # The tails are the parent's spend; this attempt has its own counters,
        # so an exhausted parent never reads as an exhausted continuation.
        self.assertTrue(notes["note_tails_are_the_parent_attempt"])
        self.assertTrue(notes["parent_budget_does_not_bind_this_attempt"])
        budget = notes["this_attempt_budget"]
        self.assertEqual(budget["focused_tests"]["used"], 0)
        self.assertEqual(budget["candidate_checks"]["used"], 0)
        self.assertEqual(budget["gate_runs"]["remaining"], budget["gate_runs"]["limit"])

    def test_rejects_wrong_job_base_grant_attempt_digest_and_missing_authority(self):
        checkpoint = self.checkpoint()
        envelope = self.envelope(checkpoint)
        for key, value in (("job_id", "other-job"), ("base_commit", "b" * 40),
                           ("path_grant_digest", "b" * 64), ("job_digest", "b" * 64),
                           ("attempt_id", "other-attempt"), ("parent_attempt_id", "other-parent"),
                           ("checkpoint_sha256", "b" * 64), ("authorization", {})):
            altered = copy.deepcopy(envelope)
            altered["authorization"][key] = value
            with self.subTest(key=key), self.assertRaises(ValueError):
                draft.validate_continuation(altered, self.job, "retry-attempt")

    def test_rejects_ungranted_files_symlinks_traversal_and_stale_head(self):
        worktree = self.paths["worktree"]
        (worktree / "ungranted").write_text("outside grant")
        with self.assertRaisesRegex(ValueError, "grant"):
            draft.snapshot(worktree, self.job)
        (worktree / "ungranted").unlink()
        path = worktree / self.fixture
        path.unlink()
        path.symlink_to(self.repo / self.fixture)
        with self.assertRaisesRegex(ValueError, "symlink"):
            draft.snapshot(worktree, self.job)
        path.unlink()
        path.write_text("base fixture\n")
        for invalid in ("../escape", "/escape", "compliance/../escape", "compliance//escape", ".git/config"):
            with self.subTest(path=invalid), self.assertRaises(ValueError):
                draft.relative_path(invalid)
        stale = {**self.job, "base_ref": "a" * 40, "base_commit": "a" * 40}
        with self.assertRaisesRegex(ValueError, "exact base"):
            draft.snapshot(worktree, stale)

    def test_restore_checks_all_targets_before_writing_and_requires_clean_base(self):
        checkpoint = self.checkpoint()
        retry = self.paths_for("unsafe-restore")
        job = {**self.job, "attempt_id": "retry-attempt"}
        (retry["worktree"] / "ungranted").write_text("keep")
        with self.assertRaisesRegex(ValueError, "clean"):
            draft.restore(retry, job, self.envelope(checkpoint))
        self.assertEqual((retry["worktree"] / self.fixture).read_text(), "base fixture\n")
        (retry["worktree"] / "ungranted").unlink()
        checkpoint["files"].append({"path": "../escape", "mode": None, "content": None, "sha256": None})
        with self.assertRaises(ValueError):
            draft.restore(retry, job, self.envelope(checkpoint))
        self.assertEqual((retry["worktree"] / self.fixture).read_text(), "base fixture\n")

    def test_oversize_and_unsafe_snapshot_does_not_prevent_failure_cleanup(self):
        self.change()
        (self.paths["worktree"] / self.fixture).write_bytes(b"x" * (draft.MAX_FILE_BYTES + 1))
        with self.assertRaisesRegex(ValueError, "bound"):
            draft.snapshot(self.paths["worktree"], self.job)
        with mock.patch.object(runner, "ROOT", self.repo):
            runner.cleanup_failed_worktree(self.paths, self.job, False)
        self.assertFalse(self.paths["worktree"].exists())
        self.assertFalse(self.paths["checkpoint"].exists())

    def test_restoration_cannot_reuse_parent_or_newer_model_grant(self):
        checkpoint = self.checkpoint()
        changed_job = {**self.job, "execution_profile": "astra-implement"}
        with self.assertRaisesRegex(ValueError, "authorization"):
            draft.validate_continuation(self.envelope(checkpoint), changed_job, "retry-attempt")
        with self.assertRaisesRegex(ValueError, "explicit terminal retry"):
            draft.validate_continuation(self.envelope(checkpoint, "parent-attempt"), self.job, "parent-attempt")
