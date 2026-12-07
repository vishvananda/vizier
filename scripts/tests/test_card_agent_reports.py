from __future__ import annotations

import json
from contextlib import closing
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

from test_card_agent_epoch_build import builder, create_repo, epoch, job, ORACLES, seed_candidate

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_reports as reports
import card_agent_store as store
from card_agent_process import OperationalFailure

state = builder.load_script("card_report_state_tests", SCRIPTS / "card-agent-state.py")
verifier = builder.load_script("card_report_verifier_tests", SCRIPTS / "card-agent-verify.py")
coordinator = builder.load_script("card_report_coordinator_tests", SCRIPTS / "card_agent_coordinator.py")


def install_gate(repo: Path) -> None:
    script = repo / "scripts" / "verify.sh"
    script.parent.mkdir(exist_ok=True)
    script.write_text(
        f"#!{sys.executable}\n"
        "import json, pathlib, sys\n"
        "root = pathlib.Path.cwd()\n"
        "failed = (root / 'cards/b.txt').exists()\n"
        "report = {'schema_version': 1, 'failures': ['bad card'] if failed else [], "
        "'verification_lane': 'fast-correctness' if '--fast' in sys.argv else 'production-integration', "
        "'attempt': sys.argv[-1]}\n"
        "pathlib.Path(sys.argv[sys.argv.index('--report') + 1]).write_text(json.dumps(report))\n"
        "cache = root / 'target/verify/report.json'\n"
        "cache.parent.mkdir(parents=True, exist_ok=True)\n"
        "cache.write_text(json.dumps(report))\n"
        "sys.exit(1 if failed else 0)\n"
    )
    script.chmod(0o755)


