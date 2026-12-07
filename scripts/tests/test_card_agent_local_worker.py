import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
spec = importlib.util.spec_from_file_location("local_worker_test", SCRIPTS / "card-agent-local-worker.py")
worker = importlib.util.module_from_spec(spec)
spec.loader.exec_module(worker)


class LocalWorkerPreflightTests(unittest.TestCase):
    def test_scope_maintenance_uses_only_the_existing_single_job_worker(self):
        with tempfile.TemporaryDirectory() as directory:
            bridge = mock.Mock()
            envelope = {"job": {"job_id": "repair-scope-exact"}}
            bridge.request.side_effect = [{"workflow_commit": "a" * 40}, envelope]
            arguments = ["worker", "--checkout", "/remote", "--database", "/queue.sqlite",
                         "--artifacts", "/artifacts", "--state-dir", directory,
                         "--once", "--scope-proposal", "repair-scope-exact"]
            # Decision roles are placed on the local host, wherever this test runs.
            with mock.patch.dict("os.environ", {"VIZIER_CARD_AGENT_HOST": "local"}), \
                    mock.patch.object(sys, "argv", arguments), mock.patch.object(sys, "platform", "darwin"), \
                    mock.patch.object(worker, "require_capacity"), mock.patch.object(worker, "require_local_tools"), \
                    mock.patch.object(worker, "Bridge", return_value=bridge), \
                    mock.patch.object(worker.backend, "capacity_hold", return_value=None), \
                    mock.patch.object(worker.backend, "cli_version", return_value="codex 1.0.0"), \
                    mock.patch.object(worker.subprocess, "check_output", side_effect=["a" * 40, ""]), \
                    mock.patch.object(worker.subprocess, "run"), mock.patch.object(worker, "execute", return_value={}) as execute:
                worker.main()
            self.assertEqual(bridge.request.call_args_list, [mock.call("preflight"),
                             mock.call("claim", worker="astra-local-1", follow_canary=False,
                                       profiles=["astra-review", "astra-supervise",
                                                 "astra-implement", "astra-optimize"],
                                       scope_proposal="repair-scope-exact")])
            execute.assert_called_once_with(bridge, envelope, "astra-local-1", Path(directory))

    def test_daemon_without_cargo_fails_before_leasing(self):
        with mock.patch.object(worker.shutil, "which", side_effect=lambda tool: None if tool == "cargo" else f"/usr/bin/{tool}"):
            with self.assertRaisesRegex(ValueError, "PATH is missing: cargo"):
                worker.require_local_tools()

    def test_preflight_reports_resolved_tools_from_the_actual_environment(self):
        with mock.patch.object(worker.shutil, "which", side_effect=lambda tool: f"/installed/bin/{tool}"):
            self.assertEqual(worker.require_local_tools()["cargo"], "/installed/bin/cargo")

    def test_authorized_draft_reaches_runner_outside_child_environment(self):
        bridge = mock.Mock(ssh="test-host", checkout=Path("/test-checkout"))
        envelope = {"job": {"job_id": "fixture-job", "job_kind": "typed-foundation",
                            "base_ref": "a" * 40, "execution_profile": "astra-implement"},
                    "attempt_id": "retry-attempt", "draft_continuation": {"test": "trusted envelope"}}
        process = mock.Mock(returncode=0)
        process.poll.return_value = 0
        with tempfile.TemporaryDirectory() as directory, \
                mock.patch.object(worker.subprocess, "run"), \
                mock.patch.object(worker.subprocess, "Popen", return_value=process) as launch, \
                mock.patch.object(worker.draft, "validate_continuation") as validate:
            root = Path(directory)
            worker.execute(bridge, envelope, "mac-one", root)
            command = launch.call_args.args[0]
            self.assertIn("--resume-draft", command)
            self.assertEqual(command[command.index("--attempt-id") + 1], "retry-attempt")
            self.assertTrue((root / "retry-attempt/resume-draft.json").is_file())
            validate.assert_called_once_with(envelope["draft_continuation"], envelope["job"], "retry-attempt")
            environment = launch.call_args.kwargs["env"]
            self.assertNotIn("VIZIER_CARD_AGENT_DATABASE", environment)
            self.assertNotIn("SSH_AUTH_SOCK", environment)

    def test_failed_executor_uploads_checkpoint_before_failure_receipt(self):
        bridge = mock.Mock(ssh="test-host", checkout=Path("/test-checkout"))
        envelope = {"job": {"job_id": "fixture-job", "job_kind": "typed-foundation",
                            "base_ref": "a" * 40, "execution_profile": "astra-implement"},
                    "attempt_id": "failed-attempt"}
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            checkpoint = root / "failed-attempt/edit/jobs/fixture-job/draft-checkpoint.json"

            def failed_process(*_args, **_kwargs):
                checkpoint.parent.mkdir(parents=True)
                checkpoint.write_text("{}")
                process = mock.Mock(returncode=2)
                process.poll.return_value = 2
                return process

            with mock.patch.object(worker.subprocess, "run"), \
                    mock.patch.object(worker.subprocess, "Popen", side_effect=failed_process):
                with self.assertRaisesRegex(RuntimeError, "executor exited 2"):
                    worker.execute(bridge, envelope, "mac-one", root)
            bridge.upload.assert_called_once_with(checkpoint, job_id="fixture-job", attempt_id="failed-attempt",
                                                  worker="mac-one", authority=None)
            self.assertEqual(bridge.mock_calls[-1].args[0], "fail")

    def test_foundation_startup_failure_never_requests_continue_ack(self):
        from card_agent_foundation_intake_contract import CONTRACT
        bridge = mock.Mock(ssh="test-host", checkout=Path("/test-checkout"))
        envelope = {"job": {"job_id": "foundation-fixture", "job_kind": "supervisor", "contract": CONTRACT,
                           "base_ref": "a" * 40, "execution_profile": "astra-supervise"}, "attempt_id": "startup-attempt"}
        with tempfile.TemporaryDirectory() as directory, mock.patch.object(worker.subprocess, "run"), \
                mock.patch.object(worker.subprocess, "Popen", side_effect=PermissionError("sandbox startup denied")), \
                mock.patch.object(worker, "collect", return_value=None):
            with self.assertRaisesRegex(PermissionError, "sandbox startup denied"):
                worker.execute(bridge, envelope, "mac-one", Path(directory))
        self.assertEqual(bridge.request.call_args.args[0], "fail")
        self.assertNotIn("foundation_failure_ack", bridge.request.call_args.kwargs)

    def test_invalid_result_keeps_the_existing_failed_reply(self):
        from card_agent_review import digest
        bridge = mock.Mock(ssh="test-host", checkout=Path("/test-checkout"))
        bridge.request.return_value = {"status": "failed"}
        job = {"job_id": "review-fixture", "job_kind": "supervisor", "base_ref": "a" * 40,
               "execution_profile": "astra-supervise"}
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            def rejected(*args, **kwargs):
                outputs = root / "rejected-attempt/review"
                outputs.mkdir()
                (outputs / "failure.json").write_text(json.dumps({"contract": "card-review-failure-v1",
                    "kind": "invalid-result", "job_digest": digest(job), "reason": "invalid proof"}))
                process = mock.Mock(returncode=3)
                process.poll.return_value = 3
                return process
            with mock.patch.object(worker.subprocess, "run"), mock.patch.object(worker.subprocess, "Popen", side_effect=rejected), \
                    mock.patch.object(worker, "collect", return_value=None):
                outcome = worker.execute(bridge, {"job": job, "attempt_id": "rejected-attempt"}, "mac-one", root)
        self.assertEqual(outcome, {"status": "failed", "job_id": job["job_id"], "reason": "review output rejected: invalid proof"})
        self.assertNotIn("foundation_failure_ack", bridge.request.call_args.kwargs)


