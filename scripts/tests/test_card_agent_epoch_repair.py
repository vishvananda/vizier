from contextlib import closing
import copy
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest import mock

from test_card_agent_epoch_build import (
    ORACLES,
    aggregate_evidence_path,
    builder,
    create_repo,
    epoch,
    job,
    output,
    run,
    seed_candidate,
)
import card_agent_epoch_repair as repair
import card_agent_foundation_evidence as foundations
import card_agent_semantic_gate as semantic
import card_agent_store as store
import card_evidence
from card_agent_review import POLICY, digest
from card_agent_profiles import lane_receipt


class EpochRepairTests(unittest.TestCase):
    def setUp(self):
        # Keep the tiny synthetic repository independent of the host's CoW
        # worktree shim and its copied ignored build artifacts.
        original_path = os.environ["PATH"]
        self.addCleanup(os.environ.__setitem__, "PATH", original_path)
        os.environ["PATH"] = "/usr/bin:/bin"
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.repo, self.base = create_repo(self.root / "repo")
        self.db = self.root / "queue.sqlite"
        self.original = job("FEM", "knights", ORACLES[0], "cards/knights.txt")
        self.candidate = seed_candidate(self.db, self.root, self.repo, self.base, self.original)
        self.epoch = epoch.freeze_epoch(self.db, self.base, {"prompt": "test"}, self.root / "epoch.json",
                                        candidate_ids=[self.candidate], max_cards=2)["epoch_id"]
        capacity = mock.patch("card_agent_resources.shutil.disk_usage", return_value=mock.Mock(free=64 * 1024 ** 3))
        capacity.start()
        self.addCleanup(capacity.stop)
        require = semantic.require_review
        with mock.patch.object(builder, "materialize_snapshots"), mock.patch.object(
            semantic, "require_review", side_effect=lambda *args: require(*args, timeout=0),
        ):
            self.build = self.build_once("initial")
        self.assertEqual(self.build["status"], "waiting-review", self.build["reason"])
        with closing(store.connect(self.db)) as db, db:
            row = db.execute("SELECT * FROM jobs WHERE kind='semantic-review'").fetchone()
            review = json.loads(row["job_json"])
            receipt = {
                "policy": POLICY, "job_digest": digest(review), "commit": review["base_ref"],
                "tree": output(("git", "rev-parse", f"{review['base_ref']}^{{tree}}"), self.repo),
                "execution": lane_receipt("astra-review"),
                "result": {"decision": "repair", "summary": "Counterexample fails.",
                           "findings": [{"severity": "blocking", "owner": "cards/knights.txt",
                                         "counterexample": "Copied ability is ignored.", "repair": "Use the existing owner."}],
                           "evidence": [e["label"] for e in review["evidence"]]},
            }
            db.execute("UPDATE jobs SET status='needs_review',result_json=? WHERE id=?", (json.dumps(receipt), row["id"]))
            db.execute("UPDATE epoch_builds SET status='failed' WHERE id=?", (self.build["build_id"],))
            for key, kind in store.job_requirement_rows(self.original):
                db.execute("INSERT INTO claims(claim_key,claim_kind,job_id) VALUES(?,?,?)", (key, kind, self.original["job_id"]))
            original_commit = db.execute("SELECT commit_hash FROM candidates WHERE id=?", (self.candidate,)).fetchone()[0]
        replacement = copy.deepcopy(self.original)
        replacement.update(job_id="repair-knights-one", execution_profile="astra-implement")
        replacement["path_grant"]["exact"].append("crates/example/src/state.rs")
        replacement["path_grant"]["max_changed_files"] = 2
        self.manifest = {
            "contract": repair.CONTRACT, "epoch_id": self.epoch, "failed_build_id": self.build["build_id"],
            "review_id": row["id"], "reviewed_by": "test-owner", "reason": "Repair the concrete counterexample.",
            "replacements": [{"candidate_id": self.candidate, "commit": original_commit, "job": replacement}],
        }
        store.set_leasing_paused(self.db, True, "review failed")

    def build_once(self, name):
        return builder.build_epoch(self.db, self.epoch, self.root / name, f"card-agent/epoch-{name}",
                                   self.root / f"{name}.json", repo=self.repo, current_main=self.base,
                                   stage_runner=lambda command, cwd, log, stage: {"stage": stage, "status": "passed"})

    def admit(self):
        path = self.root / "repair.json"
        path.write_text(json.dumps(self.manifest))
        return repair.admit(self.db, path)

    def validated_replacement(self):
        replacement = self.manifest["replacements"][0]["job"]
        run(("git", "checkout", "--quiet", "--detach", self.base), self.repo)
        path = self.repo / "cards/knights.txt"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("repaired implementation\n")
        evidence_path = aggregate_evidence_path(replacement["set_code"])
        evidence = self.repo / evidence_path
        records = card_evidence.parse_aggregate(evidence)
        oracle_id = replacement["cards"][0]["oracle_id"]
        records[oracle_id] = [
            f"{oracle_id}|-|-|import|{store.sha256_bytes(replacement['job_id'].encode())}"
        ]
        evidence.write_bytes(card_evidence.assemble_bytes(records))
        run(("git", "add", "."), self.repo)
        run(("git", "commit", "--quiet", "-m", "repair"), self.repo)
        commit = output(("git", "rev-parse", "HEAD"), self.repo)
        bundle = self.root / "repair.bundle"
        run(("git", "bundle", "create", str(bundle), "HEAD", f"^{self.base}"), self.repo)
        value = {"base_commit": self.base, "commit": commit, "tree": output(("git", "rev-parse", "HEAD^{tree}"), self.repo),
                 "bundle": str(bundle), "bundle_sha256": store.sha256(bundle),
                 "changed_paths": sorted(["cards/knights.txt", evidence_path])}
        with closing(store.connect(self.db)) as db, db:
            identity = store.record_candidate(db, replacement["job_id"], None, value)
            db.execute("UPDATE candidates SET status='verified' WHERE id=?", (identity,))
            db.execute("UPDATE jobs SET status='verified-candidate',candidate_json=?,verification_json=? WHERE id=?", (
                json.dumps(value), json.dumps({"status": "passed", "candidate_commit": commit, "bundle_sha256": value["bundle_sha256"]}),
                replacement["job_id"],
            ))
        return identity

    def test_verified_repair_retains_history_and_requires_fresh_review(self):
        self.assertEqual(self.admit()["status"], "admitted")
        self.assertEqual(self.admit()["status"], "already-admitted")
        self.assertEqual(repair.complete(self.db, self.epoch)["status"], "waiting")
        with self.assertRaisesRegex(ValueError, "not independently verified"):
            self.build_once("premature")
        candidate = self.validated_replacement()
        self.assertEqual(repair.complete(self.db, self.epoch)["status"], "applied")
        self.assertEqual(repair.complete(self.db, self.epoch)["status"], "no-pending-repair")
        with closing(store.connect(self.db)) as db:
            self.assertTrue(repair.can_resume(db, self.epoch, self.build["build_id"]))
            self.assertFalse(repair.can_resume(db, self.epoch, "another-build"))
            self.assertEqual(db.execute("SELECT status FROM candidates WHERE id=?", (self.candidate,)).fetchone()[0], "superseded")
            self.assertEqual(db.execute("SELECT disposition FROM epoch_candidates WHERE candidate_id=?", (self.candidate,)).fetchone()[0], "superseded")
            self.assertEqual(db.execute("SELECT candidate_id FROM epoch_candidates WHERE disposition='selected'").fetchone()[0], candidate)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM claims WHERE job_id=?", (self.original["job_id"],)).fetchone()[0], 0)
        require = semantic.require_review
        with mock.patch.object(builder, "materialize_snapshots"), mock.patch.object(
            semantic, "require_review", side_effect=lambda *args: require(*args, timeout=0),
        ):
            rebuilt = self.build_once("repaired")
        self.assertEqual(rebuilt["status"], "waiting-review", rebuilt["reason"])
        self.assertTrue(any(s["stage"] == f"focused:{candidate}" for s in rebuilt["stages"]))
        with closing(store.connect(self.db)) as db:
            reviews = [json.loads(r[0]) for r in db.execute("SELECT job_json FROM jobs WHERE kind='semantic-review'")]
        self.assertEqual(len(reviews), 2)
        self.assertEqual(len({r["lineage_id"] for r in reviews}), 1)
        self.assertEqual(len({r["base_ref"] for r in reviews}), 2)

    def test_wrong_source_or_intake_and_owner_conflicts_are_atomic(self):
        original = copy.deepcopy(self.manifest)
        mutations = [
            lambda m: m.update(failed_build_id="wrong"),
            lambda m: m["replacements"][0].update(commit="0" * 40),
            lambda m: m["replacements"][0]["job"].update(base_ref="0" * 40),
            lambda m: m["replacements"][0]["job"]["cards"][0].update(name="Another card"),
            lambda m: m["replacements"][0]["job"]["path_grant"].update(exact=["unrelated.txt"], required=["unrelated.txt"], max_changed_files=1),
        ]
        for mutate in mutations:
            self.manifest = copy.deepcopy(original)
            mutate(self.manifest)
            with self.assertRaises(ValueError):
                self.admit()
        self.manifest = original
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO owner_reservations VALUES(?,?,?,?,?,?)", (
                "path:crates/example/src/state.rs", "other-worker", "active work", 1, store.now(), store.now(),
            ))
        with self.assertRaisesRegex(ValueError, "existing ownership"):
            self.admit()
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(db.execute("SELECT id FROM jobs WHERE id='repair-knights-one'").fetchone())
            self.assertEqual(db.execute("SELECT COUNT(*) FROM claims WHERE job_id=?", (self.original["job_id"],)).fetchone()[0],
                             len(store.job_requirement_rows(self.original)))

    def test_failed_repair_or_mismatched_validation_never_replaces_source(self):
        self.admit()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='needs_review' WHERE id='repair-knights-one'")
        self.assertEqual(repair.complete(self.db, self.epoch)["status"], "blocked")
        self.validated_replacement()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET verification_json='{}' WHERE id='repair-knights-one'")
        with self.assertRaisesRegex(ValueError, "validation does not match"):
            repair.complete(self.db, self.epoch)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT candidate_id FROM epoch_candidates WHERE disposition='selected'").fetchone()[0], self.candidate)

    def test_review_budget_and_refusals_are_not_retryable(self):
        with closing(store.connect(self.db)) as db, db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (self.manifest["review_id"],)).fetchone()
            value = json.loads(row["job_json"])
            value["job_id"] = "another-review"
            db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                       "VALUES(?,?,'semantic-review','A',0,'failed',?,?,?)", (value["job_id"], row["wave_id"], json.dumps(value), store.now(), store.now()))
        with self.assertRaisesRegex(ValueError, "budget exhausted"):
            self.admit()

    def test_canary_wait_invokes_validator_and_applies_without_manual_poll(self):
        self.admit()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='candidate-unverified' WHERE id='repair-knights-one'")
        validator = mock.Mock(side_effect=self.validated_replacement)
        repair.finish_pending(self.db, self.base, {"prompt": "test"}, validator, timeout=10, poll=0)
        validator.assert_called_once()
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(repair.pending(db, self.epoch))

    def test_active_canary_authority_is_required_for_repair_handoff(self):
        self.admit()
        with closing(store.connect(self.db)) as db, db:
            store.acquire_lease_authority(db, "canary-owner")
            db.execute("UPDATE jobs SET status='candidate-unverified' WHERE id='repair-knights-one'")
        validator = mock.Mock(side_effect=self.validated_replacement)
        for authority in (None, "wrong-canary"):
            with self.assertRaisesRegex(ValueError, "another lease authority"):
                repair.finish_pending(self.db, self.base, {"prompt": "test"}, validator, authority=authority)
        validator.assert_not_called()
        repair.finish_pending(self.db, self.base, {"prompt": "test"}, validator, authority="canary-owner", timeout=10)
        validator.assert_called_once()
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(repair.pending(db, self.epoch))

    def test_canary_wait_does_not_retry_or_validate_failed_edits(self):
        self.admit()
        validator = mock.Mock()
        with self.assertRaisesRegex(ValueError, "timed out"):
            repair.finish_pending(self.db, self.base, {"prompt": "test"}, validator, timeout=0)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='refused' WHERE id='repair-knights-one'")
        with self.assertRaisesRegex(ValueError, "owner action"):
            repair.finish_pending(self.db, self.base, {"prompt": "test"}, validator, timeout=0)
        validator.assert_not_called()

    def test_retained_foundation_links_require_exact_candidate_and_digest(self):
        context, frozen = builder.epoch_context(self.db, self.epoch)
        oracle = ORACLES[0]
        value = {
            "contract": "card-foundation-evidence-repair-v1", "epoch_id": self.epoch,
            "base_commit": self.base, "failed_build_id": "previous-publication", "reviewed_by": "owner", "reason": "Select proof.",
            "candidates": [{"candidate_id": self.candidate, "commit": context[0]["candidate"]["commit_hash"],
                            "cards": {oracle: {"foundation_cases": ["foundation.shared-rule"], "reason": "Same semantics."}}}],
        }
        path = self.root / "foundations.json"
        path.write_text(json.dumps(value))
        foundations.record_repair(self.db, self.build["build_id"], path, value)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(foundations.retained_cases(db, self.epoch, context), {oracle: ["foundation.shared-rule"]})
            self.assertEqual(foundations.retained_cases(db, self.epoch, []), {})
            stale = copy.deepcopy(context)
            stale[0]["candidate"]["commit_hash"] = "0" * 40
            with self.assertRaisesRegex(ValueError, "commit changed"):
                foundations.retained_cases(db, self.epoch, stale)
            path.write_text("{}")
            with self.assertRaisesRegex(ValueError, "missing or corrupt"):
                foundations.retained_cases(db, self.epoch, context)


