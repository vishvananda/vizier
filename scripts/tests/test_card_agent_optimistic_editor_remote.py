"""The editor-host service: one editor placed on this host, run here and judged on the staging host."""

from contextlib import closing
import dataclasses
import hashlib
import importlib.util
import json
from pathlib import Path
import shlex
import subprocess
import sys
import unittest
from unittest.mock import patch

import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_optimistic_remote_editor as remote
import card_agent_profiles as profiles
from card_agent_paths import ROOT
from card_agent_profiles import lane_receipt
from card_agent_fixtures import OPTIMISTIC_RESOURCES as fixtures

spec = importlib.util.spec_from_file_location("editor_host", ROOT / "scripts" / "card-agent-optimistic-editor-remote.py")
service = importlib.util.module_from_spec(spec)
spec.loader.exec_module(service)


def local_ssh(host, argv, *, input=None, text=True, timeout=300, check=True):
    """The staging host's side, run here: the test's staging host is this machine, with this interpreter."""
    argv = [sys.executable if item == "python3" else item for item in argv]
    return subprocess.run(["sh", "-c", shlex.join(argv)], input=input, text=text, capture_output=True,
                          timeout=timeout, check=check)


class TranslationTests(unittest.TestCase):
    def test_only_paths_under_the_local_attempt_move(self):
        value = {"bundle": "/local/a/attempt/jobs/j/candidate.bundle", "other": "/local/a/attempt-2/x",
                 "same": "/local/a/attempt", "list": ["/local/a/attempt/draft.json", 3], "n": None}
        self.assertEqual(service.translate(value, "/local/a/attempt", "/staging/w/t/attempt"), {
            "bundle": "/staging/w/t/attempt/jobs/j/candidate.bundle", "other": "/local/a/attempt-2/x",
            "same": "/staging/w/t/attempt", "list": ["/staging/w/t/attempt/draft.json", 3], "n": None})


class EditorHostTests(unittest.TestCase):
    git = fixtures.OptimisticResourceTests.git
    job = fixtures.OptimisticResourceTests.job
    active = fixtures.OptimisticResourceTests.active

    def setUp(self):
        fixtures.OptimisticResourceTests.setUp(self)
        hold = patch.object(execution.backend, "capacity_hold", return_value=None)
        hold.start()
        self.addCleanup(hold.stop)
        real = profiles.resolve
        placed = patch.object(profiles, "resolve",
                              lambda name="luna-edit", **kw: dataclasses.replace(real(name, **kw), placement="alpha"))
        placed.start()
        self.addCleanup(placed.stop)
        self.workers = (self.root / "staging-state" / "driver" / "workers").resolve()
        self.local = (self.root / "alpha-state" / "editors").resolve()

    def fake_runner(self, prepared):
        """What the runner leaves in the local attempt: a candidate whose bundle names its local path."""
        def run(argv, **options):
            directory = Path(argv[argv.index("--state-dir") + 1])
            output = directory / "jobs" / self.identity
            output.mkdir(parents=True)
            self.git("checkout", "--detach", self.base)
            (self.repo / self.path).write_text("edited on alpha\n")
            self.git("add", ".")
            self.git("commit", "-qm", "candidate")
            bundle = output / "candidate.bundle"
            self.git("bundle", "create", str(bundle), "HEAD", "^" + self.base)
            job = self.jobs[0]
            candidate = {"contract": "card-edit-candidate-v1", "schema_version": 1, "job_id": job["job_id"],
                         "base_commit": self.base, "commit": self.git("rev-parse", "HEAD"),
                         "tree": self.git("rev-parse", "HEAD^{tree}"), "bundle": str(bundle),
                         "bundle_sha256": hashlib.sha256(bundle.read_bytes()).hexdigest(),
                         "changed_paths": [self.path], "claims": job["claims"], "verification": "unverified",
                         "executor_provenance": {}, "execution": lane_receipt("luna-edit")}
            (output / "candidate.json").write_text(json.dumps(candidate))
            (output / "state.json").write_text(json.dumps({"stage": "completed", "worktree": str(output / "worktree")}))
            (output / "worktree").mkdir()
            (output / "worktree" / "big").write_text("never copied back")
        return run

    def test_an_editor_runs_here_and_its_attempt_is_judged_at_the_staging_path(self):
        prepared = remote.prepare(self.db, self.identity, self.workers, "alpha")
        marker = self.local / prepared["token"]
        marker.mkdir(parents=True)
        (marker / "prepared.json").write_text(json.dumps(prepared))
        with patch.object(service, "ensure_base"), patch.object(service, "bounded_run", self.fake_runner(prepared)):
            transport = service.run_local(prepared, marker, host="staging", local_root=self.local)
        self.assertIsNone(transport["error"])
        self.assertTrue(transport["stopped_evidence"]["stopped"])
        transport["stopped_evidence"] = {**transport["stopped_evidence"], "executor": "a" * 40}
        (marker / "transport.json").write_text(json.dumps(transport))
        with patch.object(service, "ssh_command", local_ssh), \
                patch.object(service.remote_host, "sync_capacity_holds", return_value={}):
            delivered = service.send(prepared, marker, host="staging", executor=ROOT, database=self.db,
                                     local_root=self.local)
        self.assertEqual((delivered["result"], delivered["resource"]), ({"status": "candidate"}, "released"))
        staged = Path(prepared["attempt"]) / "jobs" / self.identity
        with closing(staging.connect(self.db)) as db:
            candidate = json.loads(db.execute("SELECT candidate FROM packets WHERE id=?",
                                              (self.identity,)).fetchone()[0])
        # Every recorded path names the staging host's copy, which exists; the worktree stayed here.
        self.assertEqual(candidate["bundle"], str(staged / "candidate.bundle"))
        self.assertTrue(Path(candidate["bundle"]).is_file())
        self.assertEqual(json.loads((staged / "state.json").read_text())["worktree"], str(staged / "worktree"))
        self.assertFalse((staged / "worktree").exists())
        self.assertEqual(self.active(), [])
        self.assertTrue((marker / "delivered.json").is_file())


if __name__ == "__main__":
    unittest.main()
