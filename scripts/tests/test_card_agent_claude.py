import json
import re
import os
from pathlib import Path
import pwd
import subprocess
import sys
import tempfile
import textwrap
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_usage as usage
from card_agent_process import OPERATIONAL_EXIT

WRAPPER = SCRIPTS / "card-agent-claude.py"
USAGE = {"inputTokens": 10, "outputTokens": 20, "thinkingTokens": 4, "cacheReadInputTokens": 100,
         "cacheCreationInputTokens": 30, "webSearchRequests": 0, "costUSD": 0.4,
         "contextWindow": 1000000, "maxOutputTokens": 128000}

FAKE = r'''#!/usr/bin/env python3
import json, os, sys
from pathlib import Path
argv = sys.argv[1:]
def value(flag):
    return argv[argv.index(flag) + 1] if flag in argv else None
prompt = sys.stdin.read()
with open(LOG, "a") as log:
    log.write(json.dumps({"argv": argv, "stdin": prompt, "env": {key: os.environ.get(key) for key in (
        "USER", "SSH_AUTH_SOCK", "ANTHROPIC_API_KEY", "CLAUDE_CODE_SUBPROCESS_ENV_SCRUB",
        "CLAUDE_CODE_DISABLE_AUTO_MEMORY", "BASH_MAX_TIMEOUT_MS",
        "ANTHROPIC_BASE_URL", "ANTHROPIC_AUTH_TOKEN")}}) + "\n")
session = value("--session-id") or value("--resume")
model = value("--model")
tools = [tool for tool in (value("--tools") or "").split(",") if tool]
def emit(**event):
    event.setdefault("session_id", session)
    print(json.dumps(event), flush=True)
emit(type="system", subtype="init", model=model, tools=tools + EXTRA_TOOLS,
     permissionMode=value("--permission-mode"), mcp_servers=[], plugins=[], claude_code_version="test")
if prompt.startswith("/goal clear"):
    emit(type="result", subtype="success", is_error=False, result="Goal cleared", modelUsage={})
    sys.exit(0)
SCENARIO
'''


def fake_claude(root: Path, scenario: str, extra_tools=()) -> Path:
    path = root / "fake-claude"
    body = FAKE.replace("LOG", repr(str(root / "claude-calls.jsonl"))).replace(
        "EXTRA_TOOLS", repr(list(extra_tools))).replace("SCENARIO", textwrap.dedent(scenario))
    path.write_text(body)
    path.chmod(0o700)
    return path


def result_event(text, **fields):
    return ("emit(type='result', subtype='success', is_error=False, result=" + repr(text)
            + ", total_cost_usd=0.4, modelUsage={'claude-opus-5': " + repr(USAGE) + "}"
            + "".join(f", {key}={value!r}" for key, value in fields.items()) + ")\n")


def assistant_event():
    return ("emit(type='assistant', message={'id': 'msg-1', 'model': model, 'content': "
            "[{'type': 'tool_use', 'id': 'tool-1', 'name': 'Bash', 'input': {'command': 'cargo check'}}], "
            "'usage': {'input_tokens': 10, 'cache_read_input_tokens': 100, 'cache_creation_input_tokens': 30, "
            "'cache_creation': {'ephemeral_5m_input_tokens': 0, 'ephemeral_1h_input_tokens': 30}, "
            "'output_tokens': 20}})\n")


GOAL_MET = "emit(type='attachment', attachment={'type': 'goal_status', 'met': True, 'reason': 'ready'})\n"
GOAL_INSTALLED = ("emit(type='attachment', attachment={'type': 'goal_status', 'met': False, "
                  "'sentinel': True, 'condition': 'x'})\n")
STOP_REJECTED = ("emit(type='user', message={'role': 'user', 'content': "
                 "'Stop hook feedback:\\n[card goal]: focused checks have not run'})\n")
COMPLETED = json.dumps({"decision": "completed", "summary": "done"})


class ClaudeWrapperTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.root = Path(self.temporary.name).resolve()
        self.attempt = self.root / "attempt"
        self.worktree = self.attempt / "worktree"
        self.worktree.mkdir(parents=True)
        self.srt = self.root / "fake-srt"
        self.srt.write_text("#!/bin/sh\necho vizier-sandbox-ok\n")
        self.srt.chmod(0o700)
        (self.attempt / "job.json").write_text("{}")
        (self.attempt / "prompt.txt").write_text("Implement the assigned card batch.\n")
        (self.root / "goal.txt").write_text("The worktree and terminal result are ready for independent checks.")

    def tearDown(self):
        self.temporary.cleanup()

    def environment(self, claude, **extra):
        return {"PATH": os.environ["PATH"], "HOME": str(self.root), "TMPDIR": str(self.root),
                "SSH_AUTH_SOCK": "/private/agent.sock", "ANTHROPIC_API_KEY": "sk-not-for-bash",
                "VIZIER_CLAUDE_PATH": str(claude), "VIZIER_SRT_PATH": str(self.srt),
                "CLAUDE_CONFIG_DIR": str(self.root / "claude-config"),
                "VIZIER_CLAUDE_CAPACITY_HOLD": str(self.root / "hold.json"),
                "VIZIER_CARD_AGENT_PROMPT_PATH": str(self.attempt / "prompt.txt"),
                "VIZIER_CARD_AGENT_THREAD_PATH": str(self.attempt / "thread.json"),
                "VIZIER_CARD_AGENT_GOAL_STATUS_PATH": str(self.attempt / "goal.json"),
                "VIZIER_CARD_AGENT_GOAL_FILE": str(self.root / "goal.txt"),
                "VIZIER_CARD_AGENT_MODEL": "claude-opus-5", "VIZIER_CARD_AGENT_REASONING_EFFORT": "high",
                "VIZIER_CARD_AGENT_SANDBOX": "workspace-write", **extra}

    def edit(self, claude, **extra):
        return subprocess.run((sys.executable, str(WRAPPER), str(self.attempt / "job.json"),
                               str(self.attempt / "result.json")), cwd=self.worktree,
                              env=self.environment(claude, **extra), text=True, capture_output=True, timeout=60)

    def calls(self):
        return [json.loads(line) for line in (self.root / "claude-calls.jsonl").read_text().splitlines()]

    def gateway(self, claude, backend="claude-openrouter", **extra):
        """A job assigned the Claude-harness gateway backend, with its key file."""
        key = self.root / "gateway-key"
        key.write_text("gateway-secret-value\n")
        (self.attempt / "job.json").write_text(json.dumps(
            {"job_id": "gateway-attempt", "runtime": {"backend": backend}}))
        return self.edit(claude, VIZIER_CARD_AGENT_GATEWAY_KEY_FILE=str(key),
                         VIZIER_CARD_AGENT_GATEWAY_ANTHROPIC_BASE_URL="https://gateway.test/api",
                         **extra)

    def completing(self):
        """A gateway run that reaches a graded goal verdict and a result."""
        return fake_claude(self.root, GOAL_MET + result_event(COMPLETED))

    def test_gateway_binding_points_the_harness_at_the_gateway(self):
        """Without these three the CLI silently falls back to the subscription.

        The failure it reports is only that the model "may not exist", which
        hides the real cause. ANTHROPIC_API_KEY is set empty on purpose: with
        it populated Claude Code prefers API billing over the token.
        """
        result = self.gateway(self.completing())
        self.assertEqual(result.returncode, 0, result.stderr)
        env = self.calls()[0]["env"]
        self.assertEqual(env["ANTHROPIC_BASE_URL"], "https://gateway.test/api")
        self.assertEqual(env["ANTHROPIC_AUTH_TOKEN"], "gateway-secret-value")
        self.assertEqual(env["ANTHROPIC_API_KEY"], "")

    def test_a_subscription_binding_still_receives_no_gateway_credentials(self):
        """The gateway exception must not leak into the subscription lane."""
        result = self.edit(fake_claude(self.root, GOAL_MET + result_event(COMPLETED)))
        self.assertEqual(result.returncode, 0, result.stderr)
        env = self.calls()[0]["env"]
        self.assertIsNone(env["ANTHROPIC_BASE_URL"])
        self.assertIsNone(env["ANTHROPIC_AUTH_TOKEN"])
        # The wrapper never passes the host's own key to the model either.
        self.assertNotEqual(env["ANTHROPIC_API_KEY"], "sk-not-for-bash")

    def test_a_gateway_binding_without_a_key_file_is_refused(self):
        (self.attempt / "job.json").write_text(json.dumps(
            {"job_id": "gateway-attempt", "runtime": {"backend": "claude-openrouter"}}))
        result = self.edit(fake_claude(self.root, GOAL_MET + result_event(COMPLETED)))
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("VIZIER_CARD_AGENT_GATEWAY_KEY_FILE", result.stderr)

    def test_thread_json_records_the_backend_that_ran(self):
        self.assertEqual(self.gateway(self.completing()).returncode, 0)
        thread = json.loads((self.attempt / "thread.json").read_text())
        self.assertEqual(thread["backend"], "claude-openrouter")

    def test_a_draft_continuation_forks_the_parent_attempts_session(self):
        (self.attempt / "job.json").write_text(json.dumps({"job_id": "job-1"}))
        prior = self.root / "attempts" / "job-1-parent" / "edit" / "jobs" / "job-1" / "worktree"
        old = "11111111-1111-4111-8111-111111111111"
        source = self.root / "claude-config" / "projects" / re.sub(r"[^A-Za-z0-9]", "-", str(prior))
        source.mkdir(parents=True)
        (source / f"{old}.jsonl").write_text(json.dumps({"type": "user", "cwd": str(prior)}) + "\n")
        staged = self.root / "claude-config" / "projects" / re.sub(r"[^A-Za-z0-9]", "-", str(self.worktree))
        # The fake records whether the parent transcript was staged for --resume.
        claude = fake_claude(self.root, f"Path({str(self.root / 'saw-copy')!r}).write_text("
                                        f"str(Path({str(staged)!r}, value('--resume') + '.jsonl').exists()))\n"
                             + GOAL_MET + result_event(COMPLETED))
        process = self.edit(claude, VIZIER_CARD_AGENT_PARENT_ATTEMPT="job-1-parent")
        self.assertEqual(process.returncode, 0, process.stderr)
        thread = json.loads((self.attempt / "thread.json").read_text())
        argv = self.calls()[0]["argv"]
        self.assertEqual(argv[argv.index("--resume") + 1], old)
        self.assertIn("--fork-session", argv)
        self.assertEqual(argv[argv.index("--session-id") + 1], thread["thread_id"])
        self.assertNotEqual(thread["thread_id"], old)
        self.assertEqual(thread["forked_from"], old)
        self.assertEqual((self.root / "saw-copy").read_text(), "True")
        self.assertFalse((staged / f"{old}.jsonl").exists())
        instructions = Path(argv[argv.index("--append-system-prompt-file") + 1]).read_text()
        self.assertTrue(instructions.startswith("# Continuing your earlier attempt"))
        self.assertIn(str(prior), instructions)
        self.assertIn('"event": "session-fork"', process.stdout)

    def test_a_continuation_without_a_local_parent_session_starts_fresh(self):
        (self.attempt / "job.json").write_text(json.dumps({"job_id": "job-1"}))
        claude = fake_claude(self.root, GOAL_MET + result_event(COMPLETED))
        process = self.edit(claude, VIZIER_CARD_AGENT_PARENT_ATTEMPT="job-1-parent")
        self.assertEqual(process.returncode, 0, process.stderr)
        argv = self.calls()[0]["argv"]
        self.assertNotIn("--resume", argv)
        self.assertNotIn("--fork-session", argv)
        self.assertNotIn("forked_from", json.loads((self.attempt / "thread.json").read_text()))
        self.assertIn('"event": "session-fork-unavailable"', process.stdout)

    def test_graded_goal_completion_writes_result_thread_goal_and_usage(self):
        claude = fake_claude(self.root, GOAL_INSTALLED + assistant_event() + GOAL_MET + result_event(COMPLETED))
        process = self.edit(claude)
        self.assertEqual(process.returncode, 0, process.stderr)
        self.assertEqual(json.loads((self.attempt / "result.json").read_text())["decision"], "completed")
        thread = json.loads((self.attempt / "thread.json").read_text())
        goal = json.loads((self.attempt / "goal.json").read_text())
        self.assertEqual((thread["backend"], goal["goal"]["status"], goal["goal"]["evidence"]),
                         ("claude", "complete", "stream"))
        call = self.calls()[0]
        argv = call["argv"]
        self.assertTrue(call["stdin"].startswith("/goal The worktree and terminal result"))
        self.assertEqual(argv[argv.index("--session-id") + 1], thread["thread_id"])
        self.assertEqual(argv[argv.index("--tools") + 1], "Bash,Read,Edit,Write,Glob,Grep")
        self.assertEqual(argv[argv.index("--allowedTools") + 1], "Bash,Read,Edit,Write,Glob,Grep")
        self.assertEqual(argv[argv.index("--permission-mode") + 1], "acceptEdits")
        for flag in ("--restricted", "--strict-mcp-config", "--permission-prompts"):
            self.assertIn(flag, argv)
        settings = json.loads(Path(argv[argv.index("--settings") + 1]).read_text())
        self.assertTrue(settings["sandbox"]["enabled"])
        self.assertIn(str(self.worktree), settings["sandbox"]["filesystem"]["allowWrite"])
        instructions = Path(argv[argv.index("--append-system-prompt-file") + 1]).read_text()
        self.assertIn("Implement the assigned card batch.", instructions)
        recorded = usage.collect(self.attempt)
        self.assertEqual((recorded["status"], recorded["estimated_usd"]), ("recorded", 0.4))
        self.assertEqual(recorded["models"][0]["reasoning_effort"], "high")
        self.assertIn("session id: " + thread["thread_id"], process.stdout)
        self.assertEqual(call["env"]["USER"], pwd.getpwuid(os.getuid()).pw_name)
        self.assertIsNone(call["env"]["SSH_AUTH_SOCK"])
        self.assertIsNone(call["env"]["ANTHROPIC_API_KEY"])
        # The scrub would force the default permission mode and deny tools.
        self.assertIsNone(call["env"]["CLAUDE_CODE_SUBPROCESS_ENV_SCRUB"])
        self.assertEqual(call["env"]["CLAUDE_CODE_DISABLE_AUTO_MEMORY"], "1")
        self.assertEqual(call["env"]["BASH_MAX_TIMEOUT_MS"], "3600000")

    def test_missing_login_is_operational_not_a_model_failure(self):
        scenario = "emit(type='result', subtype='success', is_error=True, result='Not logged in · Please run /login')\n"
        process = self.edit(fake_claude(self.root, scenario))
        self.assertEqual(process.returncode, OPERATIONAL_EXIT)
        self.assertIn("Claude authentication failed", process.stderr)

    def test_rejected_goal_fails_a_completed_result_but_not_a_terminal_refusal(self):
        claude = fake_claude(self.root, STOP_REJECTED + result_event(COMPLETED))
        process = self.edit(claude)
        self.assertEqual(process.returncode, 1)
        self.assertIn("left goal active", process.stderr)
        self.assertEqual(json.loads((self.attempt / "goal.json").read_text())["goal"]["status"], "active")
        claude = fake_claude(self.root, STOP_REJECTED + result_event(json.dumps({"decision": "needs_review"})))
        self.assertEqual(self.edit(claude).returncode, 0)

    def test_missing_stream_verdict_uses_the_session_transcript(self):
        scenario = ("path = Path(os.environ['CLAUDE_CONFIG_DIR']) / 'projects' / 'p' / (session + '.jsonl')\n"
                    "path.parent.mkdir(parents=True, exist_ok=True)\n"
                    "path.write_text(json.dumps({'type': 'attachment', 'attachment': "
                    "{'type': 'goal_status', 'met': True, 'reason': 'ready'}}) + '\\n')\n"
                    + result_event(COMPLETED))
        process = self.edit(fake_claude(self.root, scenario))
        self.assertEqual(process.returncode, 0, process.stderr)
        goal = json.loads((self.attempt / "goal.json").read_text())["goal"]
        self.assertEqual((goal["status"], goal["evidence"]), ("complete", "transcript"))

    def test_unverified_goal_fails_closed(self):
        process = self.edit(fake_claude(self.root, result_event(COMPLETED)))
        self.assertEqual(process.returncode, 1)
        self.assertIn("left goal unverified", process.stderr)

    def test_isolation_mismatch_stops_before_model_work(self):
        claude = fake_claude(self.root, "import time\ntime.sleep(30)\n" + result_event(COMPLETED),
                             extra_tools=("WebFetch",))
        process = self.edit(claude)
        self.assertEqual(process.returncode, OPERATIONAL_EXIT)
        self.assertIn("unexpected tools: WebFetch", process.stderr)
        self.assertFalse((self.attempt / "result.json").exists())

    def test_usage_limit_is_retained_as_capacity(self):
        scenario = ("emit(type='rate_limit_event', rate_limit_info={'resetsAt': 1800000000})\n"
                    "emit(type='result', subtype='success', is_error=True, "
                    "result=\"You've hit your usage limit\", modelUsage={})\n")
        process = self.edit(fake_claude(self.root, scenario))
        self.assertEqual(process.returncode, 1)
        self.assertIn("ERROR: Claude capacity: usage-limit", process.stdout)
        limit = json.loads((self.attempt / "claude-capacity.json").read_text())
        self.assertEqual(limit["resets_at"], 1800000000)
        hold = json.loads((self.root / "hold.json").read_text())
        self.assertEqual(hold["until"], 1800000000 + 120)

    def test_sandbox_preflight_failure_is_operational(self):
        self.srt.write_text("#!/bin/sh\necho escaped\n")
        process = self.edit(fake_claude(self.root, result_event(COMPLETED)))
        self.assertEqual(process.returncode, OPERATIONAL_EXIT)
        self.assertFalse((self.root / "claude-calls.jsonl").exists())

    def test_review_and_same_session_correction_accumulate_usage(self):
        claude = fake_claude(self.root, assistant_event() + result_event("not json"))
        environment = self.environment(claude)
        review = self.attempt / "review"
        review.mkdir()
        first = subprocess.run((sys.executable, str(WRAPPER), "exec", "--model", "claude-opus-5", "--effort", "medium",
                                "--mode", "read-only", "--output", str(review / "result.json"),
                                "--thread", str(review / "thread.json"), "-"),
                               cwd=self.worktree, env=environment, input="Review this tree.", text=True,
                               capture_output=True, timeout=60)
        self.assertEqual(first.returncode, 0, first.stderr)
        session = json.loads((review / "thread.json").read_text())["thread_id"]
        claude = fake_claude(self.root, result_event(COMPLETED))
        second = subprocess.run((sys.executable, str(WRAPPER), "exec", "--model", "claude-opus-5", "--effort", "medium",
                                 "--mode", "read-only", "--no-tools", "--clear-goal",
                                 "--output", str(review / "corrected.json"), "--thread", str(review / "thread.json"),
                                 "--resume", session, "-"),
                                cwd=self.worktree, env=environment, input="Return corrected JSON.", text=True,
                                capture_output=True, timeout=60)
        self.assertEqual(second.returncode, 0, second.stderr)
        self.assertEqual(json.loads((review / "corrected.json").read_text())["decision"], "completed")
        calls = self.calls()
        self.assertEqual([call["stdin"].split()[0] for call in calls], ["Review", "/goal", "Return"])
        review_argv, clear_argv, correction_argv = (call["argv"] for call in calls)
        self.assertEqual(review_argv[review_argv.index("--tools") + 1], "Bash,Read,Glob,Grep")
        self.assertEqual(review_argv[review_argv.index("--permission-mode") + 1], "default")
        self.assertEqual(correction_argv[correction_argv.index("--tools") + 1], "")
        self.assertNotIn("--allowedTools", correction_argv)
        self.assertEqual(correction_argv[correction_argv.index("--resume") + 1], session)
        settings = json.loads(Path(review_argv[review_argv.index("--settings") + 1]).read_text())
        self.assertEqual(settings["sandbox"]["filesystem"]["denyWrite"], [str(self.worktree)])
        recorded = usage.collect(review)
        self.assertEqual(recorded["status"], "recorded")
        self.assertAlmostEqual(recorded["estimated_usd"], 0.8)
        self.assertEqual(recorded["models"][0]["requests"], 1)

    def test_one_markdown_fence_around_terminal_json_is_unwrapped(self):
        fenced = "```json\n" + COMPLETED + "\n```"
        claude = fake_claude(self.root, result_event(fenced))
        review = self.attempt / "fenced"
        review.mkdir()
        run = subprocess.run((sys.executable, str(WRAPPER), "exec", "--model", "claude-opus-5", "--effort", "medium",
                              "--mode", "read-only", "--output", str(review / "result.json"),
                              "--thread", str(review / "thread.json"), "-"),
                             cwd=self.worktree, env=self.environment(claude), input="Review this tree.",
                             text=True, capture_output=True, timeout=60)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(json.loads((review / "result.json").read_text())["decision"], "completed")

    def test_sandbox_verification_trusts_the_tool_result_not_the_reply(self):
        tool = ("emit(type='assistant', message={'id': 'm', 'model': model, 'content': [{'type': 'tool_use', "
                "'id': 'bash-1', 'name': 'Bash', 'input': {'command': 'python3 -c probe'}}]})\n")
        verified = tool + ("emit(type='user', message={'role': 'user', 'content': [{'type': 'tool_result', "
                           "'tool_use_id': 'bash-1', 'content': 'vizier-sandbox-ok'}]})\n") + result_event("vizier-sandbox-ok")
        claimed = result_event("vizier-sandbox-ok")
        for scenario, expected in ((verified, 0), (claimed, 1)):
            claude = fake_claude(self.root, scenario)
            process = subprocess.run((sys.executable, str(WRAPPER), "verify-sandbox", "--state-dir",
                                      str(self.root / "verify")), env=self.environment(claude), text=True,
                                     capture_output=True, timeout=60)
            self.assertEqual(process.returncode, expected, process.stdout + process.stderr)
            report = json.loads(process.stdout)
            self.assertEqual(set(report["modes"]), {"workspace-write", "read-only"})
            self.assertEqual(report["passed"], expected == 0)
        modes = [call["argv"][call["argv"].index("--permission-mode") + 1] for call in self.calls()[-2:]]
        self.assertEqual(modes, ["acceptEdits", "default"])

    def test_an_integrator_may_also_write_its_shared_git_directory(self):
        claude = fake_claude(self.root, result_event(COMPLETED))
        common = self.root / "repo.git"
        common.mkdir()
        run = self.attempt / "integrate"
        run.mkdir()
        arguments = (sys.executable, str(WRAPPER), "exec", "--model", "claude-opus-5", "--effort", "xhigh",
                     "--mode", "workspace-write", "--output", str(run / "report.json"),
                     "--thread", str(run / "thread.json"), "--writable", str(common), "-")
        process = subprocess.run(arguments, cwd=self.worktree, env=self.environment(claude), input="Integrate.",
                                 text=True, capture_output=True, timeout=60)
        self.assertEqual(process.returncode, 0, process.stderr)
        settings = json.loads((run / "claude-settings.json").read_text())
        self.assertIn(str(common), settings["sandbox"]["filesystem"]["allowWrite"])
        self.assertIn(str(self.worktree), settings["sandbox"]["filesystem"]["allowWrite"])
        read_only = [argument if argument != "workspace-write" else "read-only" for argument in arguments]
        process = subprocess.run(read_only, cwd=self.worktree, env=self.environment(claude), input="x",
                                 text=True, capture_output=True, timeout=60)
        self.assertEqual(process.returncode, 2)

    def test_a_trusted_integrator_runs_unsandboxed_with_its_bounded_environment(self):
        claude = fake_claude(self.root, result_event(COMPLETED))
        run = self.attempt / "trusted"
        run.mkdir()
        arguments = (sys.executable, str(WRAPPER), "exec", "--model", "claude-opus-5", "--effort", "high",
                     "--mode", "trusted", "--output", str(run / "report.json"),
                     "--thread", str(run / "thread.json"), "-")
        environment = {**self.environment(claude), "SSH_AUTH_SOCK": "/agent.sock", "ANTHROPIC_API_KEY": "secret"}
        process = subprocess.run(arguments, cwd=self.worktree, env=environment, input="Integrate.",
                                 text=True, capture_output=True, timeout=60)
        self.assertEqual(process.returncode, 0, process.stderr)
        call = json.loads((self.root / "claude-calls.jsonl").read_text().splitlines()[-1])
        self.assertIn("--dangerously-skip-permissions", call["argv"])
        self.assertEqual(call["argv"][call["argv"].index("--permission-mode") + 1], "bypassPermissions")
        for flag in ("--restricted", "--settings"):
            self.assertNotIn(flag, call["argv"])
        self.assertFalse((run / "claude-settings.json").exists())
        # The worker's bounded environment reaches the model; billing keys never do.
        self.assertEqual(call["env"]["SSH_AUTH_SOCK"], "/agent.sock")
        self.assertIsNone(call["env"]["ANTHROPIC_API_KEY"])

    def test_resume_requires_the_recorded_session(self):
        claude = fake_claude(self.root, result_event(COMPLETED))
        (self.attempt / "thread.json").write_text(json.dumps({"thread_id": "other", "backend": "claude"}))
        process = subprocess.run((sys.executable, str(WRAPPER), "exec", "--model", "claude-opus-5",
                                  "--mode", "read-only", "--output", str(self.attempt / "r.json"),
                                  "--thread", str(self.attempt / "thread.json"), "--resume",
                                  "00000000-0000-4000-8000-000000000001", "-"),
                                 cwd=self.worktree, env=self.environment(claude), input="x", text=True,
                                 capture_output=True, timeout=60)
        self.assertEqual(process.returncode, 2)
        self.assertFalse((self.root / "claude-calls.jsonl").exists())


if __name__ == "__main__":
    unittest.main()
