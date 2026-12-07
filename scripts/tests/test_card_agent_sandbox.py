from __future__ import annotations

import importlib.util
from pathlib import Path
from shutil import which
import subprocess
import sys
import tempfile
import tomllib
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_sandbox as sandbox
from card_agent_process import OperationalFailure, OPERATIONAL_EXIT


def distribution_tools(command, **kwargs):
    """Pretend only the already mocked probe's bwrap is installed."""
    return "/usr/bin/bwrap" if command == "bwrap" else which(command, **kwargs)


class SandboxTests(unittest.TestCase):
    def test_environment_contains_only_explicit_absolute_tool_path(self):
        config = tomllib.loads(sandbox.environment_config())["shell_environment_policy"]["set"]
        self.assertEqual(set(config), {"PATH"})
        paths = config["PATH"].split(":")
        self.assertIn("/usr/bin", paths)
        self.assertTrue(all(Path(path).is_absolute() for path in paths))
        self.assertEqual(len(paths), len(set(paths)))

    def test_a_user_local_socat_reaches_the_claude_sandbox_path(self):
        with tempfile.TemporaryDirectory() as directory:
            socat = Path(directory) / "socat"
            socat.write_text("#!/bin/sh\n")
            socat.chmod(0o700)
            with mock.patch.dict("os.environ", {"PATH": f"{directory}:/usr/bin:/bin"}):
                self.assertIn(str(socat.parent), sandbox.tool_path().split(":"))

    def test_the_interpreters_directory_never_hides_a_pinned_tool(self):
        """ralph's /usr/bin held python3 and node 22; the pinned node 26 came after it on every agent's PATH."""
        with tempfile.TemporaryDirectory() as directory:
            system, pinned = Path(directory) / "system", Path(directory) / "pinned"
            for folder in (system, pinned):
                folder.mkdir()
                (folder / "node").write_text("#!/bin/sh\n")
                (folder / "node").chmod(0o700)
            with mock.patch.object(sandbox.sys, "executable", str(system / "python3")), \
                    mock.patch.dict("os.environ", {"PATH": f"{pinned}:{system}"}):
                paths = sandbox.tool_path().split(":")
                self.assertLess(paths.index(str(pinned)), paths.index(str(system)))
            (pinned / "node").unlink()  # nothing to hide: the interpreter's directory leads as before
            with mock.patch.object(sandbox.sys, "executable", str(system / "python3")), \
                    mock.patch.dict("os.environ", {"PATH": f"{pinned}:{system}"}):
                self.assertEqual(sandbox.tool_path().split(":")[0], str(system))

    @mock.patch.object(sandbox.shutil, "which", distribution_tools)
    def test_preflight_has_same_environment_and_never_calls_model(self):
        with mock.patch.object(sandbox, "bounded_run", return_value=subprocess.CompletedProcess([], 0, 'vizier-sandbox-ok\n', '')) as run:
            sandbox.require_sandbox(SCRIPTS, "read-only")
        command = run.call_args.args[0]
        self.assertEqual(command[:2], ("codex", "sandbox"))
        self.assertIn(":read-only", command)
        self.assertIn("shell_environment_policy.inherit=none", command)
        self.assertIn(sandbox.environment_config(), command)
        self.assertIn('sandbox_mode="read-only"', command)
        self.assertNotIn("exec", command)
        self.assertEqual(run.call_args.kwargs["timeout"], 20)

    @mock.patch.object(sandbox.shutil, "which", distribution_tools)
    def test_failed_probe_is_operational_not_a_card_failure(self):
        with mock.patch.object(sandbox, "bounded_run", return_value=subprocess.CompletedProcess([], 1, '', 'bwrap: loopback: Failed RTM_NEWADDR')):
            with self.assertRaises(OperationalFailure) as failure:
                sandbox.require_sandbox(SCRIPTS)
        self.assertEqual(failure.exception.returncode, OPERATIONAL_EXIT)
        self.assertIn("RTM_NEWADDR", str(failure.exception))

    @mock.patch.object(sandbox.shutil, "which", distribution_tools)
    def test_build_probe_writes_and_locks_inside_workspace(self):
        with mock.patch.object(sandbox, "bounded_run", return_value=subprocess.CompletedProcess([], 0, 'vizier-sandbox-ok\n', '')) as run:
            receipt = sandbox.require_sandbox(SCRIPTS, check_target=True)
        program = run.call_args.args[0][-1]
        self.assertIn("Path.cwd()/'target'", program)
        self.assertIn("tempfile.TemporaryFile(dir=target)", program)
        self.assertIn("fcntl.flock", program)
        self.assertIn("target.resolve()==target", program)
        self.assertTrue(receipt["build_target_checked"])

    def test_readonly_probe_cannot_request_build_writes(self):
        with self.assertRaises(OperationalFailure):
            sandbox.require_sandbox(SCRIPTS, "read-only", check_target=True)

    @mock.patch.object(sandbox.shutil, "which", distribution_tools)
    def test_missing_probe_receipt_fails_closed(self):
        with mock.patch.object(sandbox, "bounded_run", return_value=subprocess.CompletedProcess([], 0, '', '')):
            with self.assertRaises(OperationalFailure):
                sandbox.require_sandbox(SCRIPTS)

    def test_linux_requires_profiled_distribution_bwrap(self):
        with mock.patch.object(sandbox.sys, "platform", "linux"), mock.patch.object(sandbox.shutil, "which", return_value="/vendor/bwrap"), mock.patch.object(sandbox, "bounded_run") as run:
            with self.assertRaisesRegex(OperationalFailure, "distribution"):
                sandbox.require_sandbox(SCRIPTS)
            run.assert_not_called()

    def test_no_unsandboxed_preflight(self):
        with self.assertRaises(OperationalFailure):
            sandbox.require_sandbox(SCRIPTS, "danger-full-access")

    def test_worker_pauses_before_claim_on_infrastructure_failure(self):
        spec = importlib.util.spec_from_file_location("sandbox_test_worker", SCRIPTS / "card-agent-worker.py")
        worker = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(worker)
        with tempfile.TemporaryDirectory() as directory:
            argv = ["worker", directory + "/queue.sqlite", "--worker", "test", "--state-dir", directory]
            with mock.patch.object(sys, "argv", argv), mock.patch.object(worker, "require_capacity"), mock.patch.object(worker, "require_sandbox", side_effect=OperationalFailure("sandbox", (), "probe failed")), mock.patch.object(worker.store, "set_leasing_paused") as pause, mock.patch.object(worker.subprocess, "run") as run:
                with self.assertRaises(OperationalFailure):
                    worker.main()
            pause.assert_called_once()
            self.assertTrue(pause.call_args.args[1])
            run.assert_not_called()


    def test_gateway_backend_takes_the_codex_probe_not_the_claude_one(self):
        """The gateway changes the provider, not the sandbox shape."""
        import card_agent_profiles as profiles
        self.assertEqual(set(sandbox.profiles.BACKENDS), set(profiles.BACKENDS))
        for backend in ("openrouter", "codex"):
            with self.subTest(backend=backend), mock.patch.object(
                    sandbox, "bounded_run") as run, mock.patch.object(
                    sandbox, "tool_path", return_value="/usr/bin"), mock.patch.object(
                    sandbox.sys, "platform", "darwin"):
                run.return_value = mock.Mock(returncode=0, stdout="vizier-sandbox-ok", stderr="")
                result = sandbox.require_sandbox(Path("/tmp"), "read-only", backend=backend)
                self.assertEqual(result["status"], "passed")
                self.assertNotIn("runtime", result)
        with self.assertRaisesRegex(OperationalFailure, "unknown sandbox backend"):
            sandbox.require_sandbox(Path("/tmp"), "read-only", backend="not-a-backend")


if __name__ == "__main__":
    unittest.main()
