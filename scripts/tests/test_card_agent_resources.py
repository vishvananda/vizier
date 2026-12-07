from __future__ import annotations

import importlib.util
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock


SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_resources as resources
from card_agent_process import OperationalFailure, bounded_run, journal_groups, observe_groups


class CardAgentResourceTests(unittest.TestCase):
    def test_checks_do_not_inherit_live_queue_authority(self) -> None:
        with mock.patch.dict(os.environ, VIZIER_CARD_QUEUE_AUTHORITY="live-canary",
                             VIZIER_CARD_CACHE_ROOTS="/live/validator-slots"):
            environment = resources.verification_environment(Path("job.json"))
            self.assertNotIn("VIZIER_CARD_QUEUE_AUTHORITY", environment)
            self.assertNotIn("VIZIER_CARD_CACHE_ROOTS", environment)
            self.assertEqual(os.environ["VIZIER_CARD_QUEUE_AUTHORITY"], "live-canary")
            self.assertEqual(environment["VIZIER_CARD_AGENT_EXECUTOR"], "1")
            self.assertEqual(environment["VIZIER_CARD_AGENT_JOB"], str(Path("job.json").resolve()))

    def test_verification_strips_only_epoch_cache_and_preserves_allocated_cargo_target(self) -> None:
        inherited = {"VIZIER_CARD_AGENT_EPOCH_TARGET_DIR": "/coordinator/epoch-cache",
                     "CARGO_TARGET_DIR": "/validator/slot-02/target", "VIZIER_CARD_BUILD_JOBS": "2"}
        with mock.patch.dict(os.environ, inherited):
            environment = resources.verification_environment()
            self.assertNotIn("VIZIER_CARD_AGENT_EPOCH_TARGET_DIR", environment)
            self.assertEqual(environment["CARGO_TARGET_DIR"], inherited["CARGO_TARGET_DIR"])
            self.assertEqual(environment["CARGO_BUILD_JOBS"], "2")
            self.assertEqual(resources.check_environment(Path("."), environment)["CARGO_TARGET_DIR"], inherited["CARGO_TARGET_DIR"])
            self.assertEqual(os.environ["VIZIER_CARD_AGENT_EPOCH_TARGET_DIR"], inherited["VIZIER_CARD_AGENT_EPOCH_TARGET_DIR"])

    def test_verification_capacity_does_not_inspect_outer_epoch_filesystem(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            slot, shared = root / "slot", root / "shared"
            slot.mkdir()
            shared.mkdir()
            inherited = {"VIZIER_CARD_AGENT_EPOCH_TARGET_DIR": str(shared), "CARGO_TARGET_DIR": str(slot / "target")}
            def device(path, *args, **kwargs):
                return mock.Mock(st_dev=2 if path.is_relative_to(shared) else 1)
            with mock.patch.dict(os.environ, inherited), mock.patch.object(Path, "stat", autospec=True, side_effect=device), \
                    mock.patch.object(resources.shutil, "disk_usage", return_value=mock.Mock(free=64 * resources.GIB)):
                self.assertEqual(len(resources.require_capacity(slot, slot / "missing")), 2)
                environment = resources.verification_environment()
                with mock.patch.dict(os.environ, environment, clear=True):
                    self.assertEqual(len(resources.require_capacity(slot, slot / "missing")), 1)
                    # An explicitly allocated Cargo cache on another filesystem
                    # still counts; only the coordinator's epoch setting is gone.
                    os.environ["CARGO_TARGET_DIR"] = str(shared)
                    self.assertEqual(len(resources.require_capacity(slot)), 2)

    def test_outer_epoch_links_cache_but_verified_fixture_tree_does_not(self) -> None:
        from test_card_agent_epoch_build import builder, create_repo, output
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            outer, _ = create_repo(root / "outer")
            fixture, _ = create_repo(root / "fixture")
            cache = root / "epoch-cache"
            with mock.patch.dict(os.environ, VIZIER_CARD_AGENT_EPOCH_TARGET_DIR=str(cache)):
                environment = resources.verification_environment()
                builder.link_build_cache(outer)
                self.assertEqual((outer / "target").resolve(), cache)
                self.assertEqual(output(("git", "status", "--porcelain"), outer), "?? target")
                with mock.patch.dict(os.environ, environment, clear=True):
                    builder.link_build_cache(fixture)
                    self.assertFalse((fixture / "target").is_symlink())
                    self.assertEqual(output(("git", "status", "--porcelain"), fixture), "")
                self.assertEqual(os.environ["VIZIER_CARD_AGENT_EPOCH_TARGET_DIR"], str(cache))
                self.assertTrue((outer / "target").is_symlink())

    def test_deadline_kills_descendant_even_when_it_ignores_term(self) -> None:
        child = "import signal,time; signal.signal(signal.SIGTERM, signal.SIG_IGN); time.sleep(60)"
        parent = (
            "import subprocess,sys,time; "
            f"p=subprocess.Popen([sys.executable,'-c',{child!r}]); "
            "print(p.pid,flush=True); time.sleep(60)"
        )
        with self.assertRaises(OperationalFailure) as raised:
            bounded_run((sys.executable, "-c", parent), timeout=1, text=True, stdout=subprocess.PIPE)
        self.assertEqual(raised.exception.kind, "timeout")
        self.assertEqual(raised.exception.returncode, 75)
        self.assert_process_stopped(int(raised.exception.stdout.strip()))

    def test_supervisor_deadline_reaches_nested_check_groups(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            pid_file = Path(directory) / "pid"
            inner = (
                "import os,signal,time; from pathlib import Path; "
                "signal.signal(signal.SIGTERM, signal.SIG_IGN); "
                f"Path({str(pid_file)!r}).write_text(str(os.getpid())); time.sleep(60)"
            )
            parent = (
                "import sys; from card_agent_process import bounded_run; "
                f"bounded_run((sys.executable,'-c',{inner!r}), timeout=60)"
            )
            began = time.monotonic()
            events = []
            with observe_groups() as observations, journal_groups(events.append), self.assertRaises(OperationalFailure):
                bounded_run(
                    (sys.executable, "-c", parent), timeout=2,
                    env={**os.environ, "PYTHONPATH": str(SCRIPTS)},
                    stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                )
            self.assertLess(time.monotonic() - began, 12,
                            'nested cancellation must not wait for the 60-second child sleep')
            self.assertTrue(pid_file.is_file(), "nested child must have started before the deadline")
            self.assert_process_stopped(int(pid_file.read_text()))
            nested = int(pid_file.read_text())
            self.assertTrue(any(item['pgid'] == nested and item['stopped'] for item in observations))
            self.assertTrue(all(item['stopped'] for item in observations))
            self.assertEqual([event['kind'] for event in events if event['pgid'] == nested],
                             ['started', 'finished'])

    def assert_process_stopped(self, pid: int) -> None:
        # A reparented zombie may await init's reap on Linux; it cannot run or
        # hold a descriptor and must not be confused with a surviving worker.
        for _ in range(20):
            result = subprocess.run(("ps", "-o", "stat=", "-p", str(pid)), text=True, stdout=subprocess.PIPE)
            if not result.stdout.strip() or result.stdout.lstrip().startswith("Z"):
                return
            time.sleep(0.05)
        self.fail(f"descendant {pid} survived process-group termination")

    def test_regular_command_failure_is_not_an_operational_failure(self) -> None:
        command = (sys.executable, "-c", "raise SystemExit(1)")
        self.assertEqual(bounded_run(command).returncode, 1)
        with self.assertRaises(subprocess.CalledProcessError) as raised:
            bounded_run(command, check=True)
        self.assertNotIsInstance(raised.exception, OperationalFailure)
        with self.assertRaises(OperationalFailure):
            bounded_run((sys.executable, "-c", "raise SystemExit(75)"))

    def test_capacity_checks_destination_without_creating_it(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            destination = root / "missing" / "slot"
            with mock.patch.object(resources.shutil, "disk_usage", return_value=mock.Mock(free=9 * resources.GIB)):
                with self.assertRaisesRegex(OperationalFailure, "10 GiB required"):
                    resources.require_capacity(destination, startup=True)
                self.assertEqual(len(resources.require_capacity(root, destination)), 1)
            with mock.patch.object(resources.shutil, "disk_usage", return_value=mock.Mock(free=16 * resources.GIB)):
                self.assertEqual(len(resources.require_capacity(destination, startup=True)), 1)
            with mock.patch.object(resources.shutil, "disk_usage", return_value=mock.Mock(free=7 * resources.GIB)):
                with self.assertRaisesRegex(OperationalFailure, "8 GiB required"):
                    resources.require_capacity(destination)
            self.assertFalse(destination.parent.exists())

    def test_low_disk_rejects_workers_before_any_claim(self) -> None:
        for script, options in (
            ("card-agent-worker.py", ["--worker", "editor"]),
            ("card-agent-validation-worker.py", ["--worker", "validator", "--slot", "slot"]),
            ("card-agent-refresh.py", ["--worker", "refresh"]),
        ):
            with self.subTest(script=script), tempfile.TemporaryDirectory() as directory:
                spec = importlib.util.spec_from_file_location("resource_test_worker", SCRIPTS / script)
                module = importlib.util.module_from_spec(spec)
                sys.modules[spec.name] = module
                spec.loader.exec_module(module)
                root = Path(directory)
                command = [script, str(root / "queue.sqlite"), "--state-dir", str(root / "state"), *options]
                if script == "card-agent-refresh.py":
                    command.insert(1, "work-once")
                else:
                    command.append("--once")
                with mock.patch.object(sys, "argv", command), mock.patch.object(
                    resources.shutil, "disk_usage", return_value=mock.Mock(free=0)
                ), mock.patch.object(module.subprocess, "run") as execute:
                    with self.assertRaises(OperationalFailure):
                        module.main()
                execute.assert_not_called()
                self.assertFalse((root / "state").exists())
                self.assertFalse((root / "queue.sqlite").exists())

    def test_cargo_limits_override_unbounded_environment(self) -> None:
        environment = resources.build_environment({"CARGO_BUILD_JOBS": "64", "CARGO_INCREMENTAL": "1"})
        self.assertEqual(environment["CARGO_BUILD_JOBS"], "4")
        self.assertEqual(environment["CARGO_INCREMENTAL"], "0")
        self.assertEqual(resources.build_environment({"VIZIER_CARD_BUILD_JOBS": "2"})["CARGO_BUILD_JOBS"], "2")
        with self.assertRaises(ValueError):
            resources.build_environment({"VIZIER_CARD_BUILD_JOBS": "32"})

    def test_shared_check_lock_has_bounded_wait_and_releases(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            lock = Path(directory) / "check.lock"
            command = (
                sys.executable, "-c",
                "import sys; from pathlib import Path; from card_agent_resources import exclusive_check_lock; "
                "from card_agent_process import OperationalFailure\n"
                "try:\n with exclusive_check_lock(Path(sys.argv[1])): print('acquired')\n"
                "except OperationalFailure: raise SystemExit(75)",
                str(lock),
            )
            environment = {**os.environ, "PYTHONPATH": str(SCRIPTS), "VIZIER_CARD_STAGE_SECONDS": "1"}
            with resources.exclusive_check_lock(lock):
                with self.assertRaises(OperationalFailure):
                    bounded_run(command, env=environment, timeout=5)
            result = bounded_run(command, env=environment, timeout=5, text=True, stdout=subprocess.PIPE)
            self.assertIn("acquired", result.stdout)


if __name__ == "__main__":
    unittest.main()
