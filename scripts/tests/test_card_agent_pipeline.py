from contextlib import closing
import importlib.util
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock


SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
from card_agent_pool import process_pool, run_pool
from card_agent_process import OperationalFailure, bounded_run

spec = importlib.util.spec_from_file_location("test_pipeline", SCRIPTS / "card-agent-pipeline.py")
pipeline = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pipeline)


class CardAgentPipelineTests(unittest.TestCase):
    def test_validates_before_editor_exit_and_drains_final_candidate(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            # The editor cannot finish until its first candidate is validated.
            # The final candidate is published immediately before process exit.
            editor = """
import time
from pathlib import Path
Path('candidate-1').touch()
deadline = time.monotonic() + 10
while not Path('verified-1').exists():
    assert time.monotonic() < deadline, 'validation waited for editor drain'
    time.sleep(.01)
Path('candidate-2').touch()
"""
            validator = """
import time
from pathlib import Path
with Path('validator.lock').open('x'):
    candidates = list(Path('.').glob('candidate-*'))
    time.sleep(.05)
    for path in candidates:
        path.rename(str(path).replace('candidate-', 'verified-'))
Path('validator.lock').unlink()
"""
            def check(role, process):
                if process.poll() not in (None, 0):
                    raise subprocess.CalledProcessError(process.returncode, process.args)

            pipeline.drain((sys.executable, "-c", editor), (sys.executable, "-c", validator),
                           cwd=root, has_candidates=lambda: bool(list(root.glob("candidate-*"))),
                           check=check, poll_seconds=.01)
            self.assertEqual(sorted(path.name for path in root.iterdir()), ["verified-1", "verified-2"])

    def test_exit_four_requires_durable_failure_for_the_correct_pool(self):
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            with closing(sqlite3.connect(database)) as db:
                db.execute("CREATE TABLE jobs (kind TEXT, status TEXT)")
                db.execute("INSERT INTO jobs VALUES ('parsed-consumer', 'failed')")
                db.commit()
            process = mock.Mock(args=["worker"], poll=mock.Mock(return_value=4))
            pipeline.check_exit(database, "editor", process)
            with self.assertRaises(subprocess.CalledProcessError):
                pipeline.check_exit(database, "validator", process)
            process.poll.return_value = 75
            with self.assertRaises(OperationalFailure):
                pipeline.check_exit(database, "editor", process)
            process.poll.return_value = 0
            pipeline.check_exit(database, "validator", process)

    def test_cli_keeps_editor_and_validator_bounds_separate(self):
        with mock.patch.object(sys, "argv", ["pipeline", "queue.sqlite", "--state-dir", "state",
                                              "--slot-root", "slots", "--workers", "6", "--validators", "2"]), \
             mock.patch.object(pipeline, "drain") as drain:
            self.assertEqual(pipeline.main(), 0)
        editor, validator = drain.call_args.args
        self.assertEqual(editor[editor.index("--workers") + 1], "6")
        self.assertEqual(validator[validator.index("--workers") + 1], "2")
        self.assertIn("--split-consumers", editor)
        self.assertIn("--drain", validator)

    def test_mixed_cli_reserves_three_astra_slots_without_changing_validation_or_retry(self):
        import card_agent_prefill as prefill
        with tempfile.TemporaryDirectory() as directory:
            scope = Path(directory) / "prefill.json"
            scope.write_text(json.dumps({"jobs": {"foundation-one": "a" * 64}, "base_commit": "b" * 40}))
            for workers in (6, 9, 10, 12):
                argv = ["pipeline", "queue.sqlite", "--state-dir", "state", "--slot-root", "slots",
                        "--workers", str(workers), "--initial-prefill", str(scope)]
                with self.subTest(workers=workers), mock.patch.object(sys, "argv", argv), \
                        mock.patch.object(prefill, "observe", return_value=[]), mock.patch.object(pipeline, "drain") as drain:
                    if workers > 9:
                        with self.assertRaisesRegex(ValueError, "3 of the 12 model slots"):
                            pipeline.main()
                        drain.assert_not_called()
                        continue
                    self.assertEqual(pipeline.main(), 0)
                    editor, validator = drain.call_args.args
                    self.assertEqual(editor[editor.index("--workers") + 1], str(workers))
                    self.assertEqual(validator[validator.index("--workers") + 1], "2")
                    for command in (editor, validator):
                        self.assertEqual(command[command.index("--retry-failures") + 1], "1")

    def test_no_candidates_exits_without_starting_validator(self):
        pipeline.drain((sys.executable, "-c", "pass"), ("must-not-run",), cwd=SCRIPTS,
                       has_candidates=lambda: False, check=lambda *_: None, poll_seconds=.01)

    def test_validator_operational_failure_pauses_admission_instead_of_retrying(self):
        spec = importlib.util.spec_from_file_location("test_validation_worker", SCRIPTS / "card-agent-validation-worker.py")
        worker = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(worker)
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            commands = []

            def execute(command, **kwargs):
                commands.append(command)
                if "claim-validation" in command:
                    Path(command[command.index("--output") + 1]).write_text(json.dumps({"job": {"job_id": "a"}, "candidate": {}}))
                return subprocess.CompletedProcess(command, 0)

            with mock.patch.object(sys, "argv", ["validator", str(root / "queue.sqlite"), "--state-dir", str(root / "state"),
                                                  "--slot", str(root / "slot"), "--worker", "validator-01", "--drain"]), \
                 mock.patch.object(worker, "require_capacity"), mock.patch.object(worker, "LeaseHeartbeat"), \
                 mock.patch.object(worker.subprocess, "run", side_effect=execute), \
                 mock.patch.object(worker, "bounded_run", side_effect=OperationalFailure("timeout", (), "timed out")), \
                 mock.patch.object(worker.store, "set_leasing_paused") as pause:
                self.assertEqual(worker.main(), 75)
            pause.assert_called_once()
            self.assertTrue(pause.call_args.args[1])
            self.assertEqual(sum("claim-validation" in command for command in commands), 1)
            self.assertTrue(any("fail-validation" in command for command in commands))

    def test_pool_failure_interrupts_sibling_without_waiting_for_it(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            slow = "import os,time; from pathlib import Path; Path('pid').write_text(str(os.getpid())); time.sleep(60)"
            failure = "import time; from pathlib import Path\nwhile not Path('pid').exists(): time.sleep(.01)\nraise SystemExit(75)"
            self.assertEqual(run_pool([(sys.executable, "-c", slow), (sys.executable, "-c", failure)], cwd=root), 75)
            self.assert_stopped(int((root / "pid").read_text()))

    def test_exited_leader_stays_unreaped_until_its_descendant_stops(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            child = "import os,time; from pathlib import Path; Path('pid').write_text(str(os.getpid())); time.sleep(60)"
            parent = "import subprocess,sys,time; from pathlib import Path; " + \
                     f"subprocess.Popen([sys.executable, '-c', {child!r}]); " + \
                     "\nwhile not Path('pid').exists(): time.sleep(.01)\nraise SystemExit(75)"
            with process_pool(root) as start:
                process = start((sys.executable, "-c", parent))
                self.assertEqual(process.wait(timeout=5), 75)
                # WNOWAIT preserves the exited leader's PID/group identity, so
                # shutdown cannot accidentally target a recycled process group.
                retained = os.waitid(os.P_PID, process.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)
                self.assertEqual(retained.si_pid, process.pid)
                child_pid = int((root / "pid").read_text())
                self.assertEqual(os.getpgid(child_pid), process.pid)
            self.assert_stopped(child_pid)
            with self.assertRaises(ChildProcessError):
                os.waitid(os.P_PID, process.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)

    def test_deadline_stops_nested_pool_and_its_build_groups(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            child = "import os,time,signal; from pathlib import Path; signal.signal(signal.SIGTERM, signal.SIG_IGN); Path('pid').write_text(str(os.getpid())); time.sleep(60)"
            worker = "import sys; from card_agent_process import bounded_run; " + f"bounded_run((sys.executable, '-c', {child!r}), timeout=60)"
            launcher = "import sys; from card_agent_pool import run_pool; " + f"run_pool([(sys.executable, '-c', {worker!r})], cwd='.')"
            supervisor = "import sys; from card_agent_pool import run_pool; " + f"run_pool([(sys.executable, '-c', {launcher!r})], cwd='.')"
            with self.assertRaises(OperationalFailure):
                bounded_run((sys.executable, "-c", supervisor), cwd=root, timeout=2,
                            env={**os.environ, "PYTHONPATH": str(SCRIPTS)},
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            self.assertTrue((root / "pid").is_file())
            self.assert_stopped(int((root / "pid").read_text()))

    def assert_stopped(self, pid):
        for _ in range(20):
            status = subprocess.run(("ps", "-o", "stat=", "-p", str(pid)), text=True, stdout=subprocess.PIPE)
            if not status.stdout.strip() or status.stdout.lstrip().startswith("Z"):
                return
            time.sleep(.05)
        self.fail(f"process {pid} survived pool shutdown")


if __name__ == "__main__":
    unittest.main()
