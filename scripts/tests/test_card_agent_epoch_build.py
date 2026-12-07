from __future__ import annotations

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
import card_agent_contract as contract
import card_agent_store as store
import card_agent_resources as resources
import card_evidence

BUILD_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_epoch_build_tests", SCRIPTS / "card-agent-epoch-build.py"
)
assert BUILD_SPEC is not None and BUILD_SPEC.loader is not None
builder = importlib.util.module_from_spec(BUILD_SPEC)
sys.modules[BUILD_SPEC.name] = builder
BUILD_SPEC.loader.exec_module(builder)

EPOCH_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_epoch_for_build_tests", SCRIPTS / "card_agent_epoch.py"
)
assert EPOCH_SPEC is not None and EPOCH_SPEC.loader is not None
epoch = importlib.util.module_from_spec(EPOCH_SPEC)
sys.modules[EPOCH_SPEC.name] = epoch
EPOCH_SPEC.loader.exec_module(epoch)


class CardAgentEpochBuildTests(unittest.TestCase):
    def setUp(self) -> None:
        patcher = mock.patch("card_agent_resources.shutil.disk_usage", return_value=mock.Mock(free=64 * 1024 ** 3))
        patcher.start()
        self.addCleanup(patcher.stop)
        review = mock.patch.object(builder, "review_epoch", return_value={"test_only": True})
        self.review_epoch = review.start()
        self.addCleanup(review.stop)
        acceptance = mock.patch.object(builder, "require_delivery_review")
        self.delivery_review = acceptance.start()
        self.addCleanup(acceptance.stop)

    def test_real_review_wait_restarts_from_identical_boundary_without_rebuilding(self):
        import card_agent_semantic_gate as semantic
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = create_repo(root / "repo")
            database = root / "queue.sqlite"
            candidate = seed_candidate(database, root, repo, base, job("DRK", "a", ORACLES[0], "cards/a.txt"))
            manifest = epoch.freeze_epoch(database, base, {"prompt": "test"}, root / "epoch.json", candidate_ids=[candidate], max_cards=2)
            original_wait = semantic.require_review
            self.review_epoch.side_effect = semantic.review_epoch
            seen = []
            def runner(command, cwd, log, stage):
                with store.connect(database) as db:
                    event = db.execute("SELECT payload_json FROM events WHERE event_type='epoch-build-step-started' ORDER BY id DESC LIMIT 1").fetchone()
                    self.assertEqual(json.loads(event[0])["step"], stage)
                seen.append(stage)
                return {"stage": stage, "status": "passed", "elapsed_seconds": len(seen)}
            with mock.patch.object(builder, "materialize_snapshots"), mock.patch.object(
                semantic, "require_review", side_effect=lambda *args: original_wait(*args, timeout=0)
            ):
                for number in range(3):
                    result = builder.build_epoch(database, manifest["epoch_id"], root / f"integration-{number}",
                        f"card-agent/epoch-resume-{number}", root / f"build-{number}.json", repo=repo, current_main=base, stage_runner=runner)
                    self.assertEqual(result["status"], "waiting-review", result["reason"])
            self.assertEqual(seen, [f"focused:{candidate}", "consolidation", "publication", "test-inventory", "test-budget-policy", "characterization"])
            with store.connect(database) as db:
                self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE kind='semantic-review'").fetchone()[0], 1)
                self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='review-boundary-retained'").fetchone()[0], 1)
                progress = [json.loads(row[0]) for row in db.execute(
                    "SELECT payload_json FROM events WHERE event_type='epoch-build-step-started'")]
                self.assertEqual(sum(p["step"] == "restore-checkpoint" for p in progress), 2)
                self.assertEqual(sum(p["step"] == "semantic-review" and p["mode"] == "review" for p in progress), 3)
            self.assertFalse(any(root.glob("integration-*")))

    def test_persistent_cache_link_is_ignored_and_never_published(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, _ = create_repo(root / "repo")
            (repo / ".gitignore").write_text((SCRIPTS.parent / ".gitignore").read_text())
            builder.git(repo, *("add", ".gitignore"))
            builder.git(repo, *("commit", "-m", "Use repository ignore rules"))
            base = builder.git(repo, *("rev-parse", "HEAD"))
            database = root / "queue.sqlite"
            candidate = seed_candidate(database, root, repo, base, job("DRK", "alpha", ORACLES[0], "cards/a.txt"))
            manifest = epoch.freeze_epoch(
                database, base, {"prompt": "test"}, root / "epoch.json", candidate_ids=[candidate], max_cards=2,
            )

            def runner(command, cwd, log, stage):
                self.assertTrue((cwd / "target").is_symlink())
                self.assertEqual(builder.git(cwd, *("ls-files", "--others", "--exclude-standard", "--", "target")), "")
                if stage == "publication":
                    (cwd / "publication.txt").write_text("generated publication\n")
                return {"stage": stage, "status": "passed"}

            with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_EPOCH_TARGET_DIR": str(root / "cache")}), mock.patch.object(builder, "materialize_snapshots"):
                result = builder.build_epoch(
                    database, manifest["epoch_id"], root / "integration", "card-agent/epoch-cache-ignore",
                    root / "build.json", repo=repo, current_main=base, stage_runner=runner,
                )
            self.assertEqual(result["status"], "ready", result["reason"])
            self.assertEqual(builder.git(repo, *("ls-tree", "--name-only", result["delivery_commit"], "--", "target")), "")
            self.assertEqual(builder.git(repo, *("show", f"{result['delivery_commit']}:publication.txt")), "generated publication")

    def test_timeout_records_metrics_without_bisecting_or_promoting(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = create_repo(root / "repo")
            database = root / "queue.sqlite"
            candidate = seed_candidate(
                database, root, repo, base, job("DRK", "alpha", ORACLES[0], "cards/a.txt")
            )
            manifest = epoch.freeze_epoch(
                database, base, {"prompt": "v6"}, root / "epoch.json",
                candidate_ids=[candidate], max_cards=2,
            )

            def runner(command, cwd, log, stage):
                if stage == "production-gate":
                    with mock.patch("card_agent_process.stage_timeout", return_value=1):
                        return builder.run_timed(
                            (sys.executable, "-c", "import time; print('started', flush=True); time.sleep(60)"),
                            cwd, log, stage,
                        )
                return {"stage": stage, "status": "passed"}

            with mock.patch.object(builder, "materialize_snapshots"), mock.patch.object(
                builder, "bisect_gate_failure"
            ) as bisect:
                report = builder.build_epoch(
                    database, manifest["epoch_id"], root / "integration",
                    "card-agent/epoch-test-timeout", root / "build.json",
                    repo=repo, current_main=base, stage_runner=runner,
                )
            bisect.assert_not_called()
            self.assertEqual(report["status"], "failed")
            self.assertIn("operational:timeout", report["reason"])
            self.assertIn("started", (root / "build.log").read_text())
            with store.connect(database) as connection:
                row = connection.execute(
                    "SELECT metrics_json FROM epoch_build_stages WHERE stage='production-gate'"
                ).fetchone()
                self.assertEqual(json.loads(row[0])["failure_kind"], "operational:timeout")
                self.assertEqual(connection.execute("SELECT status FROM candidates").fetchone()[0], "verified")

    def test_semantic_refusal_stops_before_production_gate(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = create_repo(root / "repo")
            database = root / "queue.sqlite"
            candidate = seed_candidate(database, root, repo, base, job("DRK", "a", ORACLES[0], "cards/a.txt"))
            manifest = epoch.freeze_epoch(database, base, {"prompt": "test"}, root / "epoch.json", candidate_ids=[candidate], max_cards=2)
            seen = []
            def runner(command, cwd, log, stage):
                seen.append(stage)
                return {"stage": stage, "status": "passed"}
            self.review_epoch.side_effect = ValueError("semantic review requires owner action")
            with mock.patch.object(builder, "materialize_snapshots"):
                result = builder.build_epoch(database, manifest["epoch_id"], root / "integration", "card-agent/epoch-review-refused",
                                             root / "build.json", repo=repo, current_main=base, stage_runner=runner)
            self.assertEqual(result["status"], "failed")
            self.assertIn("semantic review", result["reason"])
            self.assertNotIn("production-gate", seen)

    def test_unproved_characterization_stops_before_review_or_gate(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = create_repo(root / "repo")
            database = root / "queue.sqlite"
            candidate = seed_candidate(database, root, repo, base, job("DRK", "a", ORACLES[0], "cards/a.txt"))
            manifest = epoch.freeze_epoch(database, base, {"prompt": "test"}, root / "epoch.json", candidate_ids=[candidate], max_cards=2)
            seen = []

            def runner(command, cwd, log, stage):
                seen.append(stage)
                if stage == "characterization":
                    self.assertEqual(builder.git(cwd, *("status", "--porcelain")), "")
                    self.assertEqual(command[command.index("--base-commit") + 1], base)
                    raise subprocess.CalledProcessError(2, command)
                return {"stage": stage, "status": "passed"}

            with mock.patch.object(builder, "materialize_snapshots"):
                result = builder.build_epoch(database, manifest["epoch_id"], root / "integration",
                    "card-agent/epoch-unproved-hashes", root / "build.json", repo=repo,
                    current_main=base, stage_runner=runner)
            self.assertEqual(result["status"], "failed")
            self.review_epoch.assert_not_called()
            self.assertNotIn("production-gate", seen)
            self.assertEqual(seen[-1], "characterization")

    def test_delivery_bundle_failure_cannot_become_ready(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = create_repo(root / "repo")
            database = root / "queue.sqlite"
            candidate = seed_candidate(database, root, repo, base, job("DRK", "a", ORACLES[0], "cards/a.txt"))
            manifest = epoch.freeze_epoch(
                database, base, {"prompt": "test"}, root / "epoch.json", candidate_ids=[candidate], max_cards=2,
            )
            with mock.patch.object(builder, "materialize_snapshots"), mock.patch.object(
                builder, "retain_delivery_bundle", side_effect=OSError("bundle write failed"),
            ), mock.patch.object(builder, "bisect_gate_failure") as bisect:
                result = builder.build_epoch(
                    database, manifest["epoch_id"], root / "integration", "card-agent/epoch-bundle-fail",
                    root / "build.json", repo=repo, current_main=base,
                    stage_runner=lambda command, cwd, log, stage: {"stage": stage, "status": "passed"},
                )
            bisect.assert_not_called()
            self.assertEqual(result["status"], "failed")
            self.assertIn("bundle write failed", result["reason"])
            self.assertIsNone(result["delivery_bundle"])
            self.assertFalse((root / "integration").exists())
            with self.assertRaisesRegex(ValueError, "only a ready"):
                builder.accept_build(database, result["build_id"], repo)
            with store.connect(database) as connection:
                self.assertEqual(connection.execute("SELECT status FROM candidates").fetchone()[0], "verified")

    def test_real_timed_child_has_trusted_environment_on_linux_and_darwin(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            command = (
                sys.executable, "-c",
                "import os, runpy, sys; sys.path.insert(0, sys.argv[1]); "
                "tools=runpy.run_path(sys.argv[1]+'/card_agent_tools.py'); "
                "tools['claim_agent_check'](); print('trusted-child-passed')",
                str(SCRIPTS),
            )
            for platform in dict.fromkeys(("linux", sys.platform)):
                with self.subTest(platform=platform):
                    with (root / "stage.log").open("w+") as log:
                        with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_EXECUTOR": "0"}):
                            with mock.patch.object(
                                builder, "timed_command",
                                side_effect=lambda value: resources.timed_command(value, platform),
                            ):
                                metrics = builder.run_timed(command, root, log, "focused:test")
                        log.seek(0)
                        self.assertIn("trusted-child-passed", log.read())
                    self.assertEqual(metrics["status"], "passed")
            self.assertEqual(resources.timed_command(command, "linux"), command)

    def test_applied_prefix_is_scoped_to_set_through_the_real_child_boundary(self) -> None:
        for second_set in ("DRK", "FEM"):
            with self.subTest(second_set=second_set), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                repo, base = create_repo(root / "repo")
                database = root / "queue.sqlite"
                jobs = [
                    job("DRK", "alpha", ORACLES[0], "cards/alpha.txt"),
                    job(second_set, "beta", ORACLES[1], "cards/beta.txt"),
                ]
                candidates = [seed_candidate(database, root, repo, base, value) for value in jobs]
                manifest = epoch.freeze_epoch(
                    database, base, {"prompt": "v6"}, root / "epoch.json",
                    candidate_ids=candidates, max_cards=4,
                )
                checked_sets = []

                def runner(command, cwd, log, stage):
                    if not stage.startswith("focused:"):
                        return {"stage": stage, "status": "passed"}
                    resolved = json.loads(Path(command[command.index("--job") + 1]).read_text())
                    code = resolved["set_code"]
                    expected = [
                        {"oracle_id": value["cards"][0]["oracle_id"],
                         "case_ids": [value["cards"][0]["case_id"]]}
                        for value in jobs
                        if value["set_code"] == code and (cwd / value["path_grant"]["exact"][0]).exists()
                    ]
                    self.assertEqual(resolved["cohort_promotions"], expected)
                    applied_cases = sorted(
                        value["cards"][0]["case_id"] for value in jobs
                        if (cwd / value["path_grant"]["exact"][0]).exists()
                    )
                    self.assertEqual(resolved["cohort_pending_set_cases"], applied_cases)
                    checked_sets.append(code)
                    # Exercise job decoding, budget authority and promotion selection in
                    # a real child. Only the expensive Rust/compliance checks are omitted.
                    child = (
                        sys.executable, "-c",
                        "import runpy, sys; sys.path.insert(0, sys.argv[1]); "
                        "t=runpy.run_path(sys.argv[1]+'/card_agent_tools.py'); "
                        "j=t['load_job'](sys.argv[2]); t['claim_agent_check'](); "
                        "p=t['promotion_specs'](j); "
                        "assert all(c.startswith('foundation.') or c.startswith('set.'+j['set_code']+'.') "
                        "for _, cases in p for c in cases); "
                        "import tempfile; from pathlib import Path; "
                        "sys.path.insert(0, str(Path(sys.argv[1]).parent/'compliance/runner')); "
                        "from mtg_compliance.corpus import _validate_set_case_ownership, CorpusError\n"
                        "with tempfile.TemporaryDirectory() as d:\n"
                        " r=Path(d); coverage=r/'compliance/coverage/sets'; coverage.mkdir(parents=True)\n"
                        " for code in ('DRK','FEM'): (coverage/(code+'.conf')).write_text('cards=[]')\n"
                        " pending=frozenset(t['pending_cohort_cases'](r,j))\n"
                        " assert sorted(pending)==j['cohort_pending_set_cases']\n"
                        " for code in ('DRK','FEM'):\n"
                        "  owned={c for c in pending if c.startswith('set.'+code+'.')}\n"
                        "  _validate_set_case_ownership(code,set(),owned,pending)\n"
                        " try: _validate_set_case_ownership('DRK',set(),{c for c in pending if c.startswith('set.DRK.')}|{'set.DRK.unassigned'},pending)\n"
                        " except CorpusError: pass\n"
                        " else: raise AssertionError('undeclared case was accepted')\n",
                        str(SCRIPTS), command[command.index("--job") + 1],
                    )
                    return builder.run_timed(child, cwd, log, stage)

                with mock.patch.object(builder, "materialize_snapshots"):
                    report = builder.build_epoch(
                        database, manifest["epoch_id"], root / "integration",
                        "card-agent/epoch-prefix", root / "build.json", repo=repo,
                        current_main=base, stage_runner=runner,
                    )
                self.assertEqual(report["status"], "ready", report["reason"])
                self.assertEqual(checked_sets, ["DRK", second_set])

    def test_characterization_stage_retains_proof_and_rejects_missing_evidence(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "policy").mkdir()
            (root / "policy/card-scale-behavior.json").write_text("{}")
            helper = root / "card_agent_characterization.py"
            helper.write_text("print('diagnostic completed')\n")
            proof = root / "proof.json"
            proof.write_text("{}")
            artifacts = [builder.reports.describe(proof)]
            command = (sys.executable, str(helper), "--output", str(root / "evidence"))
            with (root / "log").open("w+") as log, mock.patch(
                "card_agent_characterization.retained_artifacts", return_value=artifacts,
            ):
                metrics = builder.run_timed(command, root, log, "characterization")
            self.assertEqual(metrics["characterization_artifacts"], artifacts)
            with (root / "missing.log").open("w+") as log, mock.patch(
                "card_agent_characterization.retained_artifacts", return_value=[],
            ), self.assertRaisesRegex(builder.OperationalFailure, "did not retain"):
                builder.run_timed(command, root, log, "characterization")

    def test_multi_card_foundation_preserves_each_cards_own_set_evidence(self) -> None:
        first = job("DRK", "alpha", ORACLES[0], "cards/a.txt")
        second = job("DRK", "beta", ORACLES[1], "cards/b.txt")
        combined = {**first, "cards": [*first["cards"], *second["cards"]]}
        combined["evidence"] = {
            **first["evidence"],
            "foundation_cases": ["foundation.effects.shared-rule"],
            "set_cases": ["set.DRK.alpha", "set.DRK.beta"],
        }
        self.assertEqual(builder.all_promotions([{"job": combined}], "DRK"), [
            {"oracle_id": ORACLES[0], "case_ids": ["foundation.effects.shared-rule", "set.DRK.alpha"]},
            {"oracle_id": ORACLES[1], "case_ids": ["foundation.effects.shared-rule", "set.DRK.beta"]},
        ])

    def test_a_scope_amendment_witness_joins_only_its_own_card(self) -> None:
        first = job("DRK", "alpha", ORACLES[0], "cards/a.txt")
        second = job("DRK", "beta", ORACLES[1], "cards/b.txt")
        amended = {ORACLES[1]: ["set.DRK.beta-rejects-sorcery"]}
        promotions = builder.all_promotions([{"job": first}, {"job": second}], "DRK", amended=amended)
        by_card = {entry["oracle_id"]: entry["case_ids"] for entry in promotions}
        self.assertEqual(by_card[ORACLES[0]], builder.all_promotions([{"job": first}], "DRK")[0]["case_ids"])
        self.assertIn("set.DRK.beta-rejects-sorcery", by_card[ORACLES[1]])
        self.assertIn(second["cards"][0]["case_id"], by_card[ORACLES[1]])

    def test_build_checks_alternate_order_once_and_accepts_delivery(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = create_repo(root / "repo")
            database = root / "queue.sqlite"
            candidates = [
                seed_candidate(database, root, repo, base, job("DRK", "alpha", ORACLES[0], "cards/a.txt")),
                seed_candidate(database, root, repo, base, job("FEM", "beta", ORACLES[1], "cards/b.txt")),
            ]
            manifest = epoch.freeze_epoch(
                database,
                base,
                {"prompt": "v6", "planner": "v2"},
                root / "epoch.json",
                candidate_ids=candidates,
                max_cards=4,
            )
            stages = []

            def runner(_command, _cwd, _log, stage):
                stages.append(stage)
                return {"stage": stage, "status": "passed", "time_instructions_retired": 10}

            with mock.patch.object(builder, "materialize_snapshots"):
                report = builder.build_epoch(
                    database,
                    manifest["epoch_id"],
                    root / "integration",
                    "card-agent/epoch-test-one",
                    root / "build.json",
                    repo=repo,
                    current_main=base,
                    stage_runner=runner,
                )

            self.assertEqual(report["status"], "ready")
            self.assertTrue(report["order_independent"])
            self.assertEqual(report["aggregate_refresh_count"], 1)
            self.assertEqual(report["production_gate_count"], 1)
            self.assertFalse((root / "integration").exists())
            self.assertEqual(stages.count("publication"), 1)
            self.assertEqual(stages.count("characterization"), 1)
            self.assertLess(stages.index("test-inventory"), stages.index("characterization"))
            self.assertLess(stages.index("characterization"), stages.index("production-gate"))
            accepted = builder.accept_build(database, report["build_id"], repo)
            self.delivery_review.assert_called_once()
            self.assertEqual(accepted["status"], "accepted")
            connection = store.connect(database)
            self.assertEqual(
                connection.execute("SELECT status FROM epochs").fetchone()[0], "completed"
            )
            self.assertEqual(
                connection.execute("SELECT COUNT(*) FROM jobs WHERE status='promoted'").fetchone()[0],
                2,
            )
            connection.close()

    def test_build_rebases_epoch_once_and_repeats_gate(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = create_repo(root / "repo")
            database = root / "queue.sqlite"
            candidate = seed_candidate(
                database, root, repo, base, job("DRK", "alpha", ORACLES[0], "cards/a.txt")
            )
            manifest = epoch.freeze_epoch(
                database, base, {"prompt": "v6"}, root / "epoch.json",
                candidate_ids=[candidate], max_cards=2,
            )
            run(("git", "checkout", "--quiet", "-B", "main", base), repo)
            (repo / "README.md").write_text("new main\n", encoding="utf-8")
            run(("git", "commit", "--quiet", "-am", "advance main"), repo)
            new_main = output(("git", "rev-parse", "HEAD"), repo)
            stages = []

            def runner(_command, _cwd, _log, stage):
                stages.append(stage)
                return {"stage": stage, "status": "passed"}

            with mock.patch.object(builder, "materialize_snapshots"):
                report = builder.build_epoch(
                    database, manifest["epoch_id"], root / "integration",
                    "card-agent/epoch-test-rebase", root / "build.json",
                    repo=repo, current_main="main", stage_runner=runner,
                )

            self.assertEqual(report["status"], "ready")
            self.assertEqual(report["rebase_count"], 1)
            self.assertEqual(report["aggregate_refresh_count"], 2)
            self.assertEqual(report["production_gate_count"], 2)
            self.assertEqual(report["publication_base"], new_main)
            self.assertEqual(stages.count("production-gate"), 1)
            self.assertEqual(stages.count("rebase-production-gate"), 1)
            self.assertEqual(stages.count("rebase-characterization"), 1)
            self.assertLess(stages.index("rebase-characterization"), stages.index("rebase-production-gate"))
            self.assertEqual(
                subprocess.run(
                    ("git", "merge-base", "--is-ancestor", new_main, report["delivery_commit"]),
                    cwd=repo,
                ).returncode,
                0,
            )

    def test_failed_combined_gate_is_bisected_and_worktrees_are_removed(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = create_repo(root / "repo")
            database = root / "queue.sqlite"
            candidates = [
                seed_candidate(database, root, repo, base, job("DRK", "good", ORACLES[0], "cards/a.txt")),
                seed_candidate(database, root, repo, base, job("HML", "bad", ORACLES[1], "cards/bad.txt")),
            ]
            manifest = epoch.freeze_epoch(
                database, base, {"prompt": "v6"}, root / "epoch.json",
                candidate_ids=candidates, max_cards=4,
            )

            def runner(command, cwd, _log, stage):
                if stage.endswith("production-gate") and (cwd / "cards/bad.txt").exists():
                    raise subprocess.CalledProcessError(1, command)
                return {"stage": stage, "status": "passed"}

            with mock.patch.object(builder, "materialize_snapshots"):
                report = builder.build_epoch(
                    database, manifest["epoch_id"], root / "integration",
                    "card-agent/epoch-test-fail", root / "build.json",
                    repo=repo, current_main=base, stage_runner=runner,
                )

            self.assertEqual(report["status"], "failed")
            self.assertEqual(report["bisect"]["status"], "isolated")
            self.assertEqual(report["bisect"]["suspects"], [candidates[1]])
            self.assertFalse((root / "integration").exists())
            self.assertNotEqual(
                subprocess.run(
                    ("git", "show-ref", "--verify", "refs/heads/card-agent/epoch-test-fail"),
                    cwd=repo,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                ).returncode,
                0,
            )


ORACLES = (
    "11111111-1111-4111-8111-111111111111",
    "22222222-2222-4222-8222-222222222222",
)


def job(set_code: str, name: str, oracle_id: str, path: str) -> dict:
    value = {
        "contract": "card-edit-job-v1",
        "schema_version": 1,
        "job_id": f"{set_code.lower()}-parsed-consumer-{name}",
        "base_ref": "0" * 40,
        "set_code": set_code,
        "job_kind": "parsed-consumer",
        "route": "A",
        "delivery_scope": "card-local",
        "cards": [
            {
                "name": name.title(),
                "oracle_id": oracle_id,
                "case_id": f"set.{set_code}.{name}",
                "case_path": f"compliance/cases/sets/{set_code}/{name}.mtg",
                "proof": "Resolve the card and inspect the result.",
                "source": {
                    "set": set_code,
                    "collector_number": "1",
                    "mana_cost": "{1}",
                    "type_line": "Sorcery",
                    "oracle_text": "Draw a card.",
                    "power": None,
                    "toughness": None,
                    "keywords": [],
                },
                "blockers": [],
            }
        ],
        "examples": [],
        "capability_id": f"{set_code.lower()}.parsed.{name}",
        "contract_spec": "Use an existing parsed operation.",
        "claims": {"semantic": [], "source_domains": [f"compiler.{name}"], "serialized_boundaries": []},
        "path_grant": {"exact": [path], "required": [path], "max_changed_files": 1},
        "evidence": {
            "compiler_tests": [], "foundation_cases": [],
            "set_cases": [f"set.{set_code}.{name}"], "roundtrip_tests": [],
            "runtime_tests": [], "performance_workloads": [],
        },
        "dependencies": [],
    }
    return contract.parse_job(value)


def seed_candidate(
    database: Path, root: Path, repo: Path, base: str, value: dict
) -> str:
    value["base_ref"] = base
    path = value["path_grant"]["exact"][0]
    run(("git", "checkout", "--quiet", "--detach", base), repo)
    target = repo / path
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(value["job_id"] + "\n", encoding="utf-8")
    evidence_path = aggregate_evidence_path(value["set_code"])
    evidence = repo / evidence_path
    evidence.parent.mkdir(parents=True, exist_ok=True)
    records = card_evidence.parse_aggregate(evidence) if evidence.exists() else {}
    oracle_id = value["cards"][0]["oracle_id"]
    records[oracle_id] = [
        f"{oracle_id}|-|-|import|{store.sha256_bytes(value['job_id'].encode())}"
    ]
    evidence.write_bytes(card_evidence.assemble_bytes(records))
    run(("git", "add", path, evidence_path), repo)
    run(("git", "commit", "--quiet", "-m", value["job_id"]), repo)
    commit = output(("git", "rev-parse", "HEAD"), repo)
    bundle = root / f"{value['job_id']}.bundle"
    run(("git", "bundle", "create", str(bundle), "HEAD", f"^{base}"), repo)
    candidate = {
        "base_commit": base,
        "commit": commit,
        "tree": output(("git", "rev-parse", "HEAD^{tree}"), repo),
        "bundle": str(bundle),
        "bundle_sha256": store.sha256(bundle),
        "changed_paths": sorted([path, evidence_path]),
    }
    connection = store.connect(database)
    store.create_schema(connection)
    with connection:
        wave_id = f"{value['set_code'].lower()}-wave"
        connection.execute(
            "INSERT OR IGNORE INTO waves(id, set_code, base_commit, green_base, created_at) "
            "VALUES(?, ?, ?, 1, ?)", (wave_id, value["set_code"], base, store.now()),
        )
        connection.execute(
            "INSERT INTO card_identities(oracle_id, name, implementation_status, "
            "created_at, updated_at) VALUES(?, ?, 'unsupported', ?, ?)",
            (value["cards"][0]["oracle_id"], value["cards"][0]["name"], store.now(), store.now()),
        )
        connection.execute(
            "INSERT INTO jobs(id, wave_id, kind, route, priority, status, job_json, "
            "candidate_json, verification_json, created_at, updated_at) "
            "VALUES(?, ?, 'parsed-consumer', 'A', 30, 'verified-candidate', ?, ?, ?, ?, ?)",
            (
                value["job_id"], wave_id, store.canonical_json(value),
                store.canonical_json(candidate),
                store.canonical_json({"status": "passed", "candidate_commit": commit, "bundle_sha256": candidate["bundle_sha256"]}),
                store.now(), store.now(),
            ),
        )
        store.record_job_metadata(connection, value)
        candidate_id = store.record_candidate(connection, value["job_id"], None, candidate)
        connection.execute("UPDATE candidates SET status='verified' WHERE id=?", (candidate_id,))
    connection.close()
    return candidate_id


def create_repo(path: Path) -> tuple[Path, str]:
    path.mkdir()
    run(("git", "init", "--quiet"), path)
    run(("git", "config", "user.name", "Test"), path)
    run(("git", "config", "user.email", "test@example.invalid"), path)
    (path / "README.md").write_text("base\n", encoding="utf-8")
    for set_code in ("DRK", "FEM", "HML"):
        evidence = path / aggregate_evidence_path(set_code)
        evidence.parent.mkdir(parents=True, exist_ok=True)
        evidence.write_text(card_evidence.HEADER + "\n", encoding="utf-8")
    run(("git", "add", "."), path)
    run(("git", "commit", "--quiet", "-m", "base"), path)
    return path, output(("git", "rev-parse", "HEAD"), path)


def aggregate_evidence_path(set_code: str) -> str:
    return (
        "fixtures/cardpacks/unlimited-playtest.evidence"
        if set_code == "2ED"
        else f"fixtures/cardpacks/sets/{set_code}-playtest.evidence"
    )


def run(command: tuple[str, ...], cwd: Path) -> None:
    subprocess.run(command, cwd=cwd, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)


def output(command: tuple[str, ...], cwd: Path) -> str:
    return subprocess.run(
        command, cwd=cwd, check=True, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE
    ).stdout.strip()


if __name__ == "__main__":
    unittest.main()
