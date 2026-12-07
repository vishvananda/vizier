"""Real policy blobs and frozen receipts permit one evidence-only review."""

from contextlib import closing
import json
import os
import unittest
from unittest import mock

import test_card_agent_test_budget as policy_fixtures
from test_card_agent_epoch_build import (
    ORACLES,
    aggregate_evidence_path,
    builder,
    epoch,
    job,
    output,
    run,
    seed_candidate,
)
from test_card_agent_canary import seed_frozen_review
import card_agent_lane_epoch as progression
import card_agent_lane_owner_evidence as continuation
import card_agent_lanes as lanes
import card_agent_policy_evidence as policy
import card_agent_review_evidence as evidence
import card_agent_semantic_gate as semantic
import card_agent_store as store
from card_agent_profiles import lane_receipt
import card_evidence


class PolicyEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.fixture = policy_fixtures.TestBudgetMigrationTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.repo, self.root = self.fixture.repo, self.fixture.root
        self.base = self.fixture.git("rev-parse", "HEAD")
        policy_fixtures.budget.apply(self.repo)
        self.target = self.fixture.git("rev-parse", "HEAD")
        self.db = store.connect(self.root / "queue.sqlite")
        self.addCleanup(self.db.close)
        store.create_schema(self.db)

    def test_exact_policy_context_needs_no_legacy_retry_or_new_owner_grant(self):
        item, = policy.items(self.db, self.repo, evidence.binding(self.repo, self.base, self.target))
        value = json.loads(item["content"])
        self.assertEqual(value["policy_commit"], policy.POLICY_COMMIT)
        self.assertEqual({entry["path"] for entry in value["files"]}, set(policy.FILES))
        self.assertIn("The owner approved this headroom", value["approval_source"]["statement"])
        self.assertIn("No card grant", value["scope_limit"])
        self.assertIsNone(policy.historical_approval(self.db))
        self.assertIsNone(value["historical_approval"])
        with self.db:
            store.record_event(self.db, "job", "historical-policy-retry", "terminal-retry-authorized",
                {"policy_commit": policy.POLICY_COMMIT, "approved_by": "fixture-owner", "reason": "Approve ten-second headroom."})
        corroborated, = policy.items(self.db, self.repo, evidence.binding(self.repo, self.base, self.target))
        supplied = json.loads(corroborated["content"])["historical_approval"]
        self.assertEqual(supplied["job_id"], "historical-policy-retry")
        self.assertEqual(supplied["approved_by"], "fixture-owner")
        self.assertIn("not permission", supplied["scope_limit"])
        self.assertEqual(policy.items(self.db, self.repo, evidence.binding(self.repo, self.target, self.target)), [])

    def test_policy_evidence_rejects_other_blobs_and_wrong_target_tree(self):
        scope = evidence.binding(self.repo, self.base, self.target)
        with self.assertRaisesRegex(ValueError, "another target tree"):
            policy.items(self.db, self.repo, {**scope, "target_tree": "f" * 40})
        (self.repo / "scripts/verify.py").write_text("unapproved policy\n")
        self.fixture.git("commit", "-am", "Other policy")
        scope = evidence.binding(self.repo, self.base, self.fixture.git("rev-parse", "HEAD"))
        with self.assertRaisesRegex(ValueError, "approved blob"):
            policy.items(self.db, self.repo, scope)


class LaneOwnerEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.fixture = policy_fixtures.TestBudgetMigrationTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.repo, self.root = self.fixture.repo, self.fixture.root
        (self.repo / ".gitignore").write_text("/target\n")
        aggregate = self.repo / aggregate_evidence_path("DRK")
        aggregate.parent.mkdir(parents=True, exist_ok=True)
        aggregate.write_text(card_evidence.HEADER + "\n", encoding="utf-8")
        self.fixture.git("add", ".gitignore", str(aggregate.relative_to(self.repo)))
        self.fixture.git("commit", "-qm", "Ignore disposable build cache")
        self.base = self.fixture.git("rev-parse", "HEAD")
        self.database = self.root / "queue.sqlite"
        with closing(store.connect(self.database)) as db, db:
            store.create_schema(db)
            source = db.execute("INSERT INTO sources(kind,name,digest,uri,created_at) VALUES('test','DRK',?,'test',?)",
                                ("a" * 64, store.now())).lastrowid
            db.execute("INSERT INTO set_inventory(set_code,source_id,total_cards,implemented_cards,updated_at) "
                       "VALUES('DRK',?,20,0,?)", (source, store.now()))
        self.job = job("DRK", "example", ORACLES[0], "cards/example.txt")
        self.candidate = seed_candidate(self.database, self.root, self.repo, self.base, self.job)
        self.epoch = epoch.freeze_epoch(self.database, self.base, {"prompt": "test"}, self.root / "epoch.json",
                                        candidate_ids=[self.candidate], max_cards=2)["epoch_id"]
        self.owner = "evidence-parent"
        self.scope = {"authority": self.owner, "lane_id": "a", "generation": 1}
        seed_frozen_review(self.database, self.root, self.base)
        with closing(store.connect(self.database)) as db, db:
            store.acquire_lease_authority(db, self.owner)
            db.execute("INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,config_json,started_at,updated_at) "
                       "VALUES(?,'running','arn-atq-review',?,?,2,'{}',?,?)",
                       (self.owner, self.base, self.base, store.now(), store.now()))
            db.execute("UPDATE queue_control SET leasing_paused=0")
            for lane in ("a", "b"):
                lanes.create_lane(db, lane, self.owner, self.base, {"DRK": "a" * 64})
            lanes.bind_jobs(db, "a", 1, [self.job["job_id"]], self.owner)
            lanes.attach_epoch(db, "a", 1, self.epoch, self.owner)
            lanes.set_phase(db, "a", 1, "validating", self.owner)
            for key, kind in store.job_requirement_rows(self.job):
                db.execute("INSERT INTO claims(claim_key,claim_kind,job_id) VALUES(?,?,?)", (key, kind, self.job["job_id"]))
        self.stages = []
        with mock.patch.object(policy, "items", return_value=[]):
            first = self.build(1)
            self.assertEqual(first["status"], "waiting-review", first["reason"])
            with closing(store.connect(self.database)) as db:
                row = db.execute("SELECT * FROM jobs WHERE kind='semantic-review' AND json_extract(job_json,'$.lineage_id')=?",
                                 ("epoch-" + self.epoch,)).fetchone()
                self.review_id, self.review_job = row["id"], json.loads(row["job_json"])
            self.finish_review(self.review_id)
            second = self.build(2)
            self.assertEqual(second["status"], "failed", second["reason"])
            self.build_id = second["build_id"]
        with closing(store.connect(self.database)) as db, db:
            previous = {**self.review_job, "job_id": "retained-prior-review", "base_ref": self.base}
            db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                       "VALUES(?,'drk-wave','semantic-review','D',5,'needs_review',?,?,?)",
                       (previous["job_id"], store.canonical_json(previous), store.now(), store.now()))
            lanes.bind_jobs(db, "a", 1, [previous["job_id"]], self.owner, role="review")
            lanes.pause_lane(db, "a", 1, "missing operational-owner evidence", self.owner)
            store.record_event(db, "job", "historical-policy-retry", "terminal-retry-authorized",
                {"policy_commit": policy.POLICY_COMMIT, "approved_by": "fixture-owner", "reason": "Approve ten-second headroom."})
        self.controller = progression.LaneEpoch(self.database, "a", 1, self.owner, self.repo,
            self.root / "controller", {"prompt": "test"}, 2)

    def build(self, number):
        def runner(command, cwd, log, stage):
            self.stages.append(stage)
            if stage == "test-budget-policy":
                policy_fixtures.budget.apply(cwd)
            return {"stage": stage, "status": "passed"}
        with mock.patch.object(builder, "materialize_snapshots"), mock.patch.dict(os.environ,
                {"VIZIER_CARD_AGENT_EPOCH_TARGET_DIR": str(self.root / "cache")}):
            return builder.build_epoch(self.database, self.epoch, self.root / f"integration-{number}",
                f"card-agent/epoch-evidence-{number}", self.root / f"build-{number}.json", repo=self.repo,
                current_main=self.base, review_timeout=0, stage_runner=runner)

    def finish_review(self, review_id, decision="owner-review"):
        with closing(store.connect(self.database)) as db, db:
            row = db.execute("SELECT job_json FROM jobs WHERE id=?", (review_id,)).fetchone()
            review_job = json.loads(row[0])
            receipt = {"policy": continuation.POLICY, "job_digest": continuation.digest(review_job),
                "commit": review_job["base_ref"], "tree": output(("git", "rev-parse", review_job["base_ref"] + "^{tree}"), self.repo),
                "execution": lane_receipt("astra-review"), "wall_seconds": 1,
                "result": {"decision": "owner-review", "summary": "Supply policy approval separately from the card grant.",
                    "findings": [{"severity": "blocking", "owner": "scripts/verify.py", "counterexample": "Three-second tests now pass.",
                                  "repair": "Supply the exact operational-owner timing decision."}],
                    "evidence": [item["label"] for item in review_job["evidence"]]}}
            if decision == "approve":
                receipt["result"].update(decision="approve", findings=[], summary="Exact policy evidence is supplied; card semantics pass.")
            path = self.root / (review_id + ".json")
            path.write_text(store.canonical_json(receipt))
            checksum = store.register_artifact(db, path, "application/json")
            db.execute("UPDATE jobs SET status=?,result_json=? WHERE id=?",
                       ("reviewed" if decision == "approve" else "needs_review", store.canonical_json(receipt), review_id))
            store.record_event(db, "job", review_id, "semantic-review-finished",
                               {"artifact_digest": checksum, "receipt_digest": continuation.digest(receipt)})

    def authorize(self, **keywords):
        return continuation.authorize(self.database, self.epoch, self.review_id, self.repo,
            approved_by="fixture-owner", reason="Deliver the retained approved timing policy; review unchanged code once.",
            **(keywords or self.scope))

    def history(self):
        with closing(store.connect(self.database)) as db:
            return {table: [dict(row) for row in db.execute("SELECT * FROM " + table + " ORDER BY rowid")]
                    for table in ("candidates", "candidate_lifecycle", "attempts", "validations", "claims", "epoch_candidates")}

    def test_authorize_resume_adds_one_exact_review_without_repeating_checks_or_edit_work(self):
        before, stages = self.history(), list(self.stages)
        approval = self.authorize()
        self.assertEqual(self.authorize(), approval)
        self.assertEqual(self.history(), before)
        with closing(store.connect(self.database)) as db, db:
            original = dict(db.execute("SELECT * FROM jobs WHERE id=?", (self.review_id,)).fetchone())
            peer = lanes.lane(db, "b")
            lanes.resume_lane(db, "a", 1, self.owner)
        self.assertEqual(self.controller.tick()["status"], "build")
        rebuilt = self.build(3)
        self.assertEqual(rebuilt["status"], "waiting-review", rebuilt["reason"])
        self.assertEqual(self.stages, stages)
        self.assertEqual(self.controller.tick()["status"], "waiting-review")
        with closing(store.connect(self.database)) as db:
            self.assertEqual(continuation.review_ids(db, self.epoch), sorted([self.review_id, "retained-prior-review", approval["review_id"]]))
            row = db.execute("SELECT * FROM jobs WHERE id=?", (approval["review_id"],)).fetchone()
            reviewed = json.loads(row["job_json"])
            self.assertEqual(reviewed["base_ref"], self.review_job["base_ref"])
            self.assertEqual(reviewed["evidence"][:-1], self.review_job["evidence"])
            self.assertEqual(reviewed["evidence"][-1]["label"], policy.LABEL)
            self.assertEqual(dict(db.execute("SELECT * FROM jobs WHERE id=?", (self.review_id,)).fetchone()), original)
            self.assertEqual(lanes.lane(db, "b"), peer)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='review-owner-authorized'").fetchone()[0], 1)
        self.assertEqual(self.history(), before)
        self.finish_review(approval["review_id"])
        again = self.build(4)
        self.assertEqual(again["status"], "failed")
        self.assertEqual(self.controller.tick()["status"], "paused")

    def test_paused_lane_and_exact_identity_are_required_without_pausing_peer(self):
        for changed in ({**self.scope, "lane_id": "b"}, {**self.scope, "generation": 2}, {**self.scope, "authority": "other"}):
            with self.subTest(scope=changed), self.assertRaises(ValueError):
                self.authorize(**changed)
        with closing(store.connect(self.database)) as db, db:
            lanes.resume_lane(db, "a", 1, self.owner)
        with self.assertRaisesRegex(ValueError, "paused lane"):
            self.authorize()

    def test_new_approval_still_runs_production_gate_and_keeps_claims_unpublished(self):
        approval = self.authorize()
        before = self.history()
        with closing(store.connect(self.database)) as db, db:
            lanes.resume_lane(db, "a", 1, self.owner)
        self.assertEqual(self.build(3)["status"], "waiting-review")
        self.finish_review(approval["review_id"], "approve")
        report = self.build(4)
        self.assertEqual(report["status"], "ready", report["reason"])
        self.assertEqual(report["production_gate_count"], 1)
        self.assertEqual(sum(stage == "production-gate" for stage in self.stages), 1)
        self.assertEqual(self.history(), before)
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT status FROM epochs WHERE id=?", (self.epoch,)).fetchone()[0], "frozen")

    def test_claim_or_frozen_boundary_change_during_prepare_fails_cas(self):
        original = policy.items
        def raced(db, repo, scope):
            result = original(db, repo, scope)
            with closing(store.connect(self.database)) as other, other:
                other.execute("DELETE FROM claims WHERE claim_key=(SELECT MIN(claim_key) FROM claims)")
            return result
        with mock.patch.object(policy, "items", side_effect=raced), self.assertRaises(ValueError):
            self.authorize()
        with closing(store.connect(self.database)) as db:
            self.assertIsNone(continuation.ticket(db, self.epoch))

    def test_enqueue_rechecks_ticket_and_claims_inside_transaction(self):
        self.authorize()
        with closing(store.connect(self.database)) as db, db:
            value = continuation.ticket(db, self.epoch)
            lanes.resume_lane(db, "a", 1, self.owner)
            authorization = continuation.review_authorization(db, value["next_review"])
            continuation.require_enqueue(db, value["next_review"], authorization, continuation.digest(value), self.scope)
            with self.assertRaises(ValueError):
                continuation.require_enqueue(db, value["next_review"], authorization, "0" * 64, self.scope)
            db.execute("DELETE FROM claims WHERE claim_key=(SELECT MIN(claim_key) FROM claims)")
            with self.assertRaises(ValueError):
                continuation.require_enqueue(db, value["next_review"], authorization, continuation.digest(value), self.scope)

    def test_ticket_does_not_cover_changed_generation_epoch_or_source_pins(self):
        self.authorize()
        with closing(store.connect(self.database)) as db, db:
            value = continuation.ticket(db, self.epoch)
            lanes.resume_lane(db, "a", 1, self.owner)
            for field, replacement in (("generation", 2), ("active_epoch_id", None),
                                        ("base_commit", "f" * 40), ("source_digests_json", '{"DRK":"changed"}')):
                with self.subTest(field=field):
                    db.execute("SAVEPOINT changed")
                    db.execute("UPDATE pipeline_lanes SET " + field + "=? WHERE id='a'", (replacement,))
                    with self.assertRaises(ValueError):
                        continuation.review_authorization(db, value["next_review"])
                    db.execute("ROLLBACK TO changed")
                    db.execute("RELEASE changed")

    def test_changed_or_non_policy_owner_review_cannot_use_timing_evidence(self):
        with closing(store.connect(self.database)) as db, db:
            row = db.execute("SELECT result_json FROM jobs WHERE id=?", (self.review_id,)).fetchone()
            receipt = json.loads(row[0])
            receipt["result"]["findings"][0]["owner"] = "crates/vizier-magic/src/game/resolve.rs"
            path = self.root / "non-policy-review.json"
            path.write_text(store.canonical_json(receipt))
            checksum = store.register_artifact(db, path, "application/json")
            db.execute("UPDATE jobs SET result_json=? WHERE id=?", (store.canonical_json(receipt), self.review_id))
            store.record_event(db, "job", self.review_id, "semantic-review-finished",
                               {"artifact_digest": checksum, "receipt_digest": continuation.digest(receipt)})
        with self.assertRaisesRegex(ValueError, "non-policy findings"):
            self.authorize()


if __name__ == "__main__":
    unittest.main()
