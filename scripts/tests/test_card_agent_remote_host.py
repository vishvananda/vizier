"""A worker host keeps its capacity holds and a running job's state in step with the staging host (2026-09-30)."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

import card_agent_backend as backend
import card_agent_remote_host as remote_host
from card_agent_paths import ROOT


class HostTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.here, self.staging = self.root / "alpha-hold.json", self.root / "ralph-hold.json"
        environment = patch.dict(os.environ, {"VIZIER_OPENAI_CAPACITY_HOLD": str(self.here)})
        environment.start()
        self.addCleanup(environment.stop)

    def staging_ssh(self, host, argv, *, input=None, text=True, timeout=120):
        """The staging host's side, run here with its own hold file."""
        argv = [sys.executable if item == "python3" else item for item in argv]
        return subprocess.run(["sh", "-c", " ".join(__import__("shlex").quote(item) for item in argv)],
                              input=input, text=text, capture_output=True, timeout=timeout, check=True,
                              env={**os.environ, "VIZIER_OPENAI_CAPACITY_HOLD": str(self.staging)})

    def hold(self, path, until, kind="usage-limit"):
        path.write_text(json.dumps({"until": until, "kind": kind, "channel": "openai", "message": "limit",
                                    "observed_at": time.time()}))

    def test_a_limit_met_on_either_host_holds_both_and_never_shortens(self):
        later = time.time() + 3600
        self.hold(self.here, later)
        with patch.object(remote_host, "ssh", self.staging_ssh):
            held = remote_host.sync_capacity_holds("ralph", ROOT, ["openai"])
        self.assertEqual(held["openai"]["until"], later)
        self.assertEqual(json.loads(self.staging.read_text())["until"], later)
        # The staging host's longer hold comes back; a shorter one never replaces it.
        longest = later + 86400
        self.hold(self.staging, longest)
        self.hold(self.here, later - 600)
        with patch.object(remote_host, "ssh", self.staging_ssh):
            remote_host.sync_capacity_holds("ralph", ROOT, ["openai"])
        self.assertEqual((json.loads(self.here.read_text())["until"], json.loads(self.staging.read_text())["until"]),
                         (longest, longest))

    def test_expired_or_throttling_holds_are_not_adopted(self):
        self.assertIsNone(backend.adopt_capacity_hold({"until": time.time() - 1, "kind": "usage-limit",
                                                       "channel": "openai"}, "openai"))
        self.assertIsNone(backend.adopt_capacity_hold({"until": time.time() + 60, "kind": "throttled",
                                                       "channel": "openai"}, "openai"))
        self.assertFalse(self.here.exists())

    def test_a_running_jobs_state_reaches_the_staging_path_translated(self):
        local = self.root / "alpha" / "attempt"
        state = local / "jobs" / "j" / "state.json"
        state.parent.mkdir(parents=True)
        state.write_text(json.dumps({"stage": "editing", "draft": str(local / "jobs/j/draft-checkpoint.json")}))
        target = self.root / "ralph" / "t" / "attempt"
        mirror = remote_host.StateMirror("ralph", state, target / "jobs/j/state.json",
                                         translate=(str(local), str(target)), interval=3600)
        with patch.object(remote_host, "ssh", self.staging_ssh):
            mirror.copy()
            copied = json.loads((target / "jobs/j/state.json").read_text())
            self.assertEqual(copied, {"stage": "editing", "draft": str(target / "jobs/j/draft-checkpoint.json")})
            (target / "jobs/j/state.json").write_text("{}")
            mirror.copy()   # unchanged here: not copied again
            self.assertEqual((target / "jobs/j/state.json").read_text(), "{}")

    def test_a_failed_command_keeps_the_end_of_the_remote_stderr(self):
        for stderr in (b"x" * 5000 + b"\nValueError: packet has no pending review\n",
                       "x" * 5000 + "\nValueError: packet has no pending review\n"):
            with self.subTest(kind=type(stderr).__name__):
                failed = subprocess.CompletedProcess(["ssh"], 2, stdout=stderr[:0], stderr=stderr)
                with patch.object(remote_host.subprocess, "run", return_value=failed):
                    with self.assertRaises(remote_host.RemoteCommandFailed) as caught:
                        remote_host.ssh("ralph", ["true"], text=isinstance(stderr, str))
                message = str(caught.exception)
                self.assertTrue(message.endswith("ValueError: packet has no pending review"))
                self.assertLess(len(message), remote_host.STDERR_TAIL + 200)
        failed = subprocess.CompletedProcess(["ssh"], 255, stdout="", stderr="")
        with patch.object(remote_host.subprocess, "run", return_value=failed):
            with self.assertRaisesRegex(subprocess.CalledProcessError, r"exit status 255\.$"):
                remote_host.ssh("ralph", ["true"])
            self.assertIs(remote_host.ssh("ralph", ["true"], check=False), failed)


if __name__ == "__main__":
    unittest.main()