class ClaudeCapacityWaitTests(unittest.TestCase):
    def test_worker_waits_only_when_every_assigned_role_uses_claude(self):
        with tempfile.TemporaryDirectory() as directory:
            hold = Path(directory) / "hold.json"
            bindings = Path(directory) / "bindings.json"
            bindings.write_text(json.dumps({"contract": "card-agent-execution-bindings-v1", "bindings": {
                "astra-review": {"backend": "claude", "model": "claude-opus-5",
                    "reasoning_effort": "high", "placement": "local"}}}))
            sleeps = []
            environment = {"VIZIER_CARD_AGENT_BINDINGS": str(bindings),
                           "VIZIER_CLAUDE_CAPACITY_HOLD": str(hold),
                           "VIZIER_OPENAI_CAPACITY_HOLD": str(Path(directory) / "openai-hold.json")}
            with mock.patch.dict(worker.os.environ, environment):
                self.assertEqual(worker.runnable_profiles(["astra-review"], sleep=sleeps.append,
                                                          now=lambda: 100), ["astra-review"])
                hold.write_text(json.dumps({"until": 1000}))
                self.assertEqual(worker.runnable_profiles(["astra-review"], sleep=sleeps.append,
                                                          now=lambda: 100), [])
                self.assertEqual(worker.runnable_profiles(["astra-review"], sleep=sleeps.append,
                                                          now=lambda: 900), [])
                self.assertEqual(worker.runnable_profiles(["astra-review", "luna-edit"],
                                                          sleep=sleeps.append, now=lambda: 100), ["luna-edit"])
                self.assertEqual(worker.runnable_profiles(["astra-review"], sleep=sleeps.append,
                                                          now=lambda: 1001), ["astra-review"])
            self.assertEqual(sleeps, [300, 100])
