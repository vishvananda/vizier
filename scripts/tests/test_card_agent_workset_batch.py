"""Batch intake shares model work, never source authority or editor proof."""

from contextlib import closing
import copy
import json
from pathlib import Path
import subprocess
import unittest
from unittest import mock

from card_agent_fixtures import WORKSETS as fixtures
import card_agent_worksets as intake
import card_agent_workset_batch as batch
import card_agent_workset_batch_contract as contract
import card_agent_store as store
from card_agent_workset_admission import admit
from card_agent_review import digest


class BatchTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.WorksetTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo, self.base, self.root = self.fixture.db, self.fixture.repo, self.fixture.base, self.fixture.root
        self.sources = [self.fixture.source, self.fixture.seed("second", "00000000-0000-4000-8000-000000000002")]

    def plan(self):
        return batch.enqueue(self.db, [source["job_id"] for source in self.sources], self.base, self.repo)

    def result(self, plan):
        return {"decision": "planned", "summary": "Two disjoint consumers ready for Luna.", "items": [
            {"source_id": key, "result": self.fixture.result(child)} for key, child in contract.items(plan).items()]}

    def test_one_review_produces_independent_admissions_and_no_editor_credit(self):
        plan = self.plan()
        result = self.result(plan)
        self.fixture.finish(plan, result)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(DISTINCT review_job_id) FROM card_worksets").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM candidates").fetchone()[0], 2)
        implementations = []
        for source in self.sources:
            self.assertEqual(intake.collect(self.db, source["job_id"], self.repo)["status"], "ready")
            implementations.append(admit(self.db, source["job_id"], self.repo, self.root / "receipts"))
        self.assertEqual(len({row["job_id"] for row in implementations}), 2)
        self.assertTrue(all(row["status"] == "admitted" for row in implementations))
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE status='queued'").fetchone()[0], 2)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM job_supersessions").fetchone()[0], 2)

    def test_invalid_item_parks_without_losing_its_valid_peer(self):
        plan = self.plan()
        result = self.result(plan)
        result["items"][0]["result"]["assignment"]["evidence"]["set_cases"] = []
        with self.assertRaises(ValueError):
            contract.preflight(result, plan, self.repo)
        finished = contract.finalize_preflight(result, plan, self.repo)
        self.assertEqual(finished["items"][0]["result"]["decision"], "park")
        self.assertEqual(finished["items"][1], result["items"][1])
        self.fixture.finish(plan, finished)
        self.assertEqual(intake.collect(self.db, self.sources[0]["job_id"], self.repo)["status"], "parked")
        self.assertEqual(intake.collect(self.db, self.sources[1]["job_id"], self.repo)["status"], "ready")

    def test_correction_cannot_rewrite_a_valid_peer(self):
        plan = self.plan()
        result = self.result(plan)
        corrected = copy.deepcopy(result)
        corrected["items"][1]["result"]["summary"] = "Different assignment rationale"
        with self.assertRaisesRegex(ValueError, "valid peer"):
            contract.preserve_preflight_result(result, corrected, plan, self.repo)

    def test_one_same_thread_correction_retains_valid_peers_if_an_item_still_fails(self):
        import card_agent_supervisor_output as runner
        plan = self.plan()
        result = self.result(plan)
        result["items"][0]["result"]["assignment"]["evidence"]["set_cases"] = []
        directory = self.root / "model-result"
        directory.mkdir()
        path = directory / "result.json"
        path.write_text(json.dumps(result))
        command = ["codex", "exec", "--output-last-message", str(path), "-"]
        def correction(args, **kwargs):
            Path(args[args.index("--output-last-message") + 1]).write_text(json.dumps(result))
            return subprocess.CompletedProcess(args, 0)
        with mock.patch.object(runner, "bounded_run", side_effect=correction) as run, \
                mock.patch.object(runner, "collect", return_value={"thread_id": "same-thread"}), \
                mock.patch.object(runner, "require_sandbox"), \
                mock.patch.object(runner.time, "monotonic", return_value=800):
            final = runner.validate(plan, directory, self.repo, command, 0, 900, {}, result_contract=contract)
        run.assert_called_once()
        self.assertEqual(final["items"][0]["result"]["decision"], "park")
        self.assertEqual(final["items"][1], result["items"][1])
        self.assertEqual(run.call_args.kwargs["timeout"], 100)
        self.assertEqual(json.loads((directory / "result-invalid.json").read_text()), result)

    def test_explicit_policy_revision_batches_old_unadmitted_proposals_once(self):
        from card_agent_supervisor import evidence
        for source in self.sources:
            plan = self.fixture.plan(source)
            header, _ = intake.contract.context(plan)
            header.pop("routing_policy")
            header["authority"] = intake.contract.LEGACY_AUTHORITY
            plan["evidence"][0] = evidence("workset-context", header)
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE jobs SET job_json=? WHERE id=?", (json.dumps(plan), plan["job_id"]))
            self.fixture.finish(plan, self.fixture.result(plan))
            intake.collect(self.db, source["job_id"], self.repo)
        plan = batch.enqueue(self.db, [source["job_id"] for source in self.sources], self.base, self.repo,
                             replan_reason="Use risk routing and independent public proof targets")
        self.assertEqual(plan["contract"], contract.CONTRACT)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='workset-intake-policy-revised'").fetchone()[0], 2)
            self.assertEqual(db.execute("SELECT SUM(automatic_edit_retries) FROM jobs").fetchone()[0], 2)
        self.fixture.finish(plan, self.result(plan))
        for source in self.sources:
            intake.collect(self.db, source["job_id"], self.repo)
        with self.assertRaisesRegex(ValueError, "budget exhausted"):
            batch.enqueue(self.db, [source["job_id"] for source in self.sources], self.base, self.repo,
                          replan_reason="Cannot keep reopening")

    def test_expired_review_retains_valid_peers_without_another_model_run(self):
        import card_agent_supervisor_output as runner
        plan = self.plan()
        result = self.result(plan)
        result["items"][0]["result"]["assignment"]["evidence"]["set_cases"] = []
        directory = self.root / "expired-result"
        directory.mkdir()
        path = directory / "result.json"
        path.write_text(json.dumps(result))
        command = ["codex", "exec", "--output-last-message", str(path), "-"]
        with mock.patch.object(runner, "bounded_run") as run, \
                mock.patch.object(runner, "collect", return_value={"thread_id": "same-thread"}), \
                mock.patch.object(runner.time, "monotonic", return_value=901):
            final = runner.validate(plan, directory, self.repo, command, 0, 900, {}, result_contract=contract)
        run.assert_not_called()
        self.assertEqual(final["items"][0]["result"]["decision"], "park")
        self.assertEqual(final["items"][1], result["items"][1])
        self.assertEqual(json.loads((directory / "result-invalid.json").read_text()), result)
        self.assertEqual(json.loads((directory / "result-partial.json").read_text()), final)
        retained = json.loads((directory / "result-correction.json").read_text())
        self.assertEqual(retained["correction_timeout_seconds"], 0)

    def test_no_missing_duplicate_or_changed_sources(self):
        plan = self.plan()
        for mode in ("missing", "duplicate", "foreign"):
            result = self.result(plan)
            if mode == "missing":
                result["items"].pop()
            else:
                result["items"][1]["source_id"] = result["items"][0]["source_id"] if mode == "duplicate" else "foreign"
            with self.subTest(mode=mode), self.assertRaises(ValueError):
                contract.parse_result(result, plan)

    def test_capacity_counts_cards_in_review_and_actual_model_jobs(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE planner_policy SET epoch_candidate_limit=2")
            before = batch.card_capacity(db)
        self.plan()
        with closing(store.connect(self.db)) as db:
            self.assertEqual(batch.pending(db), 1)
            self.assertEqual(batch.card_capacity(db), before - 2)
        with self.assertRaisesRegex(ValueError, "existing review"):
            self.plan()

    def test_original_receipt_mismatch_still_blocks_admission(self):
        plan = self.plan()
        self.fixture.finish(plan, self.result(plan))
        with closing(store.connect(self.db)) as db, db:
            raw = json.loads(db.execute("SELECT result_json FROM jobs WHERE id=?", (plan["job_id"],)).fetchone()[0])
            raw["result"]["items"][0]["result"]["summary"] = "Tampered"
            db.execute("UPDATE jobs SET result_json=? WHERE id=?", (json.dumps(raw), plan["job_id"]))
        self.assertEqual(intake.collect(self.db, self.sources[0]["job_id"], self.repo)["status"], "parked")

    def test_nested_evidence_is_materialized_for_the_model(self):
        plan = self.plan()
        target_tree = fixtures.output(("git", "rev-parse", self.base + "^{tree}"), self.repo)
        packets = contract.materialize(plan, self.root / "prompt-evidence", target_commit=self.base, target_tree=target_tree)
        self.assertEqual(len(packets), 2)
        self.assertTrue(all("path" in item for child in packets for item in child["evidence"]))


class WorksetSchemaTests(unittest.TestCase):
    def test_migration_preserves_history_and_requires_quiescence(self):
        fixture = fixtures.WorksetTests()
        fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        plan = fixture.plan()
        with closing(store.connect(fixture.db)) as db, db:
            old = [tuple(row) for row in db.execute("SELECT * FROM card_worksets")]
            db.execute("ALTER TABLE card_worksets RENAME TO saved_worksets")
            sql = db.execute("SELECT sql FROM sqlite_master WHERE name='saved_worksets'").fetchone()[0]
            db.execute(sql.replace('"saved_worksets"', 'card_worksets').replace(
                "review_job_id TEXT NOT NULL REFERENCES", "review_job_id TEXT NOT NULL UNIQUE REFERENCES"))
            db.execute("INSERT INTO card_worksets SELECT * FROM saved_worksets")
            db.execute("DROP TABLE saved_worksets")
            db.execute("UPDATE queue_control SET leasing_paused=0")
        from card_agent_workset_schema import migrate
        with closing(store.connect(fixture.db)) as db:
            with self.assertRaisesRegex(ValueError, "pause and drain"):
                migrate(db)
            db.execute("UPDATE queue_control SET leasing_paused=1")
            db.commit()
            migrate(db)
            self.assertEqual([tuple(row) for row in db.execute("SELECT * FROM card_worksets")], old)
            self.assertEqual(db.execute("PRAGMA foreign_key_check").fetchall(), [])