class FoundationPublicationAcceptanceTests(unittest.TestCase):
    def test_only_reviewed_foundation_field_can_differ_in_delivery(self):
        with tempfile.TemporaryDirectory() as directory:
            repo, base = create_repo(Path(directory) / "repo")
            oracle = ORACLES[0]
            path = f"fixtures/card-support/FEM/cards/{oracle[:2]}/{oracle}.json"
            source = {"oracle_id": oracle, "foundation_cases": [], "status": "implemented"}
            file = repo / path
            file.parent.mkdir(parents=True)
            file.write_text(json.dumps(source))
            run(("git", "add", "."), repo)
            run(("git", "commit", "--quiet", "-m", "candidate"), repo)
            commit = output(("git", "rev-parse", "HEAD"), repo)
            context = {"candidate": {"id": "one:g1", "commit_hash": commit}, "paths": [path],
                       "job": {"set_code": "FEM", "cards": [{"oracle_id": oracle}]}}
            evidence = {oracle: ["foundation.state-trigger", "foundation.ability-owner"]}
            for name, delivered, allowed in (
                ("proof", {**source, "foundation_cases": sorted(evidence[oracle])}, True),
                ("unsorted-proof", {**source, "foundation_cases": evidence[oracle]}, False),
                ("duplicate-proof", {**source, "foundation_cases": sorted(evidence[oracle] * 2)}, False),
                ("status", {**source, "foundation_cases": evidence[oracle], "status": "broken"}, False),
                ("wrong-proof", {**source, "foundation_cases": ["foundation.other"]}, False),
            ):
                file.write_text(json.dumps(delivered))
                run(("git", "add", "."), repo)
                run(("git", "commit", "--quiet", "-m", name), repo)
                delivery = output(("git", "rev-parse", "HEAD"), repo)
                with self.assertRaisesRegex(ValueError, "delivery differs"):
                    epoch.verify_candidate_in_delivery(context, delivery, repo)
                if allowed:
                    epoch.verify_candidate_in_delivery(context, delivery, repo, evidence=evidence)
                else:
                    with self.assertRaisesRegex(ValueError, "delivery differs"):
                        epoch.verify_candidate_in_delivery(context, delivery, repo, evidence=evidence)
