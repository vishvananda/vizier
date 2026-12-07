from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import copy
import json
from pathlib import Path
import sqlite3
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_baseline as baseline
import card_agent_store as store
import test_card_agent_epoch as helpers


class BaselineRetirementTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.db = self.root / "queue.sqlite"
        self.oracle = helpers.ORACLES[0]
        self.job = helpers.parsed_job("repair", self.oracle, shared_path="cards/first.txt")
        self.repo, self.base = helpers.create_repo(self.root / "repo")
        self.candidate = helpers.seed_candidate(self.db, self.repo, self.base, self.job, "cards/first.txt")
        self.epoch = helpers.epoch.freeze_epoch(
            self.db, self.base, {"workflow": "retained"}, self.root / "epoch.json",
            candidate_ids=[self.candidate], max_cards=4,
        )["epoch_id"]
        self.support_path = f"fixtures/card-support/DRK/cards/11/{self.oracle}.json"
        self.evidence_path = "fixtures/cardpacks/sets/DRK-playtest.evidence"
        support = {"schema": 2, "oracle_id": self.oracle, "name": "Repair", "import_status": "compiled",
                   "verification_status": "verified", "set_cases": ["set.DRK.repair"]}
        files = {
            self.support_path: json.dumps(support), self.evidence_path: (
                "vizier-evidence-v0\n" + f"{self.oracle}|-|-|import|{'a' * 64}\n"
            ),
            "compliance/cases/sets/DRK/repair.mtg": "published case\n",
            "compliance/cases/sets/DRK/repair.check": "published check\n",
            "design/work.md": "before\n",
        }
        for name, data in files.items():
            path = self.repo / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(data)
        helpers.run(("git", "add", "."), self.repo)
        helpers.run(("git", "commit", "--quiet", "-m", "independent owner repair and publication"), self.repo)
        self.tested = helpers.output(("git", "rev-parse", "HEAD"), self.repo)
        self.target = helpers.commit_change(self.repo, self.tested, "design/work.md", "after\n")
        self.gate = self.root / "gate.json"
        self.gate.write_text(json.dumps({
            "schema_version": 1, "lane": "required", "verification_lane": "production-integration",
            "failures": [], "failed_stage": None, "worktree_changed": False, "budgets_enforced": True,
            "budget_failures": ["advisory reference group overrun"], "reference_budgets_enforced": False,
            "git": {"commit": self.tested},
            "stages": [{"name": name, "result_code": 0} for name in sorted(baseline.STAGES)],
        }))
        with closing(store.connect(self.db)) as db, db:
            for number in (1, 2):
                report = self.root / f"build-{number}.json"
                report.write_text(json.dumps({"status": "failed", "reason": "retained review rejection"}))
                digest = store.register_artifact(db, report, "application/json")
                db.execute("INSERT INTO epoch_builds(id,epoch_id,build_number,status,executor,branch,worktree,"
                           "frozen_base,report_digest,started_at,updated_at) VALUES(?,?,?,'failed','test',?,?,?,?,'old','old')",
                           (f"build-{number}", self.epoch, number, f"branch-{number}", str(self.repo), self.base, digest))
                db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,result_json,created_at,updated_at) "
                           "VALUES(?,?,'semantic-review','A',1,'needs_review',?,'retained rejection','old','old')",
                           (f"review-{number}", "drk-wave", json.dumps({"lineage_id": f"epoch-{self.epoch}"})))
            db.execute("UPDATE jobs SET automatic_edit_retries=1,automatic_validation_retries=1 WHERE id=?",
                       (self.job["job_id"],))
            db.execute("INSERT INTO claims VALUES(?,?,'oracle')", (f"oracle:{self.oracle}", self.job["job_id"]))
            db.execute("INSERT INTO claims VALUES('path:unrelated','review-1','path')")
            store.record_event(db, "epoch", self.epoch, "repair-continuation-authorized", {"budget": "retained"})
        store.set_leasing_paused(self.db, True, "owner baseline review")

    def prepared(self):
        return baseline.prepare(self.db, self.epoch, self.candidate, self.target, self.gate, self.repo)

    def approved(self):
        value = self.prepared()
        value.update(reviewed_by="operator", reason="Independent owner repair was gated and integrated on the new baseline.")
        return value

    def write(self, value):
        path = self.root / "retirement.json"
        path.write_text(json.dumps(value))
        return path

    def db_state(self):
        with closing(store.connect(self.db)) as db:
            return [row for row in db.iterdump()]

    def test_retire_preserves_history_budgets_and_releases_only_selected_claims(self):
        value = self.approved()
        with closing(store.connect(self.db)) as db:
            prior = baseline.snapshot(db, self.epoch, self.candidate)
        self.assertEqual(baseline.apply(self.db, self.write(value), self.repo)["status"], "applied")
        with closing(store.connect(self.db)) as db:
            after = baseline.snapshot(db, self.epoch, self.candidate)
            self.assertEqual(after["epoch"]["status"], "retired")
            self.assertIsNone(after["epoch"]["delivery_commit"])
            self.assertIsNone(after["epoch"]["integration_head"])
            self.assertEqual(after["epoch"]["epoch_number"], prior["epoch"]["epoch_number"])
            self.assertEqual(after["candidate"]["status"], "superseded")
            self.assertEqual(after["job"]["status"], "superseded")
            for key in ("job_json", "result_json", "automatic_edit_retries", "automatic_validation_retries"):
                self.assertEqual(after["job"][key], prior["job"][key])
            for key in ("builds", "reviews", "attempts", "validations", "candidate_lifecycle", "refresh_requests"):
                self.assertEqual(after[key], prior[key])
            self.assertEqual([tuple(r) for r in db.execute("SELECT * FROM claims")], [("path:unrelated", "review-1", "path")])
            event = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch' AND event_type=?",
                               (baseline.EVENT,)).fetchone()
            self.assertEqual(json.loads(event[0])["previous"], prior)
            self.assertEqual(db.execute("PRAGMA foreign_key_check").fetchall(), [])
            self.assertEqual(db.execute("SELECT COUNT(*) FROM epochs WHERE status='frozen'").fetchone()[0], 0)
        self.assertEqual(baseline.apply(self.db, self.write(value), self.repo)["status"], "already-applied")

    def test_unsigned_or_tampered_review_is_atomic(self):
        review = self.approved()
        for change in (
            lambda v: v.update(reviewed_by=""), lambda v: v.update(snapshot_sha256="0" * 64),
            lambda v: v["gate"].update(sha256="0" * 64), lambda v: v.update(publication=[]),
            lambda v: v.update(target_commit=self.base), lambda v: v.update(candidate_id="wrong"),
        ):
            with self.subTest(change=change):
                value = copy.deepcopy(review)
                change(value)
                prior = self.db_state()
                with self.assertRaises(ValueError):
                    baseline.apply(self.db, self.write(value), self.repo)
                self.assertEqual(self.db_state(), prior)

    def test_new_history_or_claim_owner_invalidates_review(self):
        for query in (
            "UPDATE jobs SET automatic_validation_retries=2 WHERE kind='parsed-consumer'",
            "UPDATE claims SET job_id='review-1' WHERE claim_kind='oracle'",
            "UPDATE jobs SET result_json='changed' WHERE id='review-2'",
            "UPDATE epoch_candidates SET replay_count=1",
        ):
            with self.subTest(query=query):
                path = self.write(self.approved())
                with closing(store.connect(self.db)) as db, db:
                    db.execute(query)
                prior = self.db_state()
                with self.assertRaisesRegex(ValueError, "changed since review"):
                    baseline.apply(self.db, path, self.repo)
                self.assertEqual(self.db_state(), prior)

    def test_unpaused_queue_active_lease_and_authority_fail_closed(self):
        path = self.write(self.approved())
        for query, restore in (
            ("UPDATE queue_control SET leasing_paused=0", "UPDATE queue_control SET leasing_paused=1"),
            ("UPDATE queue_control SET lease_authority='other'", "UPDATE queue_control SET lease_authority=NULL"),
            ("UPDATE jobs SET status='leased' WHERE id='review-1'", "UPDATE jobs SET status='needs_review' WHERE id='review-1'"),
            ("UPDATE epoch_builds SET status='building' WHERE id='build-1'", "UPDATE epoch_builds SET status='failed' WHERE id='build-1'"),
        ):
            with self.subTest(query=query):
                with closing(store.connect(self.db)) as db, db:
                    db.execute(query)
                prior = self.db_state()
                with self.assertRaises(ValueError):
                    baseline.apply(self.db, path, self.repo)
                self.assertEqual(self.db_state(), prior)
                with closing(store.connect(self.db)) as db, db:
                    db.execute(restore)

    def test_failed_incomplete_fast_or_changed_gate_rejected(self):
        original = json.loads(self.gate.read_text())
        for change in (
            lambda v: v.update(failures=["failed"]), lambda v: v.update(failed_stage="workspace-tests"),
            lambda v: v.update(worktree_changed=True), lambda v: v.update(verification_lane="fast-correctness"),
            lambda v: v["stages"].pop(), lambda v: v["stages"][0].update(result_code=1),
            lambda v: v.update(budgets_enforced=False),
        ):
            with self.subTest(change=change):
                value = copy.deepcopy(original)
                change(value)
                self.gate.write_text(json.dumps(value))
                with self.assertRaisesRegex(ValueError, "complete passing"):
                    self.prepared()
        self.gate.write_text(json.dumps(original))
        path = self.write(self.approved())
        self.gate.write_text(self.gate.read_text() + "\n")
        with self.assertRaisesRegex(ValueError, "identity changed"):
            baseline.apply(self.db, path, self.repo)

    def test_post_gate_source_change_and_nonancestor_rejected(self):
        self.target = helpers.commit_change(self.repo, self.target, "cards/first.txt", "unsafe\n")
        with self.assertRaisesRegex(ValueError, "design Markdown"):
            self.prepared()
        self.target = self.base
        with self.assertRaisesRegex(ValueError, "ancestry"):
            self.prepared()

    def test_exact_gated_target_is_supported(self):
        self.target = self.tested
        self.assertEqual(self.prepared()["gate"]["documentation_paths"], [])

    def test_a_gate_report_over_eight_mib_is_retained_within_the_shared_bound(self):
        """Batch 2f9485d7 (2026-10-09): a passing gate's report was 8,397,461 bytes and full preflight refused it."""
        report = json.loads(self.gate.read_text())
        report['padding'] = 'x' * (8 * 1024 * 1024)
        self.gate.write_text(json.dumps(report))
        self.assertGreater(self.gate.stat().st_size, 8 * 1024 * 1024)
        baseline.gate_proof(self.repo, self.tested, self.gate)
        report['padding'] = 'x' * baseline.GATE_REPORT_MAX_BYTES
        self.gate.write_text(json.dumps(report))
        with self.assertRaisesRegex(ValueError, 'bounded retained regular file'):
            baseline.gate_proof(self.repo, self.tested, self.gate)

    def test_legacy_gate_survives_but_a_new_runner_requires_its_puzzle_build(self):
        report = json.loads(self.gate.read_text())
        report['stages'] = [stage for stage in report['stages'] if stage['name'] != 'puzzle-runtime-wasm']
        self.gate.write_text(json.dumps(report))
        baseline.gate_proof(self.repo, self.tested, self.gate)
        current = helpers.commit_change(self.repo, self.tested, 'scripts/verify.py',
                                        'Stage("puzzle-runtime-wasm", "wasm", ("cargo",))\n')
        report['git']['commit'] = current
        self.gate.write_text(json.dumps(report))
        with self.assertRaisesRegex(ValueError, 'complete passing'):
            baseline.gate_proof(self.repo, current, self.gate)
        report['stages'].append({'name': 'puzzle-runtime-wasm', 'result_code': 0})
        self.gate.write_text(json.dumps(report))
        baseline.gate_proof(self.repo, current, self.gate)

    def test_new_runner_cannot_omit_its_cheap_puzzle_binding_check(self):
        current = helpers.commit_change(self.repo, self.tested, 'scripts/verify.py',
                                        'Stage("puzzle-fixture-binding", "repository", ("python3",))\n')
        report = json.loads(self.gate.read_text())
        report['git']['commit'] = current
        report['stages'] = [stage for stage in report['stages'] if stage['name'] != 'puzzle-fixture-binding']
        self.gate.write_text(json.dumps(report))
        with self.assertRaisesRegex(ValueError, 'complete passing'):
            baseline.gate_proof(self.repo, current, self.gate)
        report['stages'].append({'name': 'puzzle-fixture-binding', 'result_code': 0})
        self.gate.write_text(json.dumps(report))
        baseline.gate_proof(self.repo, current, self.gate)

    def test_current_full_runner_stage_inventory_is_accepted(self):
        import verify
        names = {stage.name for stage in verify.stages()}
        self.assertEqual(names, baseline.STAGES - baseline.SERVICE_STAGES)

    def test_meta_consumer_is_required_when_declared_and_failure_names_it(self):
        current = helpers.commit_change(self.repo, self.tested, 'scripts/verify.py',
                                        'Stage("meta-starter-decks", "web", ("node",))\n')
        report = json.loads(self.gate.read_text())
        report['git']['commit'] = current
        self.gate.write_text(json.dumps(report))
        baseline.gate_proof(self.repo, current, self.gate)
        report['stages'] = [stage for stage in report['stages'] if stage['name'] != 'meta-starter-decks']
        self.gate.write_text(json.dumps(report))
        with self.assertRaisesRegex(ValueError, "missing stages: \\['meta-starter-decks'\\]"):
            baseline.gate_proof(self.repo, current, self.gate)
        report['stages'].append({'name': 'unknown-consumer', 'result_code': 0})
        self.gate.write_text(json.dumps(report))
        with self.assertRaisesRegex(ValueError, "unrecognized stages: \\['unknown-consumer'\\]"):
            baseline.gate_proof(self.repo, current, self.gate)

    def test_unverified_wrong_identity_deleted_and_symlink_publication_rejected(self):
        for kind in ("unverified", "wrong-identity", "malformed-evidence", "missing-case", "symlink"):
            with self.subTest(kind=kind):
                helpers.run(("git", "checkout", "--quiet", "--detach", self.tested), self.repo)
                path = self.repo / self.support_path
                if kind in {"unverified", "wrong-identity"}:
                    value = json.loads(path.read_text())
                    value.update({"verification_status": "parsed"} if kind == "unverified" else {"oracle_id": helpers.ORACLES[1]})
                    path.write_text(json.dumps(value))
                elif kind == "malformed-evidence":
                    (self.repo / self.evidence_path).write_text(f"{self.oracle}|-|-|import|bad\n")
                elif kind == "missing-case":
                    (self.repo / "compliance/cases/sets/DRK/repair.check").unlink()
                else:
                    path.unlink()
                    path.symlink_to("/tmp/untrusted-card-support")
                helpers.run(("git", "add", "."), self.repo)
                helpers.run(("git", "commit", "--quiet", "-m", kind), self.repo)
                self.target = helpers.output(("git", "rev-parse", "HEAD"), self.repo)
                gate = json.loads(self.gate.read_text())
                gate["git"]["commit"] = self.target
                self.gate.write_text(json.dumps(gate))
                with self.assertRaises(ValueError):
                    self.prepared()

    def test_corrupt_retained_bundle_rejected(self):
        path = self.write(self.approved())
        with closing(store.connect(self.db)) as db:
            bundle = db.execute("SELECT a.uri FROM artifacts a JOIN candidates c ON c.bundle_digest=a.digest WHERE c.id=?",
                                (self.candidate,)).fetchone()[0]
        Path(bundle).write_bytes(b"corrupt retained history")
        with self.assertRaisesRegex(ValueError, "missing or corrupt"):
            baseline.apply(self.db, path, self.repo)

    def test_pending_repair_and_nonrejected_epoch_rejected(self):
        with closing(store.connect(self.db)) as db, db:
            store.record_event(db, "epoch", self.epoch, "epoch-repair-admitted", {"manifest_digest": "a" * 64})
        with self.assertRaisesRegex(ValueError, "unrepaired frozen epoch"):
            self.prepared()
        with closing(store.connect(self.db)) as db, db:
            store.record_event(db, "epoch", self.epoch, "epoch-repair-applied", {"manifest_digest": "a" * 64})
            db.execute("UPDATE epochs SET status='completed' WHERE id=?", (self.epoch,))
        with self.assertRaisesRegex(ValueError, "unrepaired frozen epoch"):
            self.prepared()

    def test_retired_epoch_does_not_reset_next_global_epoch_number(self):
        baseline.apply(self.db, self.write(self.approved()), self.repo)
        next_job = helpers.parsed_job("new", helpers.ORACLES[1], shared_path="cards/second.txt", set_code="FEM")
        next_candidate = helpers.seed_candidate(self.db, self.repo, self.target, next_job, "cards/second.txt")
        result = helpers.epoch.freeze_epoch(self.db, self.target, {"workflow": "new"}, self.root / "next.json",
                                           candidate_ids=[next_candidate], max_cards=4)
        self.assertEqual(result["epoch_number"], 2)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM epochs WHERE id=?", (self.epoch,)).fetchone()[0], "retired")

    def test_late_failure_rolls_back_all_retirement_writes(self):
        path = self.write(self.approved())
        prior = self.db_state()
        with mock.patch.object(store, "record_event", side_effect=sqlite3.OperationalError("late failure")):
            with self.assertRaisesRegex(sqlite3.OperationalError, "late failure"):
                baseline.apply(self.db, path, self.repo)
        self.assertEqual(self.db_state(), prior)

    def test_concurrent_duplicate_is_idempotent_but_changed_approval_rejected(self):
        value = self.approved()
        path = self.write(value)
        with ThreadPoolExecutor(max_workers=2) as pool:
            results = list(pool.map(lambda _: baseline.apply(self.db, path, self.repo), range(2)))
        self.assertEqual({r["status"] for r in results}, {"applied", "already-applied"})
        value["reason"] = "different owner approval"
        with self.assertRaisesRegex(ValueError, "different baseline retirement"):
            baseline.apply(self.db, self.write(value), self.repo)


if __name__ == "__main__":
    unittest.main()