class CardAgentReportTests(unittest.TestCase):
    def setUp(self) -> None:
        patcher = mock.patch("card_agent_resources.shutil.disk_usage", return_value=mock.Mock(free=64 * 1024 ** 3))
        patcher.start()
        self.addCleanup(patcher.stop)
        review = mock.patch.object(builder, "review_epoch", return_value={"test_only": True})
        review.start()
        self.addCleanup(review.stop)
        acceptance = mock.patch.object(builder, "require_delivery_review")
        acceptance.start()
        self.addCleanup(acceptance.stop)

    def test_delivery_bundle_restores_ready_build_without_executor_checkout(self) -> None:
        for rebase in (False, True):
            with self.subTest(rebase=rebase), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                repo, _ = create_repo(root / "repo")
                install_gate(repo)
                (repo / ".gitignore").write_text("/target\n")
                builder.git(repo, *("add", "scripts/verify.sh", ".gitignore"))
                builder.git(repo, *("commit", "-m", "Add test gate"))
                base = builder.git(repo, *("rev-parse", "HEAD"))
                base_bundle = root / "base.bundle"
                builder.git(repo, *("bundle", "create", str(base_bundle), "HEAD"))
                database = root / "queue.sqlite"
                candidate = seed_candidate(database, root, repo, base, job("DRK", "a", ORACLES[0], "cards/a.txt"))
                manifest = epoch.freeze_epoch(
                    database, base, {"prompt": "test"}, root / "epoch.json", candidate_ids=[candidate], max_cards=2,
                )
                builder.git(repo, *("checkout", "-B", "main", base))
                if rebase:
                    (repo / "README.md").write_text("advanced main\n")
                    builder.git(repo, *("commit", "-am", "Advance main"))

                def runner(command, cwd, log, stage):
                    if stage.startswith("focused:"):
                        store.set_leasing_paused(database, True, "backup during gate test")
                        with self.assertRaisesRegex(ValueError, "stopped canaries and epoch builds"):
                            state.backup(database, root / "state", root / "live-backup")
                        self.assertFalse((root / "live-backup").exists())
                    if stage.endswith("production-gate"):
                        return builder.run_timed(command, cwd, log, stage)
                    if stage.endswith("publication"):
                        (cwd / "generated.txt").write_text("published aggregate\n")
                    return {"stage": stage, "status": "passed"}

                with mock.patch.object(builder, "materialize_snapshots"):
                    result = builder.build_epoch(
                        database, manifest["epoch_id"], root / "integration", "card-agent/epoch-recover",
                        root / "state/build.json", repo=repo, current_main="main", stage_runner=runner,
                    )
                self.assertEqual(result["status"], "ready", result["reason"])
                self.assertFalse((root / "integration").exists())
                artifact = result["delivery_bundle"]
                self.assertEqual(artifact["media_type"], "application/x-git-bundle")
                store.set_leasing_paused(database, True, "ready-build recovery test")
                state.backup(database, root / "state", root / "backup")
                restored = root / "restored.sqlite"
                state.restore(root / "backup", restored, root / "restored-state")
                with closing(store.connect(restored)) as connection:
                    bundle = Path(connection.execute(
                        "SELECT uri FROM artifacts WHERE digest=?", (artifact["sha256"],),
                    ).fetchone()[0])
                self.assertEqual(store.sha256(bundle), artifact["sha256"])
                repo.rename(root / "lost-executor")
                fresh = root / "fresh"
                fresh.mkdir()
                builder.git(fresh, *("init", "--quiet", "--initial-branch=restore-placeholder"))
                builder.git(fresh, *("fetch", str(base_bundle), "HEAD:refs/heads/main"))
                self.assertNotEqual(builder.git_status(("cat-file", "-e", result["delivery_commit"]), fresh), 0)
                builder.git(fresh, *("bundle", "verify", str(bundle)))
                builder.git(fresh, *("fetch", str(bundle), "HEAD:refs/heads/recovered"))
                self.assertEqual(builder.git(fresh, *("rev-parse", "recovered^{tree}")), result["delivery_tree"])
                self.assertEqual(builder.git(fresh, *("show", "recovered:generated.txt")), "published aggregate")
                self.assertEqual(builder.git(fresh, *("show", "recovered:README.md")), "advanced main" if rebase else "base")
                self.assertEqual(builder.accept_build(restored, result["build_id"], fresh)["status"], "accepted")
                self.assertEqual(builder.accept_build(restored, result["build_id"], fresh)["status"], "accepted")
                with closing(store.connect(restored)) as connection:
                    self.assertEqual(connection.execute("SELECT status FROM candidates").fetchone()[0], "promoted")
                    self.assertEqual(connection.execute(
                        "SELECT COUNT(*) FROM events WHERE event_type='epoch-build-accepted'",
                    ).fetchone()[0], 1)

    def test_real_gate_reports_survive_reused_cache(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo = root / "worktree"
            repo.mkdir()
            install_gate(repo)
            artifacts = []
            for fast in (False, True):
                command = reports.gate_command(root / "state", fast=fast)
                with (root / "gate.log").open("a") as log:
                    metrics = builder.run_timed(command, repo, log, "production-gate")
                artifacts.append(metrics["gate_report"])
            self.assertNotEqual(artifacts[0]["path"], artifacts[1]["path"])
            self.assertNotEqual(artifacts[0]["sha256"], artifacts[1]["sha256"])
            self.assertEqual(reports.describe(Path(artifacts[0]["path"])), artifacts[0])
            self.assertEqual(store.sha256(repo / "target/verify/report.json"), artifacts[1]["sha256"])
            self.assertFalse(Path(artifacts[0]["path"]).is_relative_to(repo))

    def test_the_gate_command_names_the_narrow_passes_it_may_reuse_with_their_record(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            reuse = {'stages': {'conformance': 'c' * 40, 'clippy-all-features': 'a' * 40}, 'evidence': '/e/narrow-reuse.json'}
            command = reports.gate_command(root / 'state', reuse=reuse)
            self.assertEqual(command[1:7], ('--reuse-stage', 'clippy-all-features=' + 'a' * 40,
                                            '--reuse-stage', 'conformance=' + 'c' * 40, '--reuse-evidence', '/e/narrow-reuse.json'))
            self.assertEqual(command[7], '--report')
            self.assertNotIn('--reuse-stage', reports.gate_command(root / 'state', reuse=None))
            for bad in ({'stages': {}, 'evidence': '/e'}, {'stages': {'conformance': 'c' * 40}}, {'stages': 'conformance'}):
                with self.subTest(bad=bad), self.assertRaises(ValueError):
                    reports.gate_command(root / 'state', reuse=bad)

    def test_empty_or_invalid_success_is_operational_not_card_failure(self) -> None:
        for body in ("pass", "import sys; print('no report')", "import pathlib, sys; pathlib.Path(sys.argv[-1]).write_text('{}')"):
            with self.subTest(body=body), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                (root / "scripts").mkdir()
                script = root / "scripts/verify.sh"
                script.write_text(f"#!{sys.executable}\n{body}\n")
                script.chmod(0o755)
                command = reports.gate_command(root / "state")
                with (root / "gate.log").open("w") as log, self.assertRaises(OperationalFailure) as failure:
                    builder.run_timed(command, root, log, "production-gate")
                self.assertEqual(failure.exception.kind, "evidence")
                self.assertEqual(failure.exception.stage_metrics["status"], "failed")
                if Path(command[-1]).exists():
                    self.assertEqual(failure.exception.stage_metrics["gate_report"]["sha256"], store.sha256(Path(command[-1])))

    def test_failed_epoch_and_bisections_keep_reports_after_cleanup_and_restore(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, _ = create_repo(root / "repo")
            install_gate(repo)
            builder.git(repo, *("add", "scripts/verify.sh"))
            builder.git(repo, *("commit", "-m", "Add test gate"))
            base = builder.git(repo, *("rev-parse", "HEAD"))
            database = root / "queue.sqlite"
            candidates = [
                seed_candidate(database, root, repo, base, job("DRK", name, oracle, f"cards/{name}.txt"))
                for name, oracle in zip(("a", "b"), ORACLES)
            ]
            manifest = epoch.freeze_epoch(
                database, base, {"prompt": "v6"}, root / "epoch.json", candidate_ids=candidates, max_cards=2
            )

            def runner(command, cwd, log, stage):
                if command[0] == "scripts/verify.sh":
                    return builder.run_timed(command, cwd, log, stage)
                return {"stage": stage, "status": "passed"}

            with mock.patch.object(builder, "materialize_snapshots"):
                result = builder.build_epoch(
                    database, manifest["epoch_id"], root / "integration", "card-agent/epoch-reports",
                    root / "state/build.json", repo=repo, current_main=base, stage_runner=runner,
                )
            self.assertEqual(result["status"], "failed")
            self.assertEqual(result["bisect"]["suspects"], [candidates[1]])
            gates = [stage["gate_report"] for stage in result["stages"] if "gate_report" in stage]
            self.assertEqual(len(gates), 3)
            self.assertEqual(len({artifact["path"] for artifact in gates}), 3)
            self.assertFalse((root / "integration").exists())
            for artifact in gates:
                self.assertEqual(reports.describe(Path(artifact["path"])), artifact)
            store.set_leasing_paused(database, True, "evidence restore test")
            state.backup(database, root / "state", root / "backup")
            state.restore(root / "backup", root / "restored.sqlite", root / "restored")
            with closing(store.connect(root / "restored.sqlite")) as connection:
                for artifact in gates:
                    row = connection.execute("SELECT uri FROM artifacts WHERE digest=?", (artifact["sha256"],)).fetchone()
                    self.assertEqual(store.sha256(Path(row["uri"])), artifact["sha256"])

    def test_validator_keeps_fast_gate_and_log_in_the_attempt(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            worktree, _ = create_repo(root / "worktree")
            install_gate(worktree)
            (worktree / ".gitignore").write_text("/target\n")
            builder.git(worktree, *("add", "scripts/verify.sh", ".gitignore"))
            builder.git(worktree, *("commit", "-m", "Install gate"))
            builder.git(worktree, *("switch", "--detach"))
            resolved = {
                "contract": "card-edit-job-v1", "base_commit": builder.git(worktree, *("rev-parse", "HEAD")),
                "job_id": "test-foundation",
                "job_kind": "typed-foundation", "evidence": {"performance_workloads": []},
            }
            candidate = {"commit": builder.git(worktree, *("rev-parse", "HEAD")),
                         "tree": builder.git(worktree, *("rev-parse", "HEAD^{tree}")),
                         "bundle_sha256": "d" * 64}
            job_path, candidate_path = root / "job.json", root / "candidate.json"
            job_path.write_text(json.dumps(resolved))
            candidate_path.write_text(json.dumps(candidate))
            attempt = root / "attempt"
            attempt.mkdir()
            original_run = verifier.run_checked
            calls = []
            index = worktree / "compliance/suites/sets/index.conf"

            def run(command, cwd, log, job_path):
                calls.append(command)
                if command[0] == "scripts/update-publication-artifacts.sh":
                    index.parent.mkdir(parents=True)
                    index.write_text("derived foundation index\n")
                if command[0] == "scripts/verify.sh":
                    self.assertTrue(index.is_file())
                    self.assertEqual(builder.git(worktree, *("status", "--porcelain")), "")
                    original_run(command, cwd, log, job_path)

            with mock.patch.object(verifier, "validate_candidate"), mock.patch.object(
                verifier, "prepare_slot", return_value=worktree
            ), mock.patch.object(verifier, "link_snapshots"), mock.patch.object(verifier, "run_checked", side_effect=run):
                result = verifier.verify(root / "slot", job_path, candidate_path, log_path=attempt / "verification.log")
            self.assertEqual(result["status"], "passed")
            self.assertEqual(len(result["retained_artifacts"]), 4)
            self.assertEqual(calls[0][-1], "candidate-audit")
            self.assertEqual(calls[1][-1], "check")
            self.assertEqual(calls[2][0], "scripts/update-publication-artifacts.sh")
            self.assertFalse(index.exists())
            self.assertEqual(builder.git(worktree, *("rev-parse", "HEAD")), candidate["commit"])
            for artifact in result["retained_artifacts"]:
                self.assertTrue(Path(artifact["path"]).is_relative_to(attempt.resolve()))
            gate = json.loads(Path(result["retained_artifacts"][-1]["path"]).read_text())
            self.assertEqual(gate["verification_lane"], "fast-correctness")

    def test_registration_rejects_changed_evidence(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "report.json"
            path.write_text('{"original":true}')
            artifact = reports.describe(path)
            path.write_text('{"original":false}')
            with closing(store.connect(root / "queue.sqlite")) as connection:
                store.create_schema(connection)
                with self.assertRaisesRegex(ValueError, "changed"):
                    reports.register(connection, [artifact])
                self.assertEqual(connection.execute("SELECT COUNT(*) FROM artifacts").fetchone()[0], 0)

    def test_validation_retry_retains_both_reports_and_rejects_changed_success(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = create_repo(root / "repo")
            database = root / "queue.sqlite"
            value = job("DRK", "a", ORACLES[0], "cards/a.txt")
            seed_candidate(database, root, repo, base, value)
            with closing(store.connect(database)) as connection, connection:
                connection.execute("UPDATE jobs SET status='candidate-unverified',verification_json=NULL")
            artifacts = []
            for number in (1, 2):
                path = root / f"failure-{number}.json"
                path.write_text(json.dumps({"failures": [f"attempt {number}"]}))
                artifacts.append(reports.describe(path))
                if number > 1:
                    coordinator.retry_validation(database, value["job_id"], automatic_limit=2)
                coordinator.claim_validation(database, "validator", 300)
                coordinator.fail_validation(database, value["job_id"], "validator", "failed gate", artifacts=[path])
            with closing(store.connect(database)) as connection, connection:
                row = connection.execute("SELECT * FROM jobs").fetchone()
                candidate = json.loads(row["candidate_json"])
            coordinator.retry_validation(database, value["job_id"], automatic_limit=2)
            coordinator.claim_validation(database, "validator", 300)
            success = {
                "contract": "card-edit-verification-v1", "status": "passed", "job_id": value["job_id"],
                "candidate_commit": candidate["commit"], "bundle_sha256": candidate["bundle_sha256"],
                "retained_artifacts": artifacts,
            }
            report_path = root / "verification.json"
            report_path.write_text(json.dumps(success))
            last = Path(artifacts[-1]["path"])
            original = last.read_bytes()
            last.write_text("{}")
            # Keep the test connection closable even when the legacy coordinator raises.
            with closing(coordinator.connect(database)) as connection, mock.patch.object(
                coordinator, "connect", return_value=connection
            ), self.assertRaisesRegex(ValueError, "changed"):
                coordinator.finish_validation(database, value["job_id"], "validator", report_path)
            last.write_bytes(original)
            with closing(store.connect(database)) as connection:
                self.assertEqual(connection.execute("SELECT status FROM jobs").fetchone()[0], "validating")
            coordinator.finish_validation(database, value["job_id"], "validator", report_path)
            store.set_leasing_paused(database, True, "evidence retry backup")
            state.backup(database, root, root / "backup")
            manifest = json.loads((root / "backup/manifest.json").read_text())
            digests = {artifact["digest"] for artifact in manifest["artifacts"]}
            self.assertTrue({artifact["sha256"] for artifact in artifacts}.issubset(digests))


if __name__ == "__main__":
    unittest.main()
