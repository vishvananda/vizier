"""Packaging is unverified; independent checks must prove the submitted tree."""

from contextlib import closing, nullcontext, redirect_stdout
import io
import importlib.util
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

import test_card_agent_draft as fixtures
from test_card_agent_store import coordinator, store

runner = fixtures.runner
spec = importlib.util.spec_from_file_location("immutable_candidate_verifier", Path(runner.__file__).with_name("card-agent-verify.py"))
verifier = importlib.util.module_from_spec(spec)
spec.loader.exec_module(verifier)


class UnverifiedPackagingTests(unittest.TestCase):
    setUp = fixtures.DraftTests.setUp
    git = fixtures.DraftTests.git
    paths_for = fixtures.DraftTests.paths_for

    def package(self, name, *, record=False, after="", advisory=None):
        paths = self.paths_for(name)
        job = {**self.job, "execution": {}, "model": "test", "reasoning_effort": "test"}
        paths["job"].write_text(json.dumps(job))
        for relative in job["path_grant"]["required"]:
            (paths["worktree"] / relative).write_text("Unverified edited fixture\n")
        if advisory is not None:
            paths["runtime_tool_state"].write_text(json.dumps(advisory))
        result = {"contract": "card-edit-result-v1", "schema_version": 1, "job_id": job["job_id"],
                  "decision": "completed", "summary": "Offer edited fixtures", "reason": "",
                  "case_ids": sorted(job["evidence"]["set_cases"] + job["evidence"]["foundation_cases"]),
                  "test_filters": sorted(job["evidence"]["compiler_tests"] + job["evidence"]["runtime_tests"] + job["evidence"]["roundtrip_tests"]),
                  "changed_semantics": job["claims"]["semantic"], "changed_serialization": job["claims"]["serialized_boundaries"],
                  "remaining_clauses": [], "commit_message": "Offer unverified fixture"}
        agent = self.root / f"packager-{name}"
        agent.write_text("#!/usr/bin/env python3\nimport json,sys\nfrom pathlib import Path\n"
                         + (fixtures.exit_checks_passed(paths["runtime_tool_state"]) if record else "") + after
                         + f"Path(sys.argv[2]).write_text(json.dumps({result!r}))\n")
        agent.chmod(0o755)

        def audit(actual_paths, environment, command):
            self.assertEqual(command, "audit")
            with redirect_stdout(io.StringIO()):
                fixtures.card_tools.audit_job(actual_paths["worktree"], job, [])

        with mock.patch.object(runner, "ROOT", self.repo), \
                mock.patch.object(runner, "agent_environment", return_value=os.environ.copy()), \
                mock.patch.object(runner, "run_tools", side_effect=audit) as tools:
            try:
                return paths, job, runner.run_prepared_attempt(paths, job, agent, stream_log=False,
                                                               keep_worktree=False), tools
            except ValueError as error:
                return paths, job, error, tools

    def test_missing_forged_failed_or_stale_exit_checks_refuse_completed(self):
        forged = {"status": "passed", "current_tree": True}
        cases = {"missing": {}, "forged": {"advisory": {"last_check": forged, "last_gates": forged}},
                 "failed": {"advisory": {"last_check": {"status": "failed"}}},
                 "stale": {"record": True, "after": "Path(" + repr(self.job["path_grant"]["required"][0])
                           + ").write_text('edited after the passing gates\\n')\n"}}
        for name, options in cases.items():
            with self.subTest(case=name):
                paths, _, outcome, tools = self.package(f"refused-{name}", **options)
                self.assertIsInstance(outcome, ValueError)
                self.assertIn("exit criteria are unmet", str(outcome))
                self.assertIn("check-status=", str(outcome))
                tools.assert_not_called()
                self.assertFalse(paths["candidate"].exists())
                self.assertEqual(json.loads(paths["state"].read_text())["stage"], "exit-criteria-unmet")

    def test_a_current_pass_still_packages_only_an_unverified_candidate(self):
        paths, job, output, tools = self.package("packaged", record=True)
        self.assertNotIsInstance(output, ValueError, output)
        self.assertEqual([call.args[2] for call in tools.call_args_list], ["audit"])
        candidate = output["candidate"]
        self.assertEqual(candidate["verification"], "unverified")
        self.assertEqual(candidate["executor_provenance"], job["executor_provenance"])
        self.assertEqual(candidate["base_commit"], self.base)
        database = self.root / "queue-packaged.sqlite"
        with closing(store.connect(database)) as db, db:
            store.create_schema(db)
            db.execute("INSERT INTO waves(id,set_code,base_commit,green_base,created_at) VALUES('wave','DRK',?,1,?)", (self.base, store.now()))
            coordinator.insert_job(db, "wave", job)
            db.execute("UPDATE jobs SET status='leased',worker='packager'")
        coordinator.finish_job(database, job["job_id"], "packager", paths["result"], paths["candidate"])
        with closing(store.connect(database)) as db:
            row = db.execute("SELECT status,verification_json FROM jobs").fetchone()
            self.assertEqual(tuple(row), ("candidate-unverified", None))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM validations").fetchone()[0], 0)

    def test_opus_review_starts_from_the_complete_uncommitted_luna_patch(self):
        paths = self.paths_for("opus-seed")
        candidate_root = self.root / "luna-candidate"
        self.git("worktree", "add", "--quiet", "--detach", str(candidate_root), self.base)
        for relative in self.job["path_grant"]["required"]:
            (candidate_root / relative).write_text("Luna implementation\n")
        subprocess.run(("git", "add", "-A"), cwd=candidate_root, check=True)
        subprocess.run(("git", "commit", "-qm", "Implement packet"), cwd=candidate_root, check=True)
        commit = subprocess.check_output(("git", "rev-parse", "HEAD"), cwd=candidate_root,
                                         text=True).strip()
        tree = subprocess.check_output(("git", "rev-parse", "HEAD^{tree}"), cwd=candidate_root,
                                       text=True).strip()
        bundle = self.root / "luna.bundle"
        subprocess.run(("git", "bundle", "create", str(bundle), "HEAD", "^" + self.base),
                       cwd=candidate_root, check=True)
        changed = subprocess.check_output(("git", "diff", "--name-only", self.base, commit),
                                          cwd=self.repo, text=True).splitlines()
        candidate = {
            "contract": "card-edit-candidate-v1", "schema_version": 1,
            "job_id": self.job["job_id"], "base_commit": self.base,
            "commit": commit, "tree": tree, "bundle": str(bundle),
            "bundle_sha256": hashlib.sha256(bundle.read_bytes()).hexdigest(),
            "changed_paths": changed, "claims": self.job["claims"],
            "verification": "unverified", "executor_provenance": {}, "execution": {},
        }
        descriptor = self.root / "candidate.json"
        descriptor.write_text(json.dumps(candidate))
        review_job = {**self.job, "execution_profile": "opus-packet-review"}
        with mock.patch.object(runner, "ROOT", self.repo):
            self.assertFalse(runner.seed_candidate(paths, review_job, descriptor))  # no conflicts: gates can run
        self.assertEqual(subprocess.check_output(("git", "rev-parse", "HEAD"),
                         cwd=paths["worktree"], text=True).strip(), self.base)
        self.assertEqual(subprocess.check_output(("git", "diff", "--name-only"),
                         cwd=paths["worktree"], text=True).splitlines(), changed)
        for relative in self.job["path_grant"]["required"]:
            self.assertEqual((paths["worktree"] / relative).read_text(), "Luna implementation\n")
        self.assertIn("applied the editor's candidate", paths["prompt"].read_text())

    def test_the_reviewer_is_handed_the_seeded_candidates_gate_findings(self):
        """A review's first question is what gates says; the runner asks before the model is paid to."""
        paths = self.paths_for("seeded-gates")
        paths["runtime_tool_state"] = self.root / "absent-tool-state.json"
        finding = "paths exceed the job grant: policy/x.json"
        for code, output, expected in ((1, "noise\n" * 3000 + finding + "\n", "failed. Start from these findings"),
                                       (0, "gates passed\n", "It passed; that pass holds until you edit")):
            before = paths["prompt"].read_text()
            done = subprocess.CompletedProcess((), code, stdout=output)
            with mock.patch.object(runner.subprocess, "run", return_value=done) as run, \
                    mock.patch.object(runner, "write_state"):
                runner.report_seeded_gates(paths, {"PATH": "/usr/bin"})
            self.assertEqual(run.call_args.args[0][-1], "gates")
            self.assertEqual(run.call_args.kwargs["env"]["VIZIER_CARD_AGENT_EXECUTOR"], "1")
            added = paths["prompt"].read_text()[len(before):]
            self.assertIn(expected, added)
            self.assertLess(len(added), runner.SEEDED_GATES_SHOWN + 400)
            self.assertEqual(finding in added, code == 1)
        before = paths["prompt"].read_text()
        with mock.patch.object(runner.subprocess, "run", side_effect=subprocess.TimeoutExpired("gates", 1)), \
                mock.patch.object(runner, "write_state"):
            runner.report_seeded_gates(paths, {})  # a fault here never fails the attempt
        self.assertEqual(paths["prompt"].read_text(), before)

    def test_a_review_pinned_to_a_newer_main_carries_the_candidate_across_it(self):
        """What main changed meanwhile merges in; what both changed is left for the reviewer to resolve."""
        required = self.job["path_grant"]["required"]
        clashing, quiet = required[0], required[1]
        candidate_root = self.root / "luna-candidate"
        self.git("worktree", "add", "--quiet", "--detach", str(candidate_root), self.base)
        for relative in required:
            (candidate_root / relative).write_text("Luna implementation\n")
        subprocess.run(("git", "add", "-A"), cwd=candidate_root, check=True)
        subprocess.run(("git", "commit", "-qm", "Implement packet"), cwd=candidate_root, check=True)
        rev = lambda *args, cwd=candidate_root: subprocess.check_output(("git", *args), cwd=cwd, text=True).strip()
        commit, tree = rev("rev-parse", "HEAD"), rev("rev-parse", "HEAD^{tree}")
        bundle = self.root / "luna.bundle"
        subprocess.run(("git", "bundle", "create", str(bundle), "HEAD", "^" + self.base), cwd=candidate_root, check=True)
        # Main moves: it edits one of the packet's files and adds one of its own.
        (self.repo / clashing).write_text("main rewrote this\n")
        (self.repo / "main-only.txt").write_text("main added this\n")
        self.git("add", "-A")
        self.git("commit", "-qm", "Main moved")
        moved = self.git("rev-parse", "HEAD").strip()
        candidate = {
            "contract": "card-edit-candidate-v1", "schema_version": 1, "job_id": self.job["job_id"],
            "base_commit": self.base, "commit": commit, "tree": tree, "bundle": str(bundle),
            "bundle_sha256": hashlib.sha256(bundle.read_bytes()).hexdigest(),
            "changed_paths": rev("diff", "--name-only", self.base, commit, cwd=self.repo).splitlines(),
            "claims": self.job["claims"], "verification": "unverified", "executor_provenance": {}, "execution": {},
        }
        descriptor = self.root / "candidate.json"
        descriptor.write_text(json.dumps(candidate))
        assigned, self.base = self.base, moved   # the fixture makes each worktree at self.base
        self.job = {**self.job, "base_ref": moved, "base_commit": moved}
        paths = self.paths_for("opus-moved")
        review_job = {**self.job, "execution_profile": "opus-packet-review"}
        with mock.patch.object(runner, "ROOT", self.repo):
            runner.seed_candidate(paths, review_job, descriptor)
        worktree = paths["worktree"]
        self.assertEqual(rev("rev-parse", "HEAD", cwd=worktree), moved)
        self.assertEqual((worktree / "main-only.txt").read_text(), "main added this\n")
        self.assertEqual((worktree / quiet).read_text(), "Luna implementation\n")
        conflicted = (worktree / clashing).read_text()
        self.assertIn("<<<<<<<", conflicted)
        self.assertIn("main rewrote this", conflicted)
        self.assertIn("Luna implementation", conflicted)
        # Nothing is committed or staged: the reviewer starts from uncommitted work, as always.
        self.assertEqual(rev("diff", "--cached", "--name-only", cwd=worktree), "")
        self.assertFalse((worktree / ".git").is_dir() and (worktree / ".git" / "MERGE_HEAD").exists())
        prompt = paths["prompt"].read_text()
        self.assertIn("Main has moved", prompt)
        self.assertIn(clashing, prompt)
        self.assertNotIn(quiet + "\n", prompt.split("conflict markers")[1])
        # A candidate that is not built on an ancestor of the review base is refused.
        with mock.patch.object(runner, "ROOT", self.repo), self.assertRaisesRegex(ValueError, "ancestor"):
            runner.seed_candidate(self.paths_for("opus-unrelated"),
                                  {**review_job, "base_commit": assigned, "base_ref": assigned},
                                  self.write({**candidate, "base_commit": moved}))

    def write(self, candidate):
        path = self.root / f"candidate-{len(list(self.root.glob('candidate-*')))}.json"
        path.write_text(json.dumps(candidate))
        return path


