import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest
from unittest import mock

import card_agent_session_fork as fork
from test_card_agent_workflow import runner

SCRIPTS = Path(__file__).resolve().parents[1]
FAKE_APP_SERVER = r'''#!/usr/bin/env python3
import json, os, pathlib, sys
count_file = os.environ.get("FAKE_APP_SERVER_STARTS")
if count_file:
    path = pathlib.Path(count_file)
    count = int(path.read_text()) + 1 if path.exists() else 1
    path.write_text(str(count))
    if count <= int(os.environ.get("FAKE_SQLITE_STARTUP_FAILURES", "0")):
        print("Error: failed to initialize sqlite state runtime under /fake/.codex", file=sys.stderr)
        sys.exit(1)
results = {"initialize": {}, "thread/start": {"thread": {"id": "started-thread"}},
           "thread/fork": {"thread": {"id": "forked-thread"}}, "thread/goal/clear": {}}
with open(LOG, "a") as log:
    for line in sys.stdin:
        message = json.loads(line)
        log.write(json.dumps(message) + "\n")
        log.flush()
        if "id" not in message:
            continue
        method = message["method"]
        result = ({"goal": {"objective": message["params"]["objective"], "status": "active"}}
                  if method == "thread/goal/set" else results[method])
        print(json.dumps({"id": message["id"], "result": result}), flush=True)
'''


class SessionLookupTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.root = Path(self.temporary.name).resolve()
        self.prior = self.root / "attempts" / "job-1-parent" / "edit" / "jobs" / "job-1" / "worktree"
        self.current = self.root / "attempts" / "job-1-child" / "edit" / "jobs" / "job-1" / "worktree"
        self.current.mkdir(parents=True)

    def tearDown(self):
        self.temporary.cleanup()

    def claude_transcript(self, cwd, session="11111111-1111-4111-8111-111111111111"):
        directory = self.root / "claude" / "projects" / re.sub(r"[^A-Za-z0-9]", "-", str(cwd))
        directory.mkdir(parents=True, exist_ok=True)
        path = directory / f"{session}.jsonl"
        path.write_text(json.dumps({"type": "summary"}) + "\n" + json.dumps({"type": "user", "cwd": str(cwd)}) + "\n")
        return path

    def codex_rollout(self, cwd, thread, day="10"):
        directory = self.root / "codex" / "sessions" / "2026" / "09" / day
        directory.mkdir(parents=True, exist_ok=True)
        path = directory / f"rollout-2026-09-{day}T01-00-00-{thread}.jsonl"
        path.write_text(json.dumps({"type": "session_meta", "payload": {"id": thread, "cwd": str(cwd)}}) + "\n")
        return path

    def test_claude_session_is_the_parent_attempts_worktree_session_for_this_job(self):
        transcript = self.claude_transcript(self.prior)
        self.claude_transcript(self.root / "attempts" / "job-1-parent" / "edit" / "jobs" / "job-2" / "worktree",
                               "22222222-2222-4222-8222-222222222222")
        with mock.patch.dict(os.environ, {"CLAUDE_CONFIG_DIR": str(self.root / "claude")}):
            found = fork.claude_session("job-1-parent", "job-1")
            self.assertEqual((found["session"], found["transcript"], found["cwd"]),
                             (transcript.stem, str(transcript), str(self.prior)))
            self.assertIsNone(fork.claude_session("job-1-other", "job-1"))
            self.assertIsNone(fork.claude_session("job-1-parent", "job-3"))
            self.assertIsNone(fork.claude_session("../escape", "job-1"))
            staged = fork.stage_claude("job-1-parent", "job-1", self.current)
            copy = fork.claude_project(self.current) / transcript.name
            self.assertEqual(staged["copy"], str(copy))
            self.assertEqual(copy.read_bytes(), transcript.read_bytes())

    def test_staging_attempt_names_select_the_newest_other_session_of_the_job(self):
        older = self.codex_rollout(self.root / "state" / "attempt-a-1" / "jobs" / "packet" / "worktree", "thread-1", "09")
        newer = self.codex_rollout(self.root / "state" / "attempt-a-2" / "jobs" / "packet" / "worktree", "thread-2", "10")
        self.assertTrue(older.exists() and newer.exists())
        home = self.root / "codex"
        self.assertEqual(fork.codex_thread("packet", "packet", home)["session"], "thread-2")
        self.assertEqual(fork.codex_thread("packet-attempt-0a1b2c", "packet", home)["session"], "thread-2")
        current = self.root / "state" / "attempt-a-2" / "jobs" / "packet" / "worktree"
        self.assertEqual(fork.codex_thread("packet", "packet", home, current=current)["session"], "thread-1")
        self.assertIsNone(fork.codex_thread("unrelated", "packet", home))

    def test_reviewer_attempt_names_find_their_own_prior_session(self):
        """A packet reviewer retry must continue the review it was told to resume.

        The reviewer attempt id carries a role suffix, not just "attempt", so a
        matcher that only accepted <job>-attempt-<hex> silently sent every
        resumed reviewer down the fresh-session path while the retained draft
        still said the earlier conversation existed.
        """
        prior = self.codex_rollout(self.root / "state" / "packet-review-sol-2"
                                   / "packet-opus-review-2d38390558ed" / "attempt" / "jobs"
                                   / "packet" / "worktree", "thread-review", "11")
        home = self.root / "codex"
        self.assertTrue(prior.exists())
        for parent in ("packet-opus-review-2d38390558ed",
                       "packet-packet-review-f7438f7f4b28",
                       "packet-attempt-0a1b2c"):
            with self.subTest(parent=parent):
                self.assertEqual(fork.codex_thread(parent, "packet", home)["session"], "thread-review")
        # The separator still excludes a different job that merely shares a prefix.
        self.assertIsNone(fork.codex_thread("packet-other-job-1", "packet", home))
        self.assertIsNone(fork.codex_thread(7, "packet", home))

    def test_codex_thread_cli_prints_thread_and_prior_worktree(self):
        self.codex_rollout(self.prior, "thread-9")
        job = self.root / "job.json"
        job.write_text(json.dumps({"job_id": "job-1"}))
        environment = {**os.environ, "CODEX_HOME": str(self.root / "codex")}
        found = subprocess.run(("python3", str(SCRIPTS / "card_agent_session_fork.py"), "codex-thread",
                                "job-1-parent", str(job)), env=environment, text=True, capture_output=True, check=True)
        self.assertEqual(found.stdout.strip().split("\t"), ["thread-9", str(self.prior)])
        missing = subprocess.run(("python3", str(SCRIPTS / "card_agent_session_fork.py"), "codex-thread",
                                  "job-1-none", str(job)), env=environment, text=True, capture_output=True, check=True)
        self.assertEqual(missing.stdout, "")

    def test_continuation_tells_a_forked_session_its_counters_restart(self):
        # A fork carries the parent's conversation, which for an exhausted
        # parent ends in a decision to stand down. The note has to contradict
        # that memory outright, or the continuation repeats the parent's result.
        note = fork.continuation_note("/old/worktree", Path("/new/worktree"))
        self.assertIn("/old/worktree", note)
        self.assertIn("/new/worktree", note)
        self.assertIn("starts this attempt at zero", note)
        self.assertIn("not a reason", note)
        self.assertIn("task", note)


