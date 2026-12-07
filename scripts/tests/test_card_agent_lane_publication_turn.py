"""Two actual lane deliveries share one main through serialized reconciliation."""

from contextlib import closing
import json
from types import SimpleNamespace
import unittest
from unittest import mock

import test_card_agent_lane_observation as observation_tests
import card_agent_lane_publication_turn as turn
import card_agent_lane_publication as publication
import card_agent_lane_observation as observation
import card_agent_lanes as lanes
import card_agent_store as store
from card_agent_profiles import lane_receipt
import card_agent_review as review
import card_agent_semantic_gate as semantic

builder = observation_tests.builder
publisher = observation_tests.publisher
delivery = observation_tests.delivery
helpers = observation_tests.helpers


class PublicationTurnTests(unittest.TestCase):
    def setUp(self):
        self.fixture = observation_tests.LaneObservationTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.database, self.repo, self.root = self.fixture.db, self.fixture.repo, self.fixture.root
        self.authority, self.base, self.ledger = self.fixture.owner, self.fixture.base, self.fixture.ledger
        self.epochs = {"a": self.fixture.fixture.epoch_id}

    def peer_ready(self):
        origin = self.fixture.fixture.fixture
        parsed = helpers.parsed_job
        with mock.patch.object(helpers, "parsed_job", side_effect=lambda *args, **kwargs:
                               parsed(*args, **kwargs, source_domain="compiler.peer")):
            peer_build, target, _ = origin.seed_delivery("peer", self.base, "DRK", helpers.ORACLES[1])
        report = json.loads((self.root / "peer-build.json").read_text())
        with closing(store.connect(self.database)) as db, db:
            lanes.resume_lane(db, "b", 1, self.authority)
            epoch_id = report["epoch_id"]
            self.epochs["b"] = epoch_id
            job_id = db.execute("SELECT c.job_id FROM candidates c JOIN epoch_candidates e ON e.candidate_id=c.id "
                                "WHERE e.epoch_id=?", (epoch_id,)).fetchone()[0]
            db.execute("UPDATE jobs SET status='verified-candidate' WHERE id=?", (job_id,))
            db.execute("UPDATE candidates SET status='verified' WHERE job_id=?", (job_id,))
            db.execute("UPDATE epochs SET status='frozen',delivery_commit=NULL,integration_head=NULL,source_digests_json=? WHERE id=?",
                       (store.canonical_json({"DRK": "b" * 64}), epoch_id))
            db.execute("UPDATE epoch_builds SET status='ready' WHERE id=?", (peer_build,))
            job = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (job_id,)).fetchone()[0])
            for key, kind in store.job_requirement_rows(job):
                db.execute("INSERT OR REPLACE INTO claims VALUES(?,?,?)", (key, job_id, kind))
            lanes.bind_jobs(db, "b", 1, [job_id], self.authority)
            lanes.attach_epoch(db, "b", 1, epoch_id, self.authority)
            lanes.bind_jobs(db, "b", 1, [report["semantic_reviews"][0]["job_id"]], self.authority, role="review")
        builder.accept_build(self.database, peer_build, self.repo)
        contexts, epoch = builder.epoch_context(self.database, epoch_id)
        builder.checkpoints.retain(self.database, epoch, contexts, self.repo, self.root / "peer-checkpoint", {
            "stages": report["stages"], "semantic_reviews": [], "primary_tree": publisher.exact_commit(self.repo, target),
            "alternate_tree": publisher.exact_commit(self.repo, target), "publication_base": self.base, "rebase_count": 0})
        with closing(store.connect(self.database)) as db:
            publication.mark_ready(db, "b", 1, peer_build, self.authority)

    def prepare(self, lane_id):
        return observation.prepare(self.database, lane_id, 1, self.authority, self.repo, self.ledger)

    def approve(self, database, epoch, contexts, repo, base, stages, **kwargs):
        target = publisher.git(repo, "rev-parse", "HEAD")
        tree = publisher.exact_commit(repo, target)
        job = semantic.review_job(repo, base, target, "Exact reconciled tree", f"epoch-{epoch['id'][:70]}", {"stages": stages})
        semantic.enqueue(database, "drk-wave", job, lane_id=self.rebuilding, generation=1, authority=self.authority)
        receipt = {"policy": review.POLICY, "job_digest": review.digest(job), "commit": target, "tree": tree,
            "result": {"decision": getattr(self, "decision", "approve"), "summary": "Exact tree reviewed.", "findings": [],
                       "evidence": [item["label"] for item in job["evidence"]]},
            "execution": lane_receipt("astra-review")}
        with closing(store.connect(database)) as db, db:
            db.execute("UPDATE jobs SET status=?,result_json=? WHERE id=?",
                ("reviewed" if receipt["result"]["decision"] == "approve" else "needs_review", json.dumps(receipt), job["job_id"]))
        if receipt["result"]["decision"] != "approve":
            # Use the real retained semantic-review polling path: rejection is
            # recorded by the builder as failure, not reclassified by the turn.
            semantic.require_review(database, "drk-wave", repo, base, target, "Exact reconciled tree",
                f"epoch-{epoch['id'][:70]}", {"stages": stages}, timeout=0,
                lane_id=self.rebuilding, generation=1, authority=self.authority)
        return {"commit": target, "tree": tree, "job_id": job["job_id"], "receipt_digest": review.digest(receipt)}

    def rebuild(self, lane_id, expected, *, failed=False):
        self.rebuilding = lane_id
        with mock.patch.object(builder, "materialize_snapshots"), mock.patch.object(builder, "require_capacity"), \
                mock.patch.object(builder, "review_epoch", side_effect=self.approve):
            result = builder.build_epoch(self.database, self.epochs[lane_id], self.root / (lane_id + "-rebased"),
                "card-agent/epoch-turn-" + lane_id, self.root / (lane_id + "-rebased.json"), repo=self.repo,
                current_main=expected, review_timeout=0, stage_runner=self.fixture.stage)
        self.assertEqual(result["status"], "failed" if failed else "ready", result["reason"])
        self.assertEqual(result["rebase_count"], 1)
        if failed:
            return result
        builder.accept_build(self.database, result["build_id"], self.repo)
        with closing(store.connect(self.database)) as db:
            publication.mark_ready(db, lane_id, 1, result["build_id"], self.authority)
        return result

    def publish(self, lane_id):
        lease = self.prepare(lane_id)["lease"]
        return delivery.deliver(self.database, lease["token"], lease["owner"], lease["expected_main"], self.repo, self.ledger)

    def test_two_ready_lanes_reconcile_once_each_and_publish_in_ready_order(self):
        self.peer_ready()
        external = self.fixture.advance()
        self.assertEqual(self.prepare("b")["status"], "waiting-publisher")
        self.assertEqual(self.prepare("a")["expected_main"], external)
        self.assertEqual(self.prepare("b")["status"], "waiting-publisher")
        with closing(store.connect(self.database)) as db:
            self.assertEqual(turn.active(db)["scope"]["lane_id"], "a")
            self.assertEqual(db.execute("SELECT COUNT(*) FROM lane_publications").fetchone()[0], 0)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE entity_id='b' AND event_type='lane-reconciliation-started'").fetchone()[0], 0)
        first = self.rebuild("a", external)
        self.assertEqual(self.prepare("b")["status"], "waiting-publisher")
        self.assertEqual(self.publish("a")["status"], "published")
        self.assertEqual(self.prepare("b")["expected_main"], first["delivery_commit"])
        second = self.rebuild("b", first["delivery_commit"])
        self.assertEqual(self.publish("b")["status"], "published")
        self.assertEqual(self.fixture.fixture.fixture.tip(), second["delivery_commit"])
        with closing(store.connect(self.database)) as db:
            self.assertIsNone(turn.active(db))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='lane-reconciliation-started'").fetchone()[0], 2)
            self.assertEqual([row[0] for row in db.execute("SELECT base_commit FROM pipeline_lanes ORDER BY id")], [self.base, self.base])

    def failed_build(self):
        build_id = self.epochs["a"] + ":build-2"
        report = {"contract": "card-agent-epoch-build-report-v1", "build_id": build_id, "epoch_id": self.epochs["a"],
            "status": "failed", "reason": "semantic review requires repair", "frozen_base": self.base,
            "publication_base": self.external, "rebase_count": 1, "delivery_commit": "", "delivery_tree": ""}
        path = self.root / "failed-reconciliation.json"
        path.write_text(json.dumps(report))
        with closing(store.connect(self.database)) as db, db:
            original = dict(db.execute("SELECT * FROM epoch_builds WHERE id=?", (self.fixture.build,)).fetchone())
            original.update(id=build_id, build_number=2, branch="card-agent/turn-failed", status="building", report_digest=None, finished_at=None)
            db.execute("INSERT INTO epoch_builds(" + ",".join(original) + ") VALUES(" + ",".join("?" for _ in original) + ")", tuple(original.values()))
        builder.finish_build(self.database, build_id, path, report)
        return build_id

    def test_terminal_failure_yields_but_pause_or_unknown_live_owner_does_not(self):
        self.peer_ready()
        self.external = self.fixture.advance()
        self.prepare("a")
        with closing(store.connect(self.database)) as db:
            lanes.pause_lane(db, "a", 1, "operator hold", self.authority)
        self.assertEqual(self.prepare("b")["status"], "waiting-publisher")
        failed = self.failed_build()
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET status='leased',worker='still-owned',lease_expires_at='2000-01-01' WHERE id=?", (self.fixture.fixture.job_id,))
        self.assertEqual(self.prepare("b")["status"], "waiting-publisher")
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET status='verified-candidate',worker=NULL,lease_expires_at=NULL WHERE id=?", (self.fixture.fixture.job_id,))
            before = dict(db.execute("SELECT * FROM epoch_builds WHERE id=?", (failed,)).fetchone())
        self.assertEqual(self.prepare("b")["status"], "reconciling")
        with closing(store.connect(self.database)) as db:
            self.assertEqual(dict(db.execute("SELECT * FROM epoch_builds WHERE id=?", (failed,)).fetchone()), before)
            self.assertEqual(turn.active(db)["scope"]["lane_id"], "b")
            self.assertTrue(lanes.lane(db, "a")["pause_reason"])
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE entity_id='a' AND event_type='lane-reconciliation-started'").fetchone()[0], 1)

    def test_pending_review_restart_and_catalog_guard_preserve_the_turn(self):
        self.peer_ready()
        self.fixture.advance()
        self.prepare("a")
        with closing(store.connect(self.database)) as db:
            held = turn.active(db)
        # Fresh module/DB reads, not parent memory, retain the same owner.
        self.assertEqual(self.prepare("b")["status"], "waiting-publisher")
        with closing(store.connect(self.database)) as db:
            self.assertEqual(turn.active(db), held)
            with self.assertRaisesRegex(ValueError, "publication turn"):
                turn.require_owner(db)
            with self.assertRaisesRegex(ValueError, "publication turn"):
                publication.acquire_publisher(db, "b", 1, self.authority, "foreign", self.base)

    def test_real_semantic_rejection_yields_only_after_builder_retains_failure(self):
        self.peer_ready()
        external = self.fixture.advance()
        self.prepare("a")
        self.decision = "owner-review"
        rejected = self.rebuild("a", external, failed=True)
        with closing(store.connect(self.database)) as db:
            reviews = [tuple(row) for row in db.execute("SELECT j.id,j.status,j.job_json,j.result_json FROM jobs j "
                "JOIN lane_jobs m ON m.job_id=j.id WHERE m.lane_id='a' AND j.status='needs_review'")]
            self.assertEqual(len(reviews), 1)
            self.assertEqual(json.loads(reviews[0][3])["result"]["decision"], "owner-review")
        self.assertEqual(self.prepare("b")["status"], "reconciling")
        with closing(store.connect(self.database)) as db:
            self.assertEqual([tuple(row) for row in db.execute("SELECT id,status,job_json,result_json FROM jobs WHERE id=?", (reviews[0][0],))], reviews)
            self.assertEqual(db.execute("SELECT report_digest FROM epoch_builds WHERE id=?", (rejected["build_id"],)).fetchone()[0],
                             store.sha256(self.root / "a-rebased.json"))
            self.assertEqual(turn.active(db)["scope"]["lane_id"], "b")

    def test_owner_progress_during_failure_read_is_waiting_not_peer_failure(self):
        self.peer_ready()
        self.external = self.fixture.advance()
        self.prepare("a")
        self.failed_build()
        original = turn.artifact
        def progressing(db, checksum):
            path = original(db, checksum)
            with closing(store.connect(self.database)) as changed, changed:
                changed.execute("UPDATE jobs SET status='queued' WHERE id=?", (self.fixture.fixture.job_id,))
            return path
        with mock.patch.object(turn, "artifact", side_effect=progressing):
            self.assertEqual(self.prepare("b")["status"], "waiting-publisher")
        with closing(store.connect(self.database)) as db:
            self.assertEqual(turn.active(db)["scope"]["lane_id"], "a")
            self.assertFalse(lanes.lane(db, "b")["pause_reason"])

    def test_issued_repair_candidate_and_applied_continuation_never_yield(self):
        self.peer_ready()
        self.external = self.fixture.advance()
        self.prepare("a")
        failed = self.failed_build()
        with closing(store.connect(self.database)) as db, db:
            store.record_event(db, "epoch", self.epochs["a"], "epoch-repair-admitted", {"test": "issued replacement"})
            db.execute("UPDATE jobs SET status='candidate-unverified' WHERE id=?", (self.fixture.fixture.job_id,))
        self.assertEqual(self.prepare("b")["status"], "waiting-publisher")
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET status='verified-candidate' WHERE id=?", (self.fixture.fixture.job_id,))
            checksum = store.register_artifact(db, self.root / "failed-reconciliation.json", "application/json")
            store.record_event(db, "epoch", self.epochs["a"], "epoch-repair-applied",
                {"failed_build_id": failed, "manifest_digest": checksum, "replacements": []})
        self.assertEqual(self.prepare("b")["status"], "waiting-publisher")

    def test_corrupt_failure_artifact_never_yields(self):
        self.peer_ready()
        self.external = self.fixture.advance()
        self.prepare("a")
        self.failed_build()
        path = self.root / "failed-reconciliation.json"
        path.write_text(path.read_text() + " ")
        with self.assertRaises(ValueError):
            self.prepare("b")
        with closing(store.connect(self.database)) as db:
            self.assertEqual(turn.active(db)["scope"]["lane_id"], "a")

    def test_expired_pre_turn_publisher_waits_for_its_exact_recovery(self):
        self.peer_ready()
        with closing(store.connect(self.database)) as db:
            lease = publication.acquire_publisher(db, "a", 1, self.authority, "old-publisher", self.base)
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE lane_publications SET lease_expires_at='2000-01-01' WHERE token=?", (lease["token"],))
        self.assertEqual(self.prepare("b")["status"], "waiting-publisher")
        with closing(store.connect(self.database)) as db:
            self.assertIsNone(turn.active(db))
            self.assertFalse(lanes.lane(db, "b")["pause_reason"])
            self.assertTrue(turn.available(db, lanes.lane(db, "a")))
        # The old owner resumes through the normal pre-turn recovery path.
        recovered = self.prepare("a")
        self.assertEqual(recovered["status"], "leased")
        self.assertNotEqual(recovered["lease"]["token"], lease["token"])


