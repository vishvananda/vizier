from __future__ import annotations

from contextlib import closing
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock


SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_store as store

HELPER_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_canary_helpers", SCRIPTS / "tests" / "test_card_agent_epoch_build.py"
)
assert HELPER_SPEC is not None and HELPER_SPEC.loader is not None
helpers = importlib.util.module_from_spec(HELPER_SPEC)
sys.modules[HELPER_SPEC.name] = helpers
HELPER_SPEC.loader.exec_module(helpers)

CANARY_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_canary_tests", SCRIPTS / "card_agent_canary.py"
)
assert CANARY_SPEC is not None and CANARY_SPEC.loader is not None
canary = importlib.util.module_from_spec(CANARY_SPEC)
sys.modules[CANARY_SPEC.name] = canary
CANARY_SPEC.loader.exec_module(canary)


class CardAgentCanaryTests(unittest.TestCase):
    def test_acceptance_retry_reuses_ready_build_without_repeating_any_stage(self):
        self.check_ready_acceptance_retry()

    def test_acceptance_retry_rejects_corrupt_retained_gate(self):
        self.check_ready_acceptance_retry('gate')

    def test_acceptance_retry_requires_unchanged_review(self):
        self.check_ready_acceptance_retry('review')

    def test_acceptance_retry_rejects_changed_publication_base(self):
        self.check_ready_acceptance_retry('base')

    def check_ready_acceptance_retry(self, tamper=None):
        from card_agent_canary_recovery import ready_build
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / 'repo')
            database = root / 'queue.sqlite'
            helpers.seed_candidate(database, root, repo, base, helpers.job('DRK', 'a', helpers.ORACLES[0], 'cards/a.txt'))
            helpers.builder.git(repo, *('checkout', '--quiet', '--detach', base))
            seed_frozen_review(database, root, base)
            stages = []
            proof = root / 'gate.json'
            proof.write_text(json.dumps({'schema_version': 1, 'verification_lane': 'production-integration', 'failures': []}))

            def runner(command, cwd, log, stage):
                stages.append(stage)
                return {'stage': stage, 'status': 'passed', **(
                    {'gate_report': helpers.builder.reports.describe(proof)} if stage == 'production-gate' else {})}

            def run(number):
                store.set_leasing_paused(database, False, 'test acceptance recovery')
                return canary.run_canary(
                    database, 'arn-atq-review', base, root / 'state', root / 'slots', root / f'canary-{number}.json',
                    repo=repo, publication_ref=base, target_epochs=1, max_cards=1,
                    command_runner=lambda *_: None, validation_runner=lambda *_: None, build_stage_runner=runner)

            with mock.patch.object(canary.BUILDER, 'materialize_snapshots'), mock.patch.object(
                    canary.BUILDER, 'accept_build', side_effect=ValueError('acceptance bookkeeping failed')):
                first = run(0)
            self.assertEqual(first['status'], 'failed')
            seen = list(stages)
            with closing(store.connect(database)) as db:
                self.assertEqual(db.execute('SELECT status FROM epoch_builds').fetchone()[0], 'ready')
            if tamper == 'gate':
                proof.write_text('{}')
            if tamper == 'base':
                with self.assertRaisesRegex(ValueError, 'publication boundary'):
                    ready_build(database, 'epoch-0001', '0' * 40, repo, canary.BUILDER.require_delivery_review)
                return
            review = mock.patch.object(canary.BUILDER, 'require_delivery_review',
                                       side_effect=ValueError('delivery review is not approved') if tamper == 'review' else None)
            with review, mock.patch.object(canary.BUILDER, 'build_epoch', side_effect=AssertionError('must not rebuild')):
                result = run(1)
            self.assertEqual(stages, seen)
            self.assertEqual(result['status'], 'failed' if tamper else 'ready-for-publication', result['reason'])
            if tamper:
                self.assertIn('gate evidence changed' if tamper == 'gate' else 'review is not approved', result['reason'])
            with closing(store.connect(database)) as db:
                self.assertEqual(db.execute('SELECT COUNT(*) FROM epoch_builds').fetchone()[0], 1)
                self.assertEqual(db.execute('SELECT status FROM epoch_builds').fetchone()[0], 'ready' if tamper else 'accepted')

    def test_evidence_repair_cannot_bypass_a_review_or_another_failed_stage(self):
        proof = {"failed_build_id": "epoch-0001:build-2"}
        for stage, reviewed in (("publication", True), ("consolidation", False), ("production-gate", False)):
            connection = mock.Mock()
            connection.execute.side_effect = [
                mock.Mock(fetchone=lambda: {"id": proof["failed_build_id"], "status": "failed"}),
                mock.Mock(fetchone=lambda: {"stage": stage, "status": "failed"}),
                mock.Mock(fetchone=lambda: {"id": "review"} if reviewed else None),
            ]
            with mock.patch.object(store, "connect", return_value=connection), self.assertRaisesRegex(ValueError, "latest publication failure"):
                canary.foundation_evidence.require_publication_failure(Path("queue"), {"id": "epoch-0001"}, proof)

    def test_reviewed_evidence_repair_retries_publication_without_replacing_candidates(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            job = helpers.job("DRK", "a", helpers.ORACLES[0], "cards/a.txt")
            candidate = helpers.seed_candidate(database, root, repo, base, job)
            helpers.builder.git(repo, *("checkout", "--quiet", "--detach", base))
            seed_frozen_review(database, root, base)
            repair = None
            observed = []

            def stage_runner(command, cwd, log, stage):
                if stage.startswith("focused:") and repair is not None:
                    packet = json.loads(Path(command[command.index("--job") + 1]).read_text())
                    observed.append(packet["cohort_promotions"])
                if stage == "publication" and repair is None:
                    raise subprocess.CalledProcessError(2, command)
                return {"stage": stage, "status": "passed"}

            def run(number, proof=None):
                store.set_leasing_paused(database, False, "test evidence repair")
                return canary.run_canary(
                    database, "arn-atq-review", base, root / "state", root / "slots", root / f"canary-{number}.json",
                    repo=repo, publication_ref=base, target_epochs=1, max_cards=1,
                    command_runner=lambda *_: None, validation_runner=lambda *_: None, build_stage_runner=stage_runner,
                    retry_failed_build="epoch-0001:build-1" if proof else None,
                    retry_reason="Restore missing foundation evidence" if proof else None, evidence_repair=proof,
                )

            with mock.patch.object(canary.BUILDER, "materialize_snapshots"):
                self.assertEqual(run(0)["status"], "failed")
                contexts, epoch = canary.BUILDER.epoch_context(database, "epoch-0001")
                repair = {
                    "contract": "card-foundation-evidence-repair-v1", "epoch_id": epoch["id"], "base_commit": base,
                    "failed_build_id": "epoch-0001:build-1", "reviewed_by": "test reviewer", "reason": "Restore existing proof",
                    "candidates": [{"candidate_id": candidate, "commit": contexts[0]["candidate"]["commit_hash"],
                        "cards": {helpers.ORACLES[0]: {"foundation_cases": ["foundation.effects.example"], "reason": "Proves the reused operation"}}}],
                }
                for change in ({"base_commit": "b" * 40}, {"candidates": []}):
                    with self.assertRaises(ValueError):
                        canary.foundation_evidence.validate_repair({**repair, **change}, epoch, contexts)
                stale = json.loads(json.dumps(repair))
                stale["candidates"][0]["commit"] = "b" * 40
                with self.assertRaisesRegex(ValueError, "commit changed"):
                    canary.foundation_evidence.validate_repair(stale, epoch, contexts)
                result = run(1, repair)
            self.assertEqual(result["status"], "ready-for-publication", result["reason"])
            self.assertEqual(observed, [[{"oracle_id": helpers.ORACLES[0], "case_ids": ["foundation.effects.example", job["cards"][0]["case_id"]]}]])
            with store.connect(database) as db:
                self.assertEqual(db.execute("SELECT COUNT(*) FROM epochs").fetchone()[0], 1)
                self.assertEqual(db.execute("SELECT COUNT(*) FROM candidates").fetchone()[0], 1)
                self.assertEqual(db.execute("SELECT COUNT(*) FROM epoch_builds").fetchone()[0], 2)
                self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='foundation-evidence-repair'").fetchone()[0], 1)
            with self.assertRaisesRegex(ValueError, "latest publication failure"):
                canary.foundation_evidence.require_publication_failure(database, epoch, repair)

    def test_explicit_focused_retry_retains_epoch_and_cannot_retry_a_new_failure(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            candidate = helpers.seed_candidate(database, root, repo, base, helpers.job("DRK", "a", helpers.ORACLES[0], "cards/a.txt"))
            helpers.builder.git(repo, *("checkout", "--quiet", "--detach", base))
            seed_frozen_review(database, root, base)
            fail = True
            stages = []

            def stage_runner(command, cwd, log, stage):
                stages.append(stage)
                if fail:
                    raise subprocess.CalledProcessError(2, command)
                return {"stage": stage, "status": "passed"}

            def run(number, retry=None):
                store.set_leasing_paused(database, False, "test restart")
                return canary.run_canary(
                    database, "arn-atq-review", base, root / "state", root / "slots", root / f"canary-{number}.json",
                    repo=repo, publication_ref=base, target_epochs=1, max_cards=1,
                    command_runner=lambda *_: None, validation_runner=lambda *_: None, build_stage_runner=stage_runner,
                    retry_failed_build=retry, retry_reason="Repair test handoff" if retry else None,
                )

            with mock.patch.object(canary.BUILDER, "materialize_snapshots"):
                self.assertEqual(run(0)["status"], "failed")
                self.assertIn("explicit disposition", run(1)["reason"])
                second = run(2, "epoch-0001:build-1")
                self.assertEqual(second["status"], "failed")
                self.assertEqual(second["retry_failed_build"], "epoch-0001:build-1")
                self.assertIn("latest failed build", run(3, "epoch-0001:build-1")["reason"])
                self.assertEqual(stages, [f"focused:{candidate}"] * 2)
                fail = False
                result = run(4, "epoch-0001:build-2")
            self.assertEqual(result["status"], "ready-for-publication", result["reason"])
            with store.connect(database) as db:
                self.assertEqual(db.execute("SELECT COUNT(*) FROM epochs").fetchone()[0], 1)
                self.assertEqual(db.execute("SELECT COUNT(*) FROM epoch_builds").fetchone()[0], 3)
                self.assertEqual(db.execute("SELECT COUNT(*) FROM epoch_candidates").fetchone()[0], 1)

    def test_focused_retry_cannot_bypass_semantic_review_or_later_gates(self):
        epoch = {"id": "epoch-0001", "build_id": "epoch-0001:build-1", "build_status": "failed"}
        for stage, reviewed in (("focused:one", {"id": "review"}), ("production-gate", None), ("consolidation", None)):
            with self.subTest(stage=stage, reviewed=reviewed), mock.patch.object(canary.store, "connect") as connect:
                connect.return_value.execute.return_value.fetchone.side_effect = [{"stage": stage, "status": "failed"}, reviewed]
                with self.assertRaisesRegex(ValueError, "before semantic review"):
                    canary.require_focused_retry(Path("queue"), epoch, "epoch-0001:build-1")

    def test_default_drain_uses_one_concurrent_pipeline(self):
        runner = mock.Mock()
        with mock.patch.object(canary, "status_count", return_value=1):
            canary.drain_and_validate(Path("queue"), Path("state"), Path("slots"), 4, 2,
                                      runner, canary.default_validation_runner)
        runner.assert_called_once()
        command, _ = runner.call_args.args
        self.assertIn(str(canary.PIPELINE), command)
        self.assertEqual(command[command.index("--workers") + 1], "4")
        self.assertEqual(command[command.index("--validators") + 1], "2")

    def test_frontload_preserves_old_plans_across_restarts(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            state = Path(directory)
            old = state / "canary/plans/plan-001.json"
            old.parent.mkdir(parents=True)
            old.write_text("old immutable plan")
            paths = []

            def plan(database, output, **kwargs):
                with output.open("x") as stream:
                    stream.write("new plan")
                paths.append(output)
                return {"selected": ["job"]}

            with mock.patch.object(canary, "verified_card_count", return_value=0), mock.patch.object(
                canary, "proposed_count", side_effect=[1, 0, 1, 0]
            ), mock.patch.object(canary, "drain_implementation"), mock.patch.object(
                canary.GLOBAL, "plan", side_effect=plan
            ), mock.patch.object(canary.GLOBAL, "activate"):
                for _ in range(2):
                    canary.frontload_horizon(state / "queue.sqlite", "a" * 40, state, state / "slots", 2, 2, 2, None, lambda *_: None)
            self.assertEqual(len(set(paths)), 2)
            self.assertTrue(all(path.is_file() for path in paths))
            self.assertEqual(old.read_text(), "old immutable plan")

    def setUp(self) -> None:
        # Tiny synthetic repositories do not exercise production cache sizing.
        patcher = mock.patch("card_agent_resources.shutil.disk_usage", return_value=mock.Mock(free=64 * 1024 ** 3))
        patcher.start()
        self.addCleanup(patcher.stop)
        for module, name in ((canary, "review_foundations"), (canary.BUILDER, "review_epoch"), (canary.BUILDER, "require_delivery_review")):
            review = mock.patch.object(module, name, return_value={"test_only": True})
            review.start()
            self.addCleanup(review.stop)

    def test_review_timeout_shutdown_and_canary_restart_reuse_the_same_epoch(self):
        self.check_review_restart(False)

    def test_refused_review_cannot_restart_with_a_fresh_epoch_or_lineage(self):
        self.check_review_restart(True)

    def check_review_restart(self, refuse):
        import card_agent_semantic_gate as semantic
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            candidate = helpers.seed_candidate(database, root, repo, base, helpers.job("DRK", "a", helpers.ORACLES[0], "cards/a.txt"))
            helpers.builder.git(repo, *("checkout", "--quiet", "--detach", base))
            seed_frozen_review(database, root, base)
            seen = []
            def stage_runner(command, cwd, log, stage):
                seen.append(stage)
                return {"stage": stage, "status": "passed", "elapsed_seconds": len(seen)}
            original_wait = semantic.require_review
            with mock.patch.object(canary.BUILDER, "materialize_snapshots"), mock.patch.object(
                canary.BUILDER, "review_epoch", side_effect=semantic.review_epoch
            ), mock.patch.object(semantic, "require_review", side_effect=lambda *args: original_wait(*args, timeout=0)):
                for number in range(3):
                    store.set_leasing_paused(database, False, "")
                    result = canary.run_canary(
                        database, "arn-atq-review", base, root / "state", root / "slots", root / f"canary-{number}.json",
                        repo=repo, publication_ref=base, target_epochs=1, max_cards=1,
                        command_runner=lambda *_: None, validation_runner=lambda *_: None, build_stage_runner=stage_runner,
                    )
                    self.assertEqual(result["status"], "failed")
                    self.assertIn("explicit disposition" if refuse and number == 2 else
                                  "refused" if refuse and number == 1 else "remains pending", result["reason"])
                    with store.connect(database) as db:
                        self.assertIsNone(db.execute("SELECT lease_authority FROM queue_control").fetchone()[0])
                        self.assertTrue(store.leasing_paused(db))
                        if refuse and number == 0:
                            db.execute("UPDATE jobs SET status='refused', result_json='{}' WHERE kind='semantic-review'")
            self.assertEqual(seen, [f"focused:{candidate}", "consolidation", "publication",
                                    "test-inventory", "test-budget-policy", "characterization"])
            with store.connect(database) as db:
                self.assertEqual(db.execute("SELECT COUNT(*) FROM epochs").fetchone()[0], 1)
                self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE kind='semantic-review'").fetchone()[0], 1)
                self.assertEqual(db.execute("SELECT COUNT(*) FROM canary_epochs").fetchone()[0], 2 if refuse else 3)
                self.assertEqual(db.execute("SELECT COUNT(*) FROM epoch_candidates").fetchone()[0], 1)

    def test_classified_selection_is_bounded_by_card_count(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            candidate_ids = [
                helpers.seed_candidate(
                    database,
                    root,
                    repo,
                    base,
                    helpers.job(
                        set_code,
                        name,
                        oracle_id,
                        f"cards/{name}.txt",
                    ),
                )
                for set_code, name, oracle_id in (
                    ("DRK", "alpha", helpers.ORACLES[0]),
                    ("FEM", "beta", helpers.ORACLES[1]),
                    (
                        "HML",
                        "gamma",
                        "33333333-3333-4333-8333-333333333333",
                    ),
                )
            ]
            entries = [
                {"candidate_id": candidate_id, "disposition": "replayable"}
                for candidate_id in candidate_ids
            ]

            selected = canary.select_classified_candidates(
                database, base, entries, 2
            )

            self.assertEqual(
                [entry["candidate_id"] for entry in selected], candidate_ids[:2]
            )

    def test_explicit_executor_pin_keeps_the_exact_reviewed_source_base(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            helpers.seed_candidate(database, root, repo, base, helpers.job("DRK", "a", helpers.ORACLES[0], "cards/a.txt"))
            helpers.builder.git(repo, *("checkout", "--quiet", "--detach", base))
            helpers.builder.git(repo, *("commit", "--allow-empty", "-qm", "Pin workflow tools"))
            workflow = helpers.builder.git(repo, *("rev-parse", "HEAD"))
            seed_frozen_review(database, root, base)
            kwargs = dict(repo=repo, publication_ref=base, target_epochs=1, max_cards=1,
                          command_runner=lambda *_: None, validation_runner=lambda *_: None,
                          build_stage_runner=lambda _c, _w, _l, stage: {"stage": stage, "status": "passed"})
            def run(pin):
                return canary.run_canary(database, "arn-atq-review", base, root / "state", root / "slots",
                                         root / "canary.json", workflow_commit=pin, **kwargs)
            for pin in (None, "a" * 40):
                with self.assertRaisesRegex(ValueError, "exact base"):
                    run(pin)
            with self.assertRaisesRegex(ValueError, "exact workflow"):
                run("HEAD")
            (repo / "dirty.txt").write_text("unfinished tools")
            with self.assertRaisesRegex(ValueError, "not clean"):
                run(workflow)
            (repo / "dirty.txt").unlink()
            with mock.patch.object(canary.BUILDER, "materialize_snapshots"):
                result = run(workflow)
            self.assertEqual(result["status"], "ready-for-publication", result["reason"])
            self.assertEqual(result["initial_base"], base)
            self.assertEqual(result["workflow_commit"], workflow)

    def test_two_epochs_chain_without_intervention_or_worktree_leaks(self) -> None:
        self.check_two_epochs(False)

    def test_second_epoch_review_restart_retains_first_delivery(self):
        self.check_two_epochs(True)

    def test_owner_approved_workflow_upgrade_retains_first_delivery(self):
        self.check_two_epochs(True, upgrade=True)

    def check_two_epochs(self, restart, upgrade=False):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            candidates = [
                helpers.seed_candidate(
                    database, root, repo, base,
                    helpers.job("DRK", "alpha", helpers.ORACLES[0], "cards/a.txt"),
                ),
                helpers.seed_candidate(
                    database, root, repo, base,
                    helpers.job("FEM", "beta", helpers.ORACLES[1], "cards/b.txt"),
                ),
            ]
            subprocess.run(
                ("git", "checkout", "--quiet", "--detach", base),
                cwd=repo,
                check=True,
            )
            seed_frozen_review(database, root, base)
            commands = []
            authorities = []

            def command_runner(command, _cwd):
                commands.append(command)
                authorities.append(os.environ.get("VIZIER_CARD_QUEUE_AUTHORITY"))
                if command[1] == str(canary.CLEANUP):
                    connection = store.connect(database)
                    with connection:
                        connection.execute(
                            "UPDATE candidates SET created_at=?, updated_at=? WHERE id=?",
                            (store.now(), store.now(), candidates[1]),
                        )
                    connection.close()

            def validation_runner(database, _state, _slots, _workers, _runner):
                connection = store.connect(database)
                with connection:
                    jobs = connection.execute(
                        "SELECT id FROM jobs WHERE status='candidate-unverified'"
                    ).fetchall()
                    for job in jobs:
                        candidate = connection.execute(
                            "SELECT id, commit_hash, bundle_digest FROM candidates "
                            "WHERE job_id=? AND status='unverified' ORDER BY generation DESC LIMIT 1",
                            (job["id"],),
                        ).fetchone()
                        connection.execute(
                            "UPDATE candidates SET status='verified' WHERE id=?", (candidate["id"],)
                        )
                        connection.execute(
                            "UPDATE jobs SET status='verified-candidate', verification_json=? "
                            "WHERE id=?",
                            (
                                store.canonical_json({
                                    "status": "passed",
                                    "candidate_commit": candidate["commit_hash"],
                                    "bundle_sha256": candidate["bundle_digest"],
                                }),
                                job["id"],
                            ),
                        )
                connection.close()

            def stage_runner(_command, _cwd, _log, stage):
                return {"stage": stage, "status": "passed", "time_instructions_retired": 1}

            seen = []
            previous_stage_runner = stage_runner
            def stage_runner(command, cwd, log, stage):
                seen.append(stage)
                return previous_stage_runner(command, cwd, log, stage)

            import card_agent_semantic_gate as semantic
            review_calls = []
            def review_epoch(*args):
                review_calls.append(args[1]["id"])
                if restart and len(review_calls) == 2:
                    raise semantic.ReviewPending("second epoch review remains pending")
                return {"test_only": True}

            with mock.patch.object(canary.BUILDER, "materialize_snapshots"), mock.patch.object(
                canary.BUILDER, "review_epoch", side_effect=review_epoch
            ):
                report = canary.run_canary(
                    database,
                    "arn-atq-review",
                    base,
                    root / "state",
                    root / "slots",
                    root / "canary.json",
                    repo=repo,
                    publication_ref=base,
                    target_epochs=2,
                    max_cards=1,
                    workers=2,
                    validators=1,
                    refresh_workers=1,
                    command_runner=command_runner,
                    validation_runner=validation_runner,
                    build_stage_runner=stage_runner,
                )
                if restart:
                    self.assertEqual(report["status"], "failed", report["reason"])
                    self.assertEqual(report["completed_epochs"], 1)
                    first = report
                    workflow = base
                    if upgrade:
                        import card_agent_workflow_upgrade
                        (repo / "scripts").mkdir(exist_ok=True)
                        (repo / "scripts/fix.py").write_text("# approved executor fix\n")
                        helpers.run(("git", "add", "."), repo)
                        helpers.run(("git", "commit", "-qm", "Fix executor"), repo)
                        workflow = helpers.output(("git", "rev-parse", "HEAD"), repo)
                        card_agent_workflow_upgrade.approve(
                            database, first["canary_id"], workflow, repo, root / "upgrade.json", "owner", "Workflow repair")
                    store.set_leasing_paused(database, False, "")
                    report = canary.run_canary(
                        database, "arn-atq-review", base, root / "state", root / "slots", root / "restart.json",
                        repo=repo, publication_ref=base, target_epochs=2, max_cards=1,
                        workers=2, validators=1, refresh_workers=1,
                        workflow_commit=workflow,
                        command_runner=command_runner, validation_runner=validation_runner, build_stage_runner=stage_runner,
                    )
                    self.assertEqual(report["status"], "ready-for-publication", report["reason"])
                    self.assertEqual(report["resumed_from"], first["canary_id"])
                    self.assertEqual(report["resumed_epochs"], 1)
                    self.assertEqual(report["epochs"][0], first["epochs"][0])
                    self.assertEqual(report["completed_epochs"], 2)
                    self.assertEqual(seen.count("publication"), 2)
                    self.assertEqual(seen.count("consolidation"), 2)
                    self.assertEqual(len(set(review_calls)), 2)
                    self.assertIsNone(report["performance"]["cards_per_hour"])
                    with store.connect(database) as db:
                        self.assertEqual(db.execute("SELECT COUNT(*) FROM epochs").fetchone()[0], 2)
                    return

            self.assertEqual(report["status"], "ready-for-publication", report["reason"])
            self.assertEqual(report["completed_epochs"], 2)
            self.assertEqual(report["manual_interventions"], 0)
            self.assertEqual(report["performance"]["cards"], 2)
            self.assertEqual(
                report["performance"]["throughput_scope"],
                "queue-start-to-green-delivery-v1",
            )
            self.assertEqual(report["performance"]["fresh_cards"], 1)
            self.assertEqual(report["performance"]["preexisting_cards"], 1)
            self.assertGreater(report["performance"]["cards_per_hour"], 0)
            self.assertGreater(report["performance"]["delivered_cards_per_hour"], 0)
            self.assertEqual(report["performance"]["gate_instructions_retired"], 14)
            self.assertEqual(report["performance"]["git_replay_count"], 1)
            self.assertGreaterEqual(report["performance"]["git_replay_seconds"], 0)
            self.assertEqual(report["performance"]["absorbed_candidate_count"], 0)
            self.assertGreaterEqual(
                report["performance"]["deterministic_update_seconds"], 0
            )
            self.assertEqual(
                {candidate for entry in report["epochs"] for candidate in entry["candidate_ids"]},
                {candidates[0], f"{helpers.job('FEM', 'beta', helpers.ORACLES[1], 'cards/b.txt')['job_id']}:g2"},
            )
            self.assertEqual(len(commands), 2)
            self.assertEqual(commands[0], (str(repo.resolve() / "scripts/check-tools.sh"), "all"))
            self.assertIsNone(authorities[0])
            self.assertTrue(
                all(value and value.startswith("canary-") for value in authorities[1:])
            )
            self.assertFalse(any(path.name == "worktree" for path in root.rglob("worktree")))
            connection = store.connect(database)
            self.assertEqual(
                connection.execute("SELECT status FROM canary_runs").fetchone()[0],
                "ready-for-publication",
            )
            self.assertEqual(
                connection.execute("SELECT COUNT(*) FROM epochs WHERE status='completed'").fetchone()[0],
                2,
            )
            self.assertIsNone(
                connection.execute(
                    "SELECT lease_authority FROM queue_control WHERE singleton=1"
                ).fetchone()[0]
            )
            self.assertEqual(
                connection.execute("SELECT COUNT(*) FROM jobs WHERE status='promoted'").fetchone()[0],
                2,
            )
            connection.close()

    def test_canary_rejects_an_unfrozen_review(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            seed_frozen_review(database, root, base, status="reviewed")
            with self.assertRaisesRegex(ValueError, "frozen workflow retrospective"):
                canary.run_canary(
                    database,
                    "arn-atq-review",
                    base,
                    root / "state",
                    root / "slots",
                    root / "canary.json",
                    repo=repo,
                    publication_ref=base,
                    target_epochs=1,
                    command_runner=lambda *_: None,
                )

    def test_low_disk_rejects_canary_before_acquiring_authority(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            seed_frozen_review(database, root, base)
            with mock.patch("card_agent_resources.shutil.disk_usage", return_value=mock.Mock(free=0)), mock.patch.object(
                canary, "start_canary"
            ) as start:
                with self.assertRaisesRegex(subprocess.CalledProcessError, "operational:capacity"):
                    canary.run_canary(
                        database, "arn-atq-review", base, root / "state", root / "slots",
                        root / "canary.json", repo=repo, publication_ref=base, target_epochs=1,
                        command_runner=lambda *_: None,
                    )
            start.assert_not_called()
            self.assertFalse((root / "canary.json").exists())

    def test_real_tool_failure_rejects_canary_before_acquiring_authority(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            check = repo / "scripts/check-tools.sh"
            check.parent.mkdir()
            check.write_text(
                '#!/bin/sh\nprintf "%s\\n" "$1" "$PWD" > tool-preflight.txt\nexit 37\n',
                encoding="utf-8",
            )
            check.chmod(0o755)
            subprocess.run(("git", "add", "scripts"), cwd=repo, check=True)
            subprocess.run(("git", "commit", "--quiet", "-m", "Add tool fixture"), cwd=repo, check=True)
            base = subprocess.check_output(("git", "rev-parse", "HEAD"), cwd=repo, text=True).strip()
            database = root / "queue.sqlite"
            seed_frozen_review(database, root, base)

            def real_preflight(command, cwd):
                self.assertEqual(command, (str(check.resolve()), "all"))
                canary.require_tools(cwd)

            with mock.patch.object(canary, "start_canary") as start:
                with self.assertRaisesRegex(subprocess.CalledProcessError, "operational:toolchain"):
                    canary.run_canary(
                        database, "arn-atq-review", base, root / "state", root / "slots",
                        root / "canary.json", repo=repo, publication_ref=base, target_epochs=1,
                        command_runner=real_preflight,
                    )
            start.assert_not_called()
            self.assertEqual((repo / "tool-preflight.txt").read_text().splitlines(), ["all", str(repo.resolve())])
            self.assertFalse((root / "canary.json").exists())
            connection = store.connect(database)
            self.assertEqual(connection.execute("SELECT COUNT(*) FROM canary_runs").fetchone()[0], 0)
            self.assertIsNone(connection.execute("SELECT lease_authority FROM queue_control").fetchone()[0])
            connection.close()
            check.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
            with mock.patch("card_agent_sandbox.require_sandbox"):
                canary.require_tools(repo)
            check.unlink()
            with self.assertRaisesRegex(subprocess.CalledProcessError, "operational:toolchain"):
                canary.require_tools(repo)

    def test_canary_rejects_a_base_after_the_analyzed_rebase(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            seed_frozen_review(database, root, base)
            (repo / "README.md").write_text("later\n", encoding="utf-8")
            subprocess.run(("git", "commit", "-am", "later", "--quiet"), cwd=repo, check=True)
            later = subprocess.run(
                ("git", "rev-parse", "HEAD"), cwd=repo, check=True,
                text=True, stdout=subprocess.PIPE,
            ).stdout.strip()

            with self.assertRaisesRegex(ValueError, "exact analyzed Dark rebase"):
                canary.run_canary(
                    database,
                    "arn-atq-review",
                    later,
                    root / "state",
                    root / "slots",
                    root / "canary.json",
                    repo=repo,
                    publication_ref=later,
                    target_epochs=1,
                    command_runner=lambda *_: None,
                )

    def test_canary_rejects_changed_review_evidence(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            seed_frozen_review(database, root, base)
            (root / "review.json").write_text("changed\n", encoding="utf-8")

            with self.assertRaisesRegex(ValueError, "workflow review artifact is absent or changed"):
                canary.run_canary(
                    database,
                    "arn-atq-review",
                    base,
                    root / "state",
                    root / "slots",
                    root / "canary.json",
                    repo=repo,
                    publication_ref=base,
                    target_epochs=1,
                    command_runner=lambda *_: None,
                )

    def test_canary_rejects_a_review_without_both_delivery_sets(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            seed_frozen_review(database, root, base, sets=("ARN",))

            with self.assertRaisesRegex(ValueError, "missing required sets: ATQ"):
                canary.run_canary(
                    database,
                    "arn-atq-review",
                    base,
                    root / "state",
                    root / "slots",
                    root / "canary.json",
                    repo=repo,
                    publication_ref=base,
                    target_epochs=1,
                    command_runner=lambda *_: None,
                )

    def test_failed_refresh_does_not_block_an_unrelated_second_epoch(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            alpha = helpers.job("DRK", "alpha", helpers.ORACLES[0], "cards/a.txt")
            beta = helpers.job(
                "FEM",
                "beta",
                helpers.ORACLES[1],
                "cards/b.txt",
            )
            beta["claims"]["source_domains"] = ["compiler.alpha"]
            beta = helpers.contract.parse_job(beta)
            gamma = helpers.job(
                "HML",
                "gamma",
                "33333333-3333-4333-8333-333333333333",
                "cards/c.txt",
            )
            alpha_id = helpers.seed_candidate(database, root, repo, base, alpha)
            beta_id = helpers.seed_candidate(database, root, repo, base, beta)
            gamma_id = helpers.seed_candidate(database, root, repo, base, gamma)
            subprocess.run(
                ("git", "checkout", "--quiet", "--detach", base),
                cwd=repo,
                check=True,
            )
            seed_frozen_review(database, root, base)

            def command_runner(command, _cwd):
                if command == (str(repo.resolve() / "scripts/check-tools.sh"), "all"):
                    return
                if command[1] == str(canary.CLEANUP):
                    connection = store.connect(database)
                    with connection:
                        connection.execute(
                            "UPDATE candidates SET created_at=?, updated_at=? WHERE id=?",
                            (store.now(), store.now(), gamma_id),
                        )
                    connection.close()
                    return
                if command[1] == str(canary.REFRESH_LAUNCH):
                    connection = store.connect(database)
                    with connection:
                        connection.execute(
                            "UPDATE refresh_requests SET status='failed', retry_count=1, "
                            "failure_reason='fixture', updated_at=? WHERE status='pending'",
                            (store.now(),),
                        )
                    connection.close()
                    raise subprocess.CalledProcessError(4, command)
                raise AssertionError(f"unexpected command: {command}")

            def validation_runner(database, _state, _slots, _workers, _runner):
                connection = store.connect(database)
                with connection:
                    rows = connection.execute(
                        "SELECT j.id AS job_id, c.id AS candidate_id, c.commit_hash, "
                        "c.bundle_digest FROM jobs j JOIN candidates c ON c.job_id=j.id "
                        "WHERE j.status='candidate-unverified' AND c.status='unverified'"
                    ).fetchall()
                    for row in rows:
                        connection.execute(
                            "UPDATE candidates SET status='verified' WHERE id=?",
                            (row["candidate_id"],),
                        )
                        connection.execute(
                            "UPDATE jobs SET status='verified-candidate', verification_json=? "
                            "WHERE id=?",
                            (
                                store.canonical_json(
                                    {
                                        "status": "passed",
                                        "candidate_commit": row["commit_hash"],
                                        "bundle_sha256": row["bundle_digest"],
                                    }
                                ),
                                row["job_id"],
                            ),
                        )
                connection.close()

            def stage_runner(_command, _cwd, _log, stage):
                return {
                    "stage": stage,
                    "status": "passed",
                    "time_instructions_retired": 1,
                }

            with mock.patch.object(canary.BUILDER, "materialize_snapshots"):
                report = canary.run_canary(
                    database,
                    "arn-atq-review",
                    base,
                    root / "state",
                    root / "slots",
                    root / "canary.json",
                    repo=repo,
                    publication_ref=base,
                    target_epochs=2,
                    max_cards=1,
                    workers=2,
                    validators=1,
                    refresh_workers=1,
                    command_runner=command_runner,
                    validation_runner=validation_runner,
                    build_stage_runner=stage_runner,
                )

            self.assertEqual(report["status"], "ready-for-publication", report["reason"])
            self.assertEqual(report["completed_epochs"], 2)
            self.assertIn(alpha_id, report["epochs"][0]["candidate_ids"])
            self.assertNotIn(beta_id, report["epochs"][1]["candidate_ids"])
            self.assertEqual(report["queue"]["refreshes"], [{"status": "failed", "count": 1}])
            connection = store.connect(database)
            self.assertEqual(
                connection.execute(
                    "SELECT COUNT(*) FROM jobs WHERE status='promoted'"
                ).fetchone()[0],
                2,
            )
            self.assertEqual(
                connection.execute(
                    "SELECT status FROM jobs WHERE id=?", (beta["job_id"],)
                ).fetchone()[0],
                "needs_review",
            )
            self.assertEqual(
                connection.execute(
                    "SELECT status FROM candidates WHERE id=?", (beta_id,)
                ).fetchone()[0],
                "refresh-failed",
            )
            connection.close()

    def test_next_run_resumes_retained_work_without_old_report(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            job = helpers.job(
                "DRK", "waiting", helpers.ORACLES[0], "cards/waiting.txt"
            )
            candidate_id = helpers.seed_candidate(
                database, root, repo, base, job
            )
            stale_job = helpers.job(
                "FEM", "stale", helpers.ORACLES[1], "cards/stale.txt"
            )
            stale_candidate_id = helpers.seed_candidate(
                database, root, repo, base, stale_job
            )
            subprocess.run(
                ("git", "checkout", "--quiet", "--detach", base),
                cwd=repo,
                check=True,
            )
            (repo / "README.md").write_text("next base\n", encoding="utf-8")
            subprocess.run(
                ("git", "commit", "--quiet", "-am", "next base"),
                cwd=repo,
                check=True,
            )
            new_base = subprocess.run(
                ("git", "rev-parse", "HEAD"),
                cwd=repo,
                check=True,
                text=True,
                stdout=subprocess.PIPE,
            ).stdout.strip()
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE candidates SET status='replayable' WHERE id=?",
                    (candidate_id,),
                )
                connection.execute(
                    "UPDATE candidates SET status='semantic-stale' WHERE id=?",
                    (stale_candidate_id,),
                )
                connection.execute(
                    "INSERT INTO epochs(id, epoch_number, status, base_commit, "
                    "source_digests_json, integration_head, delivery_commit, "
                    "workflow_versions_json, created_at, updated_at) "
                    "VALUES('epoch-0001', 1, 'completed', ?, '{}', ?, ?, '{}', ?, ?)",
                    (base, new_base, new_base, store.now(), store.now()),
                )
                connection.execute(
                    "INSERT INTO epoch_candidates(epoch_id, candidate_id, position, "
                    "disposition) VALUES('epoch-0001', ?, 0, 'replayable')",
                    (candidate_id,),
                )
                connection.execute(
                    "INSERT INTO epoch_candidates(epoch_id, candidate_id, position, "
                    "disposition) VALUES('epoch-0001', ?, 1, 'semantic-stale')",
                    (stale_candidate_id,),
                )
            connection.close()

            def runner(command, _cwd):
                self.assertEqual(command[1], str(canary.REFRESH_LAUNCH))
                connection = store.connect(database)
                with connection:
                    connection.execute(
                        "UPDATE refresh_requests SET status='failed', retry_count=1, "
                        "failure_reason='fixture', updated_at=? WHERE status='pending'",
                        (store.now(),),
                    )
                connection.close()
                raise subprocess.CalledProcessError(4, command)

            def validate(database, _state, _slots, _workers, _runner):
                connection = store.connect(database)
                with connection:
                    replayed = connection.execute(
                        "SELECT id FROM candidates WHERE job_id=? AND status='unverified'",
                        (job["job_id"],),
                    ).fetchone()
                    connection.execute(
                        "UPDATE candidates SET status='verified' WHERE id=?",
                        (replayed["id"],),
                    )
                    connection.execute(
                        "UPDATE jobs SET status='verified-candidate' WHERE id=?",
                        (job["job_id"],),
                    )
                connection.close()

            reports = canary.resume_classified_waiting(
                database,
                new_base,
                root / "state",
                root / "slots",
                repo,
                1,
                1,
                2,
                runner,
                validate,
            )

            self.assertEqual(len(reports), 1)
            self.assertEqual(reports[0]["disposition"], "replayed")
            connection = store.connect(database)
            replayed = connection.execute(
                "SELECT status, base_commit FROM candidates "
                "WHERE job_id=? ORDER BY generation DESC LIMIT 1",
                (job["job_id"],),
            ).fetchone()
            replay_count = connection.execute(
                "SELECT replay_count FROM epoch_candidates "
                "WHERE epoch_id='epoch-0001' AND candidate_id=?",
                (candidate_id,),
            ).fetchone()[0]
            refresh_row = connection.execute(
                "SELECT status, retry_count FROM refresh_requests WHERE job_id=?",
                (stale_job["job_id"],),
            ).fetchone()
            stale_job_status = connection.execute(
                "SELECT status FROM jobs WHERE id=?", (stale_job["job_id"],)
            ).fetchone()[0]
            stale_candidate_status = connection.execute(
                "SELECT status FROM candidates WHERE id=?", (stale_candidate_id,)
            ).fetchone()[0]
            connection.close()
            self.assertEqual(dict(replayed), {"status": "verified", "base_commit": new_base})
            self.assertEqual(replay_count, 1)
            self.assertEqual(dict(refresh_row), {"status": "failed", "retry_count": 1})
            self.assertEqual(stale_job_status, "needs_review")
            self.assertEqual(stale_candidate_status, "refresh-failed")

    def test_refresh_generation_limit_does_not_launch_or_abort_canary(self) -> None:
        row = {
            "epoch_id": "epoch-0001",
            "candidate_id": "candidate-one",
            "disposition": "semantic-stale",
            "refresh_id": None,
        }
        terminal = {
            "refresh_id": None,
            "candidate_id": "candidate-one",
            "status": "needs-review",
            "reason": "refresh-generation-limit",
        }
        validate = mock.Mock()
        with (
            tempfile.TemporaryDirectory() as directory,
            mock.patch.object(
                canary, "resumable_classifications", return_value=[row]
            ),
            mock.patch.object(
                canary, "select_classified_candidates", return_value=[row]
            ),
            mock.patch.object(canary, "record_waiting_selection"),
            mock.patch.object(canary.REFRESH, "enqueue", return_value=terminal),
            mock.patch.object(canary, "run_refreshes_for_epoch") as run_refreshes,
        ):
            root = Path(directory)
            reports = canary.resume_classified_waiting(
                root / "queue.sqlite",
                "a" * 40,
                root / "state",
                root / "slots",
                root / "repo",
                1,
                1,
                2,
                mock.sentinel.runner,
                validate,
            )

        self.assertEqual(reports, [terminal])
        run_refreshes.assert_not_called()
        validate.assert_called_once()

    def test_manual_interventions_come_from_applied_operator_requests(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            seed_frozen_review(database, root, base)
            canary_id = canary.start_canary(
                database,
                {
                    "review_id": "arn-atq-review",
                    "base_commit": base,
                    "target_epochs": 1,
                },
            )
            stamp = store.now()
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "INSERT INTO remote_operator_requests(remote_request_id, "
                    "idempotency_key, action, target_type, target_id, payload_json, "
                    "actor, remote_created_at, status, result_json, imported_at, "
                    "applied_at) VALUES('request-1', 'key-1', 'pause', 'queue', "
                    "'global', '{}', 'operator', ?, 'applied', '{}', ?, ?)",
                    (stamp, stamp, stamp),
                )
            connection.close()

            interventions = canary.manual_interventions(database, canary_id)

            self.assertEqual(len(interventions), 1)
            self.assertEqual(interventions[0]["action"], "pause")
            self.assertGreaterEqual(
                interventions[0]["request_latency_seconds"], 0
            )

    def test_terminal_editor_failure_does_not_discard_other_completed_work(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            candidate_id = helpers.seed_candidate(
                database,
                root,
                repo,
                base,
                helpers.job("DRK", "alpha", helpers.ORACLES[0], "cards/a.txt"),
            )
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE jobs SET status='queued' WHERE id=("
                    "SELECT job_id FROM candidates WHERE id=?)",
                    (candidate_id,),
                )
            connection.close()

            def runner(command, _cwd):
                connection = store.connect(database)
                with connection:
                    connection.execute(
                        "UPDATE jobs SET status='failed', failure_reason='fixture' "
                        "WHERE status='queued'"
                    )
                connection.close()
                raise subprocess.CalledProcessError(4, command)

            canary.drain_implementation(database, root / "state", 1, runner)

            connection = store.connect(database)
            self.assertEqual(
                connection.execute(
                    "SELECT status FROM jobs WHERE id=("
                    "SELECT job_id FROM candidates WHERE id=?)",
                    (candidate_id,),
                ).fetchone()[0],
                "failed",
            )
            connection.close()

    def test_terminal_validation_failure_does_not_discard_other_verified_work(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            candidate_id = helpers.seed_candidate(
                database,
                root,
                repo,
                base,
                helpers.job("DRK", "alpha", helpers.ORACLES[0], "cards/a.txt"),
            )
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE jobs SET status='candidate-unverified' WHERE id=("
                    "SELECT job_id FROM candidates WHERE id=?)",
                    (candidate_id,),
                )
                connection.execute(
                    "UPDATE candidates SET status='unverified' WHERE id=?",
                    (candidate_id,),
                )
            connection.close()

            def runner(command, _cwd):
                connection = store.connect(database)
                with connection:
                    connection.execute(
                        "UPDATE jobs SET status='verification-failed', "
                        "failure_reason='fixture' WHERE status='candidate-unverified'"
                    )
                    connection.execute(
                        "UPDATE candidates SET status='verification-failed' WHERE id=?",
                        (candidate_id,),
                    )
                connection.close()
                raise subprocess.CalledProcessError(4, command)

            canary.default_validation_runner(
                database,
                root / "state",
                root / "slots",
                1,
                runner,
            )

            connection = store.connect(database)
            self.assertEqual(
                connection.execute(
                    "SELECT status FROM jobs WHERE id=("
                    "SELECT job_id FROM candidates WHERE id=?)",
                    (candidate_id,),
                ).fetchone()[0],
                "verification-failed",
            )
            connection.close()

    def test_failed_epoch_is_not_left_building(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            helpers.seed_candidate(
                database, root, repo, base,
                helpers.job("DRK", "alpha", helpers.ORACLES[0], "cards/a.txt"),
            )
            subprocess.run(
                ("git", "checkout", "--quiet", "--detach", base),
                cwd=repo,
                check=True,
            )
            seed_frozen_review(database, root, base)

            def failing_stage(_command, _cwd, _log, stage):
                error = subprocess.CalledProcessError(1, ["deliberate-failure"])
                error.stage_metrics = {
                    "stage": stage,
                    "status": "failed",
                    "returncode": 1,
                    "output": "deliberate failure",
                }
                raise error

            with mock.patch.object(canary.BUILDER, "materialize_snapshots"):
                report = canary.run_canary(
                    database,
                    "arn-atq-review",
                    base,
                    root / "state",
                    root / "slots",
                    root / "canary.json",
                    repo=repo,
                    publication_ref=base,
                    target_epochs=1,
                    max_cards=1,
                    workers=1,
                    validators=1,
                    refresh_workers=1,
                    command_runner=lambda *_: None,
                    validation_runner=lambda *_: None,
                    build_stage_runner=failing_stage,
                )

            self.assertEqual(report["status"], "failed")
            connection = store.connect(database)
            self.assertEqual(
                connection.execute("SELECT status FROM canary_runs").fetchone()[0],
                "failed",
            )
            self.assertEqual(
                connection.execute("SELECT status FROM canary_epochs").fetchone()[0],
                "failed",
            )
            connection.close()

    def test_abandon_preserves_candidates_and_closes_frozen_epoch(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = helpers.create_repo(root / "repo")
            database = root / "queue.sqlite"
            candidate_id = helpers.seed_candidate(
                database, root, repo, base,
                helpers.job("DRK", "alpha", helpers.ORACLES[0], "cards/a.txt"),
            )
            seed_frozen_review(database, root, base)
            config = {
                "review_id": "arn-atq-review",
                "base_commit": base,
                "target_epochs": 1,
            }
            canary_id = canary.start_canary(database, config)
            manifest = canary.EPOCH.freeze_epoch(
                database,
                base,
                {"planner": "v2", "prompt": "v6", "validator": "v2"},
                root / "epoch.json",
                candidate_ids=[candidate_id],
                max_cards=1,
            )
            canary.record_canary_epoch(
                database, canary_id, 1, manifest["epoch_id"]
            )
            store.set_leasing_paused(database, True, "recover crashed canary")
            state_tool = helpers.builder.load_script("canary_backup_test", SCRIPTS / "card-agent-state.py")
            with self.assertRaisesRegex(ValueError, "stopped canaries and epoch builds"):
                state_tool.backup(database, root / "state", root / "backup")
            self.assertFalse((root / "backup").exists())

            result = canary.abandon_canary(
                database,
                canary_id,
                root / "state",
                "coordinator process exited",
                repo,
            )

            self.assertEqual(result["status"], "failed")
            connection = store.connect(database)
            self.assertEqual(
                connection.execute("SELECT status FROM canary_runs").fetchone()[0],
                "failed",
            )
            self.assertEqual(
                connection.execute("SELECT status FROM epochs").fetchone()[0],
                "abandoned",
            )
            self.assertEqual(
                connection.execute(
                    "SELECT disposition FROM epoch_candidates"
                ).fetchone()[0],
                "abandoned",
            )
            self.assertEqual(
                connection.execute(
                    "SELECT status FROM candidates WHERE id=?", (candidate_id,)
                ).fetchone()[0],
                "verified",
            )
            connection.close()
            state_tool.backup(database, root / "state", root / "backup")


def seed_frozen_review(
    database: Path,
    root: Path,
    base: str,
    *,
    status: str = "frozen",
    sets: tuple[str, ...] = ("ARN", "ATQ"),
) -> None:
    evidence = root / "review.json"
    evidence.write_text(
        json.dumps(
            {
                "contract": "card-agent-retrospective-v1",
                "schema_version": 1,
                "review_id": "arn-atq-review",
                "measurements": {
                    "throughput": {
                        "verified_cards": 1,
                        "elapsed_seconds": 3600,
                        "manual_intervention_seconds": 600,
                        "scope": "queue-start-to-green-delivery-v1",
                    }
                },
            }
        )
        + "\n",
        encoding="utf-8",
    )
    connection = store.connect(database)
    store.create_schema(connection)
    with connection:
        digest = store.register_artifact(connection, evidence, "application/json")
        connection.execute(
            "INSERT INTO workflow_reviews(id, start_commit, end_commit, review_digest, "
            "status, workflow_versions_json, created_at, updated_at) "
            "VALUES('arn-atq-review', ?, ?, ?, ?, ?, ?, ?)",
            (
                base, base, digest, status,
                json.dumps({"planner": "v2", "prompt": "v6", "validator": "v2"}),
                store.now(), store.now(),
            ),
        )
        connection.executemany(
            "INSERT INTO workflow_review_sets(review_id, set_code) VALUES('arn-atq-review', ?)",
            ((set_code,) for set_code in sets),
        )
        connection.execute(
            "INSERT INTO workflow_reconciliations(review_id, rebase_base_commit, "
            "dark_base_commit, dark_head_commit, rebased_commit, report_digest, "
            "measurements_json, created_at) VALUES('arn-atq-review', ?, ?, ?, ?, ?, "
            "'{}', ?)",
            (base, base, base, base, digest, store.now()),
        )
    connection.close()


if __name__ == "__main__":
    unittest.main()