@unittest.skipUnless(shutil.which("node"), "node is required for the Codex goal helper")
class CodexGoalForkTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.root = Path(self.temporary.name).resolve()
        (self.root / "bin").mkdir()
        codex = self.root / "bin" / "codex"
        codex.write_text(FAKE_APP_SERVER.replace("LOG", repr(str(self.root / "requests.jsonl"))))
        codex.chmod(0o700)
        (self.root / "goal.txt").write_text("Finish the card job.")
        self.worktree = self.root / "worktree"
        self.worktree.mkdir()

    def tearDown(self):
        self.temporary.cleanup()

    def goal(self, command, *extra, extra_env=None):
        output = self.root / f"{command}.json"
        subprocess.run(("node", str(SCRIPTS / "frontend-edit-codex-goal.mjs"), command, "--cwd", str(self.worktree),
                        "--model", "gpt-5.6-luna", "--reasoning-effort", "max", "--goal-file",
                        str(self.root / "goal.txt"), "--output", str(output), *extra),
                       env={**os.environ, "PATH": f"{self.root / 'bin'}{os.pathsep}{os.environ['PATH']}",
                            **(extra_env or {})},
                       check=True, capture_output=True, text=True, timeout=60)
        requests = [json.loads(line) for line in (self.root / "requests.jsonl").read_text().splitlines()]
        return json.loads(output.read_text()), {r["method"]: r.get("params") for r in requests}

    def test_fork_uses_this_attempts_worktree_and_sets_the_goal_on_the_fork(self):
        written, requests = self.goal("fork", "--from-thread", "parent-thread")
        self.assertEqual((written["thread_id"], written["forked_from"]), ("forked-thread", "parent-thread"))
        forked = requests["thread/fork"]
        self.assertEqual((forked["threadId"], forked["cwd"], forked["excludeTurns"]),
                         ("parent-thread", str(self.worktree), True))
        self.assertEqual(forked["config"]["shell_environment_policy"]["inherit"], "none")
        self.assertNotIn("thread/start", requests)
        self.assertEqual(requests["thread/goal/set"]["threadId"], "forked-thread")

    def test_create_is_unchanged(self):
        written, requests = self.goal("create")
        self.assertEqual(written["thread_id"], "started-thread")
        self.assertNotIn("forked_from", written)
        self.assertEqual(requests["thread/start"]["serviceName"], "vizier-frontend-editor")
        self.assertNotIn("thread/fork", requests)

    def test_sqlite_startup_failure_retries_before_thread_start(self):
        starts = self.root / "starts"
        written, requests = self.goal(
            "create", extra_env={"FAKE_APP_SERVER_STARTS": str(starts),
                                 "FAKE_SQLITE_STARTUP_FAILURES": "1"})
        self.assertEqual(starts.read_text(), "2")
        self.assertEqual(written["thread_id"], "started-thread")
        self.assertEqual(sum(request["method"] == "thread/start" for request in
                             map(json.loads, (self.root / "requests.jsonl").read_text().splitlines())), 1)
        self.assertIn("thread/goal/set", requests)


class RunnerEnvironmentTests(unittest.TestCase):
    def test_only_a_draft_continuation_names_its_parent_attempt(self):
        paths = {key: Path("/attempt") / key for key in ("job", "prompt", "thread", "goal", "runtime_tool_state", "worktree")}
        job = {"job_kind": next(iter(runner.GOALS)), "model": "claude-opus-5", "reasoning_effort": "high"}
        inherited = {"PATH": "/bin", "VIZIER_CARD_AGENT_PARENT_ATTEMPT": "stale"}
        with mock.patch.object(runner, "build_environment", return_value=dict(inherited)):
            self.assertNotIn("VIZIER_CARD_AGENT_PARENT_ATTEMPT", runner.agent_environment(paths, job))
            continued = runner.agent_environment(paths, job, "job-1-parent")
        self.assertEqual(continued["VIZIER_CARD_AGENT_PARENT_ATTEMPT"], "job-1-parent")


if __name__ == "__main__":
    unittest.main()