class TerminalPatchTurnTests(unittest.TestCase):
    def test_checked_ordinary_approval_still_holds_the_turn(self):
        from card_agent_fixtures import RECONCILIATION_PATCH as fixtures
        fixture = fixtures.ReconciliationPatchTests()
        fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        job = fixture.approve()
        with closing(store.connect(fixture.db)) as db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (job["job_id"],)).fetchone()
            checked = fixtures.patch._flow.checked_review(db, job, row)
            self.assertEqual(checked["result"]["decision"], "approve")
            self.assertEqual(fixtures.patch._flow._approved(db, job, row), checked)
            before = turn.active(db)
        self.assertIsNone(turn.settle_failure(fixture.db))
        with closing(store.connect(fixture.db)) as db:
            self.assertEqual(turn.active(db), before)

    def test_checked_maintenance_refusal_yields_without_rewriting_history(self):
        import test_card_agent_integration_maintenance as fixtures
        fixture = fixtures.MaintenanceLifecycleTests()
        fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        f, maintenance = fixture.f, fixtures.maintenance
        job = fixture.enqueue("turn-refusal")
        canonical = store.canonical_json

        def refuse(value):
            if isinstance(value, dict) and value.get("policy") == maintenance.POLICY and "execution" in value:
                value = {**value, "result": {**value["result"], "decision": "refused"}}
            return canonical(value)

        # The existing bridge fixture uploads an authored refusal instead of an
        # approval. Real finish records the terminal attempt/artifact; ordinary
        # admission must still reject that checked disposition.
        with mock.patch.object(store, "canonical_json", side_effect=refuse), \
                self.assertRaisesRegex(ValueError, "Astra refused the reconciliation patch"):
            fixture.approve_through_bridge(job, "turn-refusal-result")
        with closing(store.connect(f.db)) as db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (job["job_id"],)).fetchone()
            checked = maintenance._flow.checked_review(db, job, row)
            self.assertEqual(checked["result"]["decision"], "refused")
            self.assertEqual(maintenance.pending_status(db, f.epoch_id)["status"], "integration-approval-ready")
            with self.assertRaisesRegex(ValueError, "Astra refused the reconciliation patch"):
                maintenance._flow._approved(db, job, row)
            before = {table: [dict(item) for item in db.execute("SELECT * FROM " + table)]
                      for table in ("jobs", "attempts", "claims", "epoch_builds")}
            original_turn = turn.active(db)
            artifact = turn.artifact(db, checked["receipt_digest"])
        raw = artifact.read_bytes()
        artifact.write_bytes(raw + b" ")
        with self.assertRaises(ValueError):
            turn.settle_failure(f.db)
        with closing(store.connect(f.db)) as db:
            self.assertEqual(turn.active(db), original_turn)
        artifact.write_bytes(raw)
        self.assertEqual(turn.settle_failure(f.db)["status"], "failed")
        with closing(store.connect(f.db)) as db:
            self.assertIsNone(turn.active(db))
            self.assertEqual({table: [dict(item) for item in db.execute("SELECT * FROM " + table)]
                              for table in before}, before)