class ImmutableVerifierTests(unittest.TestCase):
    def verify_fixture(self, kind, mutation=None, *, late=False):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo = root / "worktree"
            repo.mkdir()
            git = lambda *args: verifier.git(repo, *args)
            git("init", "-q")
            git("config", "user.name", "Verifier Test")
            git("config", "user.email", "verifier@example.invalid")
            support = repo / "fixtures/card-support/FEM/cards/11/card.json"
            evidence = repo / "fixtures/cardpacks/sets/FEM-playtest.evidence"
            for path in (support, evidence):
                path.parent.mkdir(parents=True)
                path.write_text("submitted proof\n")
            git("add", ".")
            git("commit", "-qm", "Candidate")
            git("switch", "--detach")
            candidate = {"commit": git("rev-parse", "HEAD"), "tree": git("rev-parse", "HEAD^{tree}"), "bundle_sha256": "a" * 64}
            job = {"contract": verifier.contract.JOB_CONTRACT, "job_id": "immutable-proof", "job_kind": kind,
                   "base_commit": candidate["commit"], "evidence": {"performance_workloads": []}}
            job_path, candidate_path = root / "job.json", root / "candidate.json"
            job_path.write_text(json.dumps(job))
            candidate_path.write_text(json.dumps(candidate))
            calls = []
            def checked(command, *_args):
                calls.append(command)
                at_check = command[-1] == "check"
                if (not late and at_check) or (late and command[:2] == ("cargo", "clippy")):
                    if mutation in {"support", "evidence"}:
                        (support if mutation == "support" else evidence).write_text("regenerated proof\n")
                    elif mutation == "untracked":
                        (repo / "untracked-proof").write_text("unsubmitted\n")
                    elif mutation == "index":
                        evidence.write_text("staged proof\n")
                        git("add", str(evidence))
                        evidence.write_text("submitted proof\n")
                    elif mutation == "head":
                        git("commit", "--allow-empty", "-qm", "Different commit, same tree")
                    elif mutation == "branch":
                        git("switch", "-c", "unexpected-writer")
            with mock.patch.object(verifier, "validate_candidate") as validate, \
                    mock.patch.object(verifier, "require_capacity"), \
                    mock.patch.object(verifier, "prepare_slot", return_value=repo), \
                    mock.patch.object(verifier, "link_snapshots"), \
                    mock.patch.object(verifier, "run_checked", side_effect=checked), \
                    mock.patch.object(verifier.validation_publication, "prepared", return_value=nullcontext([])), \
                    mock.patch.object(verifier.reports, "gate_report", return_value={"fixture": "full gate retained"}):
                if mutation:
                    with self.assertRaisesRegex(ValueError, "immutable candidate"):
                        verifier.verify(root / "slot", job_path, candidate_path, log_path=root / "verification.log")
                    if not late:
                        self.assertEqual([command[-1] for command in calls], ["candidate-audit", "check"])
                else:
                    result = verifier.verify(root / "slot", job_path, candidate_path, log_path=root / "verification.log")
                    self.assertEqual(result["status"], "passed")
                    self.assertEqual(result["candidate_tree"], candidate["tree"])
                    self.assertEqual(calls[0][-1], "candidate-audit")
                    self.assertEqual(calls[1][-1], "check")
                    if kind == "typed-foundation":
                        self.assertTrue(any(command[0] == "scripts/verify.sh" for command in calls))
                validate.assert_called_once_with(candidate, job)

    def test_scoped_checks_cannot_change_submitted_proof_or_git_state_for_any_kind(self):
        for kind in ("parsed-consumer", "compiler-cluster", "typed-foundation"):
            for mutation in ("support", "evidence", "untracked", "index", "head", "branch"):
                with self.subTest(kind=kind, mutation=mutation):
                    self.verify_fixture(kind, mutation)

    def test_unchanged_candidates_still_run_independent_checks_for_every_kind(self):
        for kind in ("parsed-consumer", "compiler-cluster", "typed-foundation"):
            with self.subTest(kind=kind):
                self.verify_fixture(kind)

    def test_later_check_mutation_is_rejected_before_passed_receipt(self):
        self.verify_fixture("compiler-cluster", "evidence", late=True)


if __name__ == "__main__":
    unittest.main()
