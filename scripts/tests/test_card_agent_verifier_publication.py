import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock


SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_validation_publication as publication
import card_agent_reports as reports

spec = importlib.util.spec_from_file_location("verifier_publication_tests", SCRIPTS / "card-agent-verify.py")
verifier = importlib.util.module_from_spec(spec)
spec.loader.exec_module(verifier)


class VerifierPublicationTests(unittest.TestCase):
    def run_verification(self, failure=None):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, evidence = root / "worktree", root / "evidence"
            repo.mkdir()
            evidence.mkdir()
            publication.git(repo, "init", "-q")
            publication.git(repo, "config", "user.name", "Test")
            publication.git(repo, "config", "user.email", "test@example.invalid")
            cardpack = repo / "fixtures/cardpacks/supported-playtest.vzc"
            cardpack.parent.mkdir(parents=True)
            cardpack.write_bytes(b"catalog-188\n")
            publication.git(repo, "add", ".")
            publication.git(repo, "commit", "-qm", "Candidate")
            publication.git(repo, "switch", "--detach")
            candidate = {"commit": publication.git(repo, "rev-parse", "HEAD"),
                         "tree": publication.git(repo, "rev-parse", "HEAD^{tree}"),
                         "bundle_sha256": "0" * 64}
            job = {"contract": verifier.contract.JOB_CONTRACT, "job_id": "foundation-repair",
                   "base_commit": candidate["commit"], "job_kind": "typed-foundation",
                   "evidence": {"performance_workloads": ["o2"]}}
            job_path, candidate_path = root / "job.json", root / "candidate.json"
            job_path.write_text(json.dumps(job))
            candidate_path.write_text(json.dumps(candidate))
            observed = []

            def run_checked(command, worktree, log, assigned_job):
                self.assertEqual(worktree, repo)
                self.assertEqual(assigned_job, job_path)
                if command == ("scripts/update-publication-artifacts.sh",):
                    cardpack.write_bytes(b"catalog-189\n")
                    return
                if command[0] == "scripts/verify.sh":
                    stage = "gate"
                    Path(command[command.index("--report") + 1]).write_text(json.dumps({
                        "schema_version": 1, "verification_lane": "fast-correctness", "failures": [],
                    }))
                elif command[:2] == ("cargo", "build"):
                    stage = "build"
                elif len(command) > 1 and command[1].endswith("/runtime_performance.py"):
                    stage = "runtime"
                    self.assertEqual(command[command.index("--source-root") + 1], str(repo))
                else:
                    return  # Candidate audit and focused helper check precede publication.
                self.assertEqual(cardpack.read_bytes(), b"catalog-189\n")
                tree = publication.git(repo, "rev-parse", "HEAD^{tree}")
                self.assertNotEqual(tree, candidate["tree"])
                self.assertEqual(publication.git(repo, "status", "--porcelain"), "")
                observed.append((stage, tree))
                if stage == failure:
                    raise subprocess.CalledProcessError(1, command)
                if stage == "runtime":
                    Path(command[command.index("--output") + 1]).write_text(json.dumps({"catalog": 189, "tree": tree}))

            with mock.patch.object(verifier, "validate_candidate"), \
                 mock.patch.object(verifier, "require_capacity"), \
                 mock.patch.object(verifier, "prepare_slot", return_value=repo), \
                 mock.patch.object(verifier, "link_snapshots"), \
                 mock.patch.object(verifier, "run_checked", side_effect=run_checked):
                if failure:
                    with self.assertRaises(subprocess.CalledProcessError):
                        verifier.verify(root / "slot", job_path, candidate_path, log_path=evidence / "verification.log")
                else:
                    report = verifier.verify(root / "slot", job_path, candidate_path, log_path=evidence / "verification.log")
                    self.assertEqual(report["status"], "passed")
                    self.assertEqual(report["candidate_tree"], candidate["tree"])
                    self.assertIn(reports.describe(evidence / "performance-o2.json"), report["retained_artifacts"])
            self.assertEqual(cardpack.read_bytes(), b"catalog-188\n")
            self.assertEqual(publication.git(repo, "rev-parse", "HEAD"), candidate["commit"])
            self.assertEqual(publication.git(repo, "rev-parse", "HEAD^{tree}"), candidate["tree"])
            self.assertEqual(publication.git(repo, "status", "--porcelain"), "")
            prepared = json.loads((evidence / "validation-publication.json").read_text())
            self.assertTrue(all(tree == prepared["validation_tree"] for _, tree in observed))
            self.assertTrue((evidence / "validation-publication.patch").is_file())
            return [stage for stage, _ in observed]

    def test_performance_build_and_runtime_use_prepared_catalog(self):
        self.assertEqual(self.run_verification(), ["gate", "build", "runtime"])

    def test_performance_failure_restores_immutable_candidate(self):
        for failure, stages in (("build", ["gate", "build"]), ("runtime", ["gate", "build", "runtime"])):
            with self.subTest(failure=failure):
                self.assertEqual(self.run_verification(failure), stages)


if __name__ == "__main__":
    unittest.main()