class CatalogTurnTests(unittest.TestCase):
    def catalog_and_peer(self, *, published=False):
        import test_card_agent_catalog_publication as catalog_tests
        catalog = catalog_tests.CatalogPublicationTests()
        catalog.setUp()
        self.addCleanup(catalog.doCleanups)
        prepared = catalog.ready()
        if published:
            catalog.publish(prepared)
        self.fixture = SimpleNamespace(fixture=catalog.lane)
        self.database, self.repo, self.root = catalog.db, catalog.repo, catalog.root
        self.authority, self.base, self.epochs = catalog.authority, catalog.lane.base, {}
        PublicationTurnTests.peer_ready(self)
        result = observation.prepare(catalog.db, "b", 1, catalog.authority, catalog.repo, catalog.ledger)
        self.assertEqual(result["status"], "reconciling")
        return catalog, prepared

    def test_real_catalog_publisher_cannot_advance_a_reconciling_lane(self):
        catalog, prepared = self.catalog_and_peer()
        with self.assertRaisesRegex(ValueError, "publication turn"):
            catalog.publish(prepared)
        self.assertEqual(publisher.remote_head(catalog.repo), catalog.base)

    def test_published_catalog_replay_does_not_settle_an_unrelated_turn(self):
        catalog, prepared = self.catalog_and_peer(published=True)
        with closing(store.connect(catalog.db)) as db:
            before = turn.active(db)
        with mock.patch.object(turn, "settle_failure", wraps=turn.settle_failure) as settle:
            catalog.publish(prepared)
        settle.assert_not_called()
        with closing(store.connect(catalog.db)) as db:
            self.assertEqual(turn.active(db), before)


if __name__ == "__main__":
    unittest.main()
