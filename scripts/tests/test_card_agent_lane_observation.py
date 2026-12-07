"""A trusted external tip is only a reconciliation target, never a green pin."""

from contextlib import closing
import importlib
import json
from pathlib import Path
import unittest
from unittest import mock

from card_agent_fixtures import LANE_PUBLICATION as fixtures
import card_agent_baseline as baseline
import card_agent_lane_observation as observation
import card_agent_lane_publication as publication
import card_agent_lanes as lanes
import card_agent_publish as publisher
import card_agent_reports as reports
import card_agent_review as review
import card_agent_semantic_gate as semantic
import card_agent_store as store
from card_agent_profiles import lane_receipt

builder = fixtures.builder
delivery = importlib.import_module("card-agent-lane-publish")
helpers = fixtures.publication.helpers


class LaneObservationTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.LanePublicationTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo, self.root = self.fixture.db, self.fixture.repo, self.fixture.root
        self.owner, self.base, self.build = self.fixture.owner, self.fixture.base, self.fixture.build
        self.ledger = self.fixture.fixture.ledger
        builder.accept_build(self.db, self.build, self.repo)
        contexts, epoch = builder.epoch_context(self.db, self.fixture.epoch_id)
        builder.checkpoints.retain(self.db, epoch, contexts, self.repo, self.root / "initial-checkpoint", {
            "stages": self.fixture.fixture.report()["stages"], "semantic_reviews": [],
            "primary_tree": publisher.exact_commit(self.repo, self.fixture.target),
            "alternate_tree": publisher.exact_commit(self.repo, self.fixture.target),
            "publication_base": self.base, "rebase_count": 0})
        with closing(store.connect(self.db)) as db:
            publication.mark_ready(db, "a", 1, self.build, self.owner)
            lanes.pause_lane(db, "b", 1, "blocked peer foundation", self.owner)
            self.peer = lanes.lane(db, "b")
        self.external = self.root / "external"
        helpers.run(("git", "clone", "--quiet", "--no-checkout", str(self.fixture.fixture.remote), str(self.external)), self.root)
        helpers.run(("git", "checkout", "--quiet", "--detach", "origin/main"), self.external)
        helpers.run(("git", "config", "user.name", "External fixture"), self.external)
        helpers.run(("git", "config", "user.email", "fixture@example.test"), self.external)
        self.reviews, self.stages = [], []

    def advance(self, name="external"):
        before = helpers.output(("git", "rev-parse", "HEAD"), self.external)
        commit = helpers.commit_change(self.external, before, name + ".txt", name + "\n")
        helpers.run(("git", "push", "--quiet", "origin", commit + ":refs/heads/main"), self.external)
        return commit

    def prepare(self):
        return observation.prepare(self.db, "a", 1, self.owner, self.repo, self.ledger)

    def parent_base(self):
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "b"), self.peer)
            self.assertEqual(lanes.lane(db, "a")["base_commit"], self.base)
            return db.execute("SELECT current_base FROM canary_runs WHERE id=?", (self.owner,)).fetchone()[0]

    def approve(self, database, epoch, contexts, repo, base, stages, **kwargs):
        target = publisher.git(repo, "rev-parse", "HEAD")
        tree = publisher.exact_commit(repo, target)
        if target == self.fixture.target and base == self.base:
            self.reviews.append((base, target, tree))
            return self.fixture.fixture.report()["semantic_reviews"][0]
        job = semantic.review_job(repo, base, target, "Fixture exact-tree review", f"epoch-{epoch['id'][:70]}", {"stages": stages})
        semantic.enqueue(database, "drk-wave", job, lane_id="a", generation=1, authority=self.owner)
        receipt = {"policy": review.POLICY, "job_digest": review.digest(job), "commit": target, "tree": tree,
            "result": {"decision": "approve", "summary": "Fixture approved exact delivery.", "findings": [],
                       "evidence": [value["label"] for value in job["evidence"]]},
            "execution": lane_receipt("astra-review")}
        with closing(store.connect(database)) as db, db:
            db.execute("UPDATE jobs SET status='reviewed',result_json=? WHERE id=?", (json.dumps(receipt), job["job_id"]))
        self.reviews.append((base, target, tree))
        return {"commit": target, "tree": tree, "job_id": job["job_id"], "receipt_digest": review.digest(receipt)}

    def stage(self, command, cwd, log, stage):
        self.stages.append(stage)
        value = {"stage": stage, "status": "passed"}
        if stage.endswith("production-gate"):
            path = Path(command[command.index("--report") + 1])
            path.write_text(json.dumps({"schema_version": 1, "lane": "required", "verification_lane": "production-integration",
                "failures": [], "failed_stage": None, "worktree_changed": False, "budgets_enforced": True,
                "git": {"commit": publisher.git(cwd, "rev-parse", "HEAD")},
                "stages": [{"name": name, "result_code": 0} for name in sorted(baseline.STAGES)]}))
            value["gate_report"] = reports.describe(path)
        return value

    def rebuild(self, expected):
        with mock.patch.object(builder, "materialize_snapshots"), mock.patch.object(builder, "require_capacity"), \
             mock.patch.object(builder, "review_epoch", side_effect=self.approve):
            result = builder.build_epoch(self.db, self.fixture.epoch_id, self.root / "reconciliation-worktree",
                "card-agent/epoch-external-reconciliation", self.root / "reconciled.json", repo=self.repo,
                current_main=expected, review_timeout=0, stage_runner=self.stage)
        self.assertEqual(result["status"], "ready", result["reason"])
        self.assertEqual(result["rebase_count"], 1)
        self.assertEqual(result["publication_base"], expected)
        builder.accept_build(self.db, result["build_id"], self.repo)
        with closing(store.connect(self.db)) as db:
            publication.mark_ready(db, "a", 1, result["build_id"], self.owner)
        return result

    def test_external_main_is_reconciled_reviewed_gated_and_published_without_retargeting_peer(self):
        old_report = (self.root / "first-build.json").read_bytes()
        checkout = publisher.git(self.repo, "rev-parse", "HEAD")
        refs = publisher.git(self.repo, "show-ref")
        external = self.advance()
        planned = self.prepare()
        self.assertEqual(planned["status"], "reconciling")
        self.assertEqual(planned["expected_main"], external)
        self.assertEqual(publisher.git(self.repo, "rev-parse", "HEAD"), checkout)
        self.assertEqual(publisher.git(self.repo, "show-ref"), refs)
        self.assertEqual(self.parent_base(), self.base)
        with closing(store.connect(self.db)) as db:
            with self.assertRaises(ValueError):
                lanes._accepted_base(db, lanes._parent(db, self.owner), external)
        result = self.rebuild(external)
        self.assertEqual(len(self.reviews), 1)
        self.assertEqual(self.reviews[-1], (external, result["delivery_commit"], result["delivery_tree"]))
        self.assertNotIn("production-gate", self.stages)
        self.assertEqual(self.stages.count("rebase-production-gate"), 1)
        reused = [stage for stage in result["stages"] if stage["stage"] == "reuse-accepted-validation"]
        self.assertEqual(reused[0]["proof"]["build_id"], self.build)
        self.assertIn("rebase-production-gate", self.stages)
        self.assertIn("rebase-characterization", self.stages)
        self.assertEqual(self.parent_base(), self.base)
        with closing(store.connect(self.db)) as db:
            with self.assertRaisesRegex(ValueError, "trusted lane observation"):
                publication.acquire_publisher(db, "a", 1, self.owner, "without-observation", external)
        lease = self.prepare()["lease"]
        delivered = delivery.deliver(self.db, lease["token"], lease["owner"], external, self.repo, self.ledger)
        self.assertEqual(delivered["status"], "published")
        self.assertEqual(self.fixture.fixture.tip(), result["delivery_commit"])
        self.assertEqual(self.parent_base(), result["delivery_commit"])
        self.assertEqual((self.root / "first-build.json").read_bytes(), old_report)

    def test_second_remote_advance_does_not_retarget_or_spend_a_second_reconciliation(self):
        external = self.advance()
        self.prepare()
        self.rebuild(external)
        newer = self.advance("another-owner")
        with closing(store.connect(self.db)) as db:
            events = db.execute("SELECT COUNT(*) FROM events").fetchone()[0]
        with self.assertRaisesRegex(ValueError, "allowance exhausted"):
            self.prepare()
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events").fetchone()[0], events)
            retained = json.loads(db.execute("SELECT payload_json FROM events WHERE event_type='lane-reconciliation-started'").fetchone()[0])
            self.assertEqual(retained["expected_main"], external)
        self.assertEqual(self.fixture.fixture.tip(), newer)
        self.assertEqual(self.parent_base(), self.base)

    def test_reuse_requires_exact_observation_checkpoint_and_candidate_selection(self):
        external = self.advance()
        self.prepare()
        contexts, epoch = builder.epoch_context(self.db, self.fixture.epoch_id)
        checkpoint = builder.checkpoints.restore(self.db, epoch, contexts, self.repo)
        for target, candidates, saved in (
                (self.base, contexts, checkpoint),
                (external, [], checkpoint),
                (external, contexts, {**checkpoint, "tree": "f" * 40}),
                (external, contexts, {**checkpoint, "rebase_count": 1})):
            with self.subTest(target=target, candidates=len(candidates), saved=saved["tree"]), self.assertRaisesRegex(ValueError, "exact checkpoint"):
                builder.checkpoints.accepted_reconciliation(self.db, epoch, candidates, self.repo, target, saved)
        self.assertEqual(self.parent_base(), self.base)

    def test_reuse_rejects_corrupt_gate_before_creating_another_build(self):
        external = self.advance()
        self.prepare()
        with closing(store.connect(self.db)) as db:
            row = db.execute("SELECT report_digest FROM epoch_builds WHERE id=?", (self.build,)).fetchone()
            report = json.loads(observation.artifact(db, row[0]).read_text())
            gate = next(stage["gate_report"] for stage in report["stages"] if stage["stage"].endswith("production-gate"))
            path = observation.artifact(db, gate["sha256"])
        path.write_bytes(path.read_bytes() + b"\n")
        with self.assertRaisesRegex(ValueError, "corrupt|changed"):
            self.rebuild(external)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM epoch_builds").fetchone()[0], 1)
        self.assertEqual(self.stages, [])

    def test_reuse_cannot_cross_a_later_build_or_late_acceptance_change(self):
        external = self.advance()
        self.prepare()
        contexts, epoch = builder.epoch_context(self.db, self.fixture.epoch_id)
        checkpoint = builder.checkpoints.restore(self.db, epoch, contexts, self.repo)
        with self.assertRaisesRegex(ValueError, "accepted validation changed"):
            builder.start_build(self.db, epoch, contexts, "card-agent/epoch-wrong-proof", self.root / "wrong-proof", "fixture",
                                previous_accepted="different-build")
        newer = builder.start_build(self.db, epoch, contexts, "card-agent/epoch-newer", self.root / "newer", "fixture")
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE epoch_builds SET status='failed',failure_reason='retained failure' WHERE id=?", (newer,))
        self.assertIsNone(builder.checkpoints.accepted_reconciliation(self.db, epoch, contexts, self.repo, external, checkpoint))

    def test_changed_observation_or_remote_cannot_authorize_a_push(self):
        lease = self.prepare()["lease"]
        with closing(store.connect(self.db)) as db:
            payload = json.loads(db.execute("SELECT payload_json FROM events WHERE event_type='lane-publisher-acquired'").fetchone()[0])
            saved = lanes.lane(db, "a")
            with self.assertRaisesRegex(ValueError, "observation differs"):
                observation.require_observation(db, payload["observation_digest"], saved, "f" * 40)
            path = observation.artifact(db, payload["observation_digest"])
        other = self.root / "other-remote.git"
        helpers.run(("git", "clone", "--quiet", "--bare", str(self.fixture.fixture.remote), str(other)), self.root)
        helpers.run(("git", "remote", "set-url", "--push", "origin", str(other)), self.repo)
        with mock.patch.object(publisher, "push", side_effect=AssertionError("wrong remote push")), \
             self.assertRaisesRegex(ValueError, "remote differs"):
            delivery.deliver(self.db, lease["token"], lease["owner"], self.base, self.repo, self.ledger)
        self.assertEqual(list(self.ledger.glob("*.intent.json")), [])
        path.write_text("{}")
        with self.assertRaisesRegex(ValueError, "missing or corrupt"):
            delivery.deliver(self.db, lease["token"], lease["owner"], self.base, self.repo, self.ledger)
        self.assertEqual(self.parent_base(), self.base)

    def test_move_during_observation_spends_no_reconciliation(self):
        first = self.advance()
        real_remote = publisher.remote_main
        reads = []
        def moved(repo, url):
            reads.append(1)
            if len(reads) == 2:
                self.advance("racing-observation")
            return real_remote(repo, url)
        with mock.patch.object(publisher, "remote_main", side_effect=moved), \
             self.assertRaisesRegex(ValueError, "changed during observation"):
            self.prepare()
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='lane-main-observed'").fetchone()[0], 0)
            self.assertEqual(lanes.lane(db, "a")["phase"], "ready")
        self.assertNotEqual(self.fixture.fixture.tip(), first)
        self.assertEqual(self.parent_base(), self.base)

    def test_ledger_only_unresolved_intent_blocks_before_observation_or_supersession(self):
        value, _ = publisher.binding(self.db, self.build, self.repo, self.base, "origin", publisher.BRANCH)
        with publisher.locked(self.ledger, self.repo):
            intent, _ = publisher.paths(self.ledger, value)
            publisher.retain(intent, store.canonical_json({"contract": publisher.CONTRACT, "kind": "intent", "binding": value}).encode())
        self.advance()
        with self.assertRaisesRegex(ValueError, "intent is unresolved"):
            self.prepare()
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type IN ('lane-main-observed','lane-reconciliation-started')").fetchone()[0], 0)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM epoch_builds").fetchone()[0], 1)
        self.assertEqual(self.parent_base(), self.base)

    def test_durable_intent_fences_low_level_reconciliation_and_builder(self):
        with closing(store.connect(self.db)) as db:
            lease = publication.acquire_publisher(db, "a", 1, self.owner, "lane-publisher", self.base)
        contexts, epoch = builder.epoch_context(self.db, self.fixture.epoch_id)
        with self.assertRaisesRegex(ValueError, "intent must be resolved"):
            builder.start_build(self.db, epoch, contexts, "card-agent/epoch-racing-intent", self.root / "racing-intent", "fixture")
        with mock.patch.object(publisher, "push", side_effect=ValueError("failed push")), self.assertRaisesRegex(ValueError, "failed push"):
            delivery.deliver(self.db, lease["token"], lease["owner"], self.base, self.repo, self.ledger)
        with closing(store.connect(self.db)) as db:
            publication.release_publisher(db, lease["token"], lease["owner"], self.base, "retain failed push")
            with self.assertRaisesRegex(ValueError, "intent must be resolved"):
                publication.begin_reconciliation(db, "a", 1, "f" * 40, self.owner)
        contexts, epoch = builder.epoch_context(self.db, self.fixture.epoch_id)
        with self.assertRaisesRegex(ValueError, "intent must be resolved"):
            builder.start_build(self.db, epoch, contexts, "card-agent/epoch-forbidden", self.root / "forbidden", "fixture")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM epoch_builds").fetchone()[0], 1)

    def test_remote_cas_race_preserves_verified_claims_and_unresolved_intent(self):
        external = self.advance()
        self.prepare()
        self.rebuild(external)
        lease = self.prepare()["lease"]
        real_push = publisher.push
        raced = []
        def push(*args):
            raced.append(self.advance("race"))
            return real_push(*args)
        with mock.patch.object(publisher, "push", side_effect=push), self.assertRaisesRegex(ValueError, "normal publication push failed"):
            delivery.deliver(self.db, lease["token"], lease["owner"], external, self.repo, self.ledger)
        self.assertEqual(self.fixture.fixture.tip(), raced[0])
        self.fixture.pending()
        self.assertEqual(self.parent_base(), self.base)
        self.assertEqual(len(list(self.ledger.glob("*.intent.json"))), 1)
        self.assertEqual(list(self.ledger.glob("*.receipt.json")), [])

    def test_post_push_crash_recovers_original_observation_after_lease_expiry(self):
        external = self.advance()
        self.prepare()
        result = self.rebuild(external)
        lease = self.prepare()["lease"]
        real_retain = publisher.retain
        def crash(path, *args):
            if path.name.endswith(".receipt.json"):
                raise OSError("after push")
            return real_retain(path, *args)
        with mock.patch.object(publisher, "retain", side_effect=crash), self.assertRaisesRegex(OSError, "after push"):
            delivery.deliver(self.db, lease["token"], lease["owner"], external, self.repo, self.ledger)
        self.assertEqual(self.parent_base(), self.base)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE lane_publications SET lease_expires_at='2000-01-01T00:00:00+00:00' WHERE token=?", (lease["token"],))
        renewed = self.prepare()["lease"]
        self.assertNotEqual(renewed["token"], lease["token"])
        with mock.patch.object(publisher, "push", side_effect=AssertionError("duplicate push")):
            delivery.deliver(self.db, renewed["token"], renewed["owner"], external, self.repo, self.ledger)
        self.assertEqual(self.parent_base(), result["delivery_commit"])
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(observation._unfinished_publication(db))
            self.assertEqual(db.execute("SELECT completed_epochs FROM canary_runs WHERE id=?", (self.owner,)).fetchone()[0], 1)


if __name__ == "__main__":
    unittest.main()
