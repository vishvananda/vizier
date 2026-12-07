"""Publication releases only exact applied integration reservation owners."""

from contextlib import closing
import json
import unittest
from unittest import mock

from card_agent_fixtures import LANE_PUBLICATION as fixtures
import card_agent_integration_reservations as cleanup
import card_agent_lane_correction as correction
import card_agent_lane_publication as publication
import card_agent_lane_runner as runner
import card_agent_review as review
import card_agent_store as store


class IntegrationReservationTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.LanePublicationTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.database, self.repo, self.root = self.fixture.db, self.fixture.repo, self.fixture.root
        self.epoch_id = self.fixture.epoch_id
        self.scope = {"lane_id": "a", "generation": 1, "authority": self.fixture.owner}
        self.serial = 0
        self.metadata = self.seed(metadata=True)
        self.reconciliation = self.seed()

    def seed(self, *, metadata=False, maintenance=False, applied=True, approved=True, paths=None, previous_owner=None):
        self.serial += 1
        owner = "metadata-correction-" + self.epoch_id if metadata else "review-patch-" + str(self.serial)
        protocol = cleanup.PROTOCOLS[0 if metadata else 2 if maintenance else 1]
        admitted, applied_event, spent, policy = protocol
        paths = paths or (list(correction.FILES) if metadata else ["crates/vizier-magic/src/game/fix_" + str(self.serial) + ".rs"])
        with closing(store.connect(self.database)) as db, db:
            epoch = dict(db.execute("SELECT * FROM epochs WHERE id=?", (self.epoch_id,)).fetchone())
            selected = [dict(r) for r in db.execute("SELECT * FROM epoch_candidates WHERE epoch_id=? ORDER BY position", (self.epoch_id,))]
            state = {"scope": self.scope, "epoch": epoch, "selected": selected,
                     "candidate_ids": [r["candidate_id"] for r in selected]}
            value = {"patch": {"files": {path: {"before": "a" * 40, "after": "b" * 40} for path in paths}}}
            if metadata:
                value.update(contract=policy, state=state)
            else:
                subject = {"state": state, "cycle": self.serial}
                value.update(policy=policy, subject=subject, job_id=owner, approval={"job": {"id": owner}})
                job = {"job_id": owner, "scope": sorted(paths)}
                wave = db.execute("SELECT wave_id FROM jobs WHERE id=?", (self.fixture.job_id,)).fetchone()[0]
                db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                           "VALUES(?,?,'supervisor','D',4,'investigated',?,'old','old')", (owner, wave, store.canonical_json(job)))
                db.execute("INSERT INTO lane_jobs(job_id,lane_id,generation,role,created_at) VALUES(?,'a',1,'review','old')", (owner,))
                store.record_event(db, "epoch", self.epoch_id, admitted.replace("-admitted", "-enqueued"),
                    {"job_id": owner, "job_digest": review.digest(job), "subject_digest": review.digest(subject)})
            artifact = self.root / ("integration-" + str(self.serial) + ".json")
            artifact.write_text(store.canonical_json(value))
            checksum = store.register_artifact(db, artifact, "application/json")
            if approved:
                store.record_event(db, "epoch", self.epoch_id, admitted, {"digest": checksum})
            if applied:
                binding = {"ticket_digest": review.digest(value), "build_id": self.fixture.build}
                store.record_event(db, "epoch", self.epoch_id, spent, binding)
                tree = cleanup.publisher.git(self.repo, "rev-parse", self.fixture.target + "^{tree}")
                store.record_event(db, "epoch", self.epoch_id, applied_event,
                                   {**binding, "commit": self.fixture.target, "tree": tree})
            for path in paths:
                key = "path:" + path
                if previous_owner:
                    self.assertEqual(db.execute("UPDATE owner_reservations SET owner=? WHERE claim_key=? AND owner=?",
                                                (owner, key, previous_owner)).rowcount, 1)
                else:
                    db.execute("INSERT INTO owner_reservations VALUES(?,?,?,NULL,'old','old')", (key, owner, policy))
                if metadata:
                    store.record_event(db, "owner-reservation", key, "owner-reserved", {"owner": owner})
        return {"owner": owner, "paths": paths, "artifact": artifact, "checksum": checksum}

    def publish(self):
        lease = self.fixture.prepare()
        self.fixture.publish(lease)  # Real disposable bare-remote CAS and retained intent/receipt.
        with closing(store.connect(self.database)) as db, db:
            checksum = publication.publication_receipt(db, self.fixture.build)
            publication.finish_publication(db, lease["token"], "publisher", self.fixture.base,
                                            self.fixture.target, checksum, repo=self.repo)

    def run_cleanup(self, **kwargs):
        return cleanup.release_published(self.database, self.epoch_id, self.repo, **{**self.scope, **kwargs})

    def retained(self):
        with closing(store.connect(self.database)) as db:
            return {table: [tuple(r) for r in db.execute("SELECT * FROM " + table)] for table in
                    ("jobs", "attempts", "candidates", "claims", "pipeline_lanes", "lane_jobs", "epoch_candidates")}

    def test_real_publication_releases_only_applied_owners_once(self):
        maintenance = self.seed(maintenance=True)
        self.seed(maintenance=True)
        unapplied = self.seed(maintenance=True, applied=False)
        self.publish()
        with closing(store.connect(self.database)) as db, db:
            db.execute("INSERT INTO owner_reservations VALUES('path:peer.rs','peer','keep',NULL,'old','old')")
            db.execute("INSERT INTO claims(claim_key,job_id,claim_kind) VALUES('oracle:retained-tombstone',?,'oracle')",
                       (self.fixture.job_id,))
        before = self.retained()
        result = self.run_cleanup()
        self.assertEqual(result["status"], "released")
        self.assertEqual(len(result["released"]), 5)
        self.assertEqual(result["retained_unapplied"], [{"owner": unapplied["owner"], "admission_digest": unapplied["checksum"]}])
        self.assertEqual(self.retained(), before)
        with closing(store.connect(self.database)) as db, db:
            self.assertEqual({r[0] for r in db.execute("SELECT owner FROM owner_reservations")}, {"peer", unapplied["owner"]})
            # A repeat must not delete even an identically named later reservation.
            db.execute("INSERT INTO owner_reservations VALUES(?,?,?,NULL,'new','new')",
                       ("path:" + maintenance["paths"][0], maintenance["owner"], "later reservation"))
        self.assertEqual(self.run_cleanup()["status"], "already-cleaned")
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT count(*) FROM events WHERE event_type=?", (cleanup.EVENT,)).fetchone()[0], 1)
            self.assertTrue(db.execute("SELECT 1 FROM owner_reservations WHERE owner=?", (maintenance["owner"],)).fetchone())

    def test_acceptance_without_completed_publication_never_releases(self):
        self.fixture.prepare()
        with self.assertRaisesRegex(ValueError, "completed historical"):
            self.run_cleanup()
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT count(*) FROM owner_reservations").fetchone()[0], 3)

    def test_old_generation_cleanup_survives_current_generation_advance(self):
        self.publish()
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE pipeline_lanes SET generation=2,phase='planning',active_epoch_id=NULL,base_commit=? WHERE id='a'",
                       (self.fixture.target,))
        for kwargs in ({"generation": 2}, {"lane_id": "b"}, {"authority": "foreign"}):
            with self.subTest(kwargs=kwargs), self.assertRaisesRegex(ValueError, "historical"):
                self.run_cleanup(**kwargs)
        before = self.retained()
        self.assertEqual(self.run_cleanup()["status"], "released")
        self.assertEqual(self.retained(), before)

    def test_known_later_applied_owner_transfer_is_not_a_foreign_replacement(self):
        old = self.seed(maintenance=True)
        new = self.seed(maintenance=True, paths=old["paths"], previous_owner=old["owner"])
        self.publish()
        result = self.run_cleanup()
        self.assertEqual(result["status"], "released")
        self.assertEqual(result["owner_changed"], [])
        self.assertEqual(result["already_transferred"][0]["owner"], old["owner"])
        self.assertEqual(result["already_transferred"][0]["current_owner"], new["owner"])
        self.assertEqual(sum(item["owner"] == new["owner"] for item in result["released"]), 1)

    def test_changed_owner_is_retained_and_missing_reservation_is_audited(self):
        self.publish()
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE owner_reservations SET owner='new-owner' WHERE claim_key=?", ("path:" + self.metadata["paths"][0],))
            db.execute("DELETE FROM owner_reservations WHERE owner=?", (self.reconciliation["owner"],))
        result = self.run_cleanup()
        self.assertEqual(result["status"], "owner-changed")
        self.assertEqual(len(result["released"]), 1)
        self.assertEqual(len(result["already_absent"]), 1)
        self.assertEqual(result["owner_changed"][0]["current_owner"], "new-owner")
        with closing(store.connect(self.database)) as db:
            self.assertEqual([r[0] for r in db.execute("SELECT owner FROM owner_reservations")], ["new-owner"])

    def test_check_only_and_tampered_registered_ticket_do_not_mutate(self):
        self.publish()
        self.assertEqual(len(self.run_cleanup(check_only=True)["released"]), 3)
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT count(*) FROM owner_reservations").fetchone()[0], 3)
            self.assertEqual(db.execute("SELECT count(*) FROM events WHERE event_type=?", (cleanup.EVENT,)).fetchone()[0], 0)
        self.metadata["artifact"].write_text("{}")
        with self.assertRaises(ValueError):
            self.run_cleanup()

    def test_publication_event_and_application_proof_cannot_be_forged(self):
        self.publish()
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE events SET payload_json='{}' WHERE event_type='publication-completed'")
        with self.assertRaises(ValueError):
            self.run_cleanup()
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT count(*) FROM owner_reservations").fetchone()[0], 3)

    def test_enqueued_unadmitted_owner_stays_reserved(self):
        pending = self.seed(maintenance=True, applied=False, approved=False)
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET status='refused' WHERE id=?", (pending["owner"],))
        self.publish()
        result = self.run_cleanup()
        self.assertEqual(result["retained_unapplied"][0]["owner"], pending["owner"])
        self.assertEqual(result["retained_unapplied"][0]["reason"], "no admitted application")
        with closing(store.connect(self.database)) as db:
            self.assertEqual([r[0] for r in db.execute("SELECT owner FROM owner_reservations")], [pending["owner"]])

    def test_wrong_registered_scope_and_unreserved_application_fail_closed(self):
        self.publish()
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE events SET payload_json='{}' WHERE event_type=?", (correction.SPENT,))
        with self.assertRaisesRegex(ValueError, "reserved application"):
            self.run_cleanup()
        value = json.loads(self.metadata["artifact"].read_text())
        value["state"]["scope"]["generation"] = 2
        path = self.root / "wrong-scope.json"
        path.write_text(store.canonical_json(value))
        with closing(store.connect(self.database)) as db, db:
            checksum = store.register_artifact(db, path, "application/json")
            db.execute("UPDATE events SET payload_json=? WHERE event_type=?",
                       (store.canonical_json({"digest": checksum}), correction.EVENT))
        with self.assertRaisesRegex(ValueError, "historical scope"):
            self.run_cleanup()
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT count(*) FROM owner_reservations").fetchone()[0], 3)

    def test_scoped_race_rechecks_owner_but_ignores_peer_heartbeat(self):
        self.publish()
        original = cleanup._targets
        def race(*args):
            result = original(*args)
            with closing(store.connect(self.database)) as db, db:
                db.execute("UPDATE pipeline_lanes SET updated_at='peer heartbeat' WHERE id='b'")
                db.execute("UPDATE owner_reservations SET owner='new-owner' WHERE owner=?", (self.reconciliation["owner"],))
            return result
        with mock.patch.object(cleanup, "_targets", side_effect=race):
            result = self.run_cleanup()
        self.assertEqual(len(result["released"]), 2)
        self.assertEqual(result["owner_changed"][0]["current_owner"], "new-owner")

    def test_relevant_proof_race_and_cleanup_event_failure_roll_back(self):
        self.publish()
        original = cleanup._targets
        def race(*args):
            result = original(*args)
            with closing(store.connect(self.database)) as db, db:
                db.execute("UPDATE jobs SET updated_at='changed approval' WHERE id=?", (self.reconciliation["owner"],))
            return result
        with mock.patch.object(cleanup, "_targets", side_effect=race), self.assertRaisesRegex(ValueError, "boundary changed"):
            self.run_cleanup()
        with mock.patch.object(store, "record_event", side_effect=RuntimeError("event failure")), self.assertRaisesRegex(RuntimeError, "event failure"):
            self.run_cleanup()
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT count(*) FROM owner_reservations").fetchone()[0], 3)
            self.assertEqual(db.execute("SELECT count(*) FROM events WHERE event_type=?", (cleanup.EVENT,)).fetchone()[0], 0)


class IntegrationCleanupRunnerTests(unittest.TestCase):
    def setUp(self):
        self.proof = IntegrationReservationTests()
        self.proof.setUp()
        self.addCleanup(self.proof.doCleanups)
        self.fixture = self.proof.fixture
        self.ticked = []

    def parent(self):
        from test_card_agent_lane_runner import IdlePump
        with closing(store.connect(self.proof.database)) as db, db:
            workflows = json.loads(db.execute("SELECT workflow_versions_json FROM epochs WHERE id=?", (self.proof.epoch_id,)).fetchone()[0])
            db.execute("UPDATE canary_runs SET config_json=? WHERE id=?", (store.canonical_json({
                "workers": 2, "validators": 1, "max_cards": 12, "workflow_versions": workflows}), self.fixture.owner))
        def epoch_factory(*args, **kwargs):
            def tick():
                self.ticked.append(args[1])
                with closing(store.connect(self.proof.database)) as db:
                    phase = db.execute("SELECT phase FROM pipeline_lanes WHERE id=?", (args[1],)).fetchone()[0]
                return {"status": "published" if phase == "published" else "waiting"}
            return mock.Mock(tick=tick)
        parent = runner.Parent(self.proof.database, self.fixture.owner, self.proof.repo,
            self.proof.root / "parent", self.proof.root / "slots", self.fixture.fixture.ledger,
            mock.Mock(side_effect=AssertionError("no child expected")), publish=True,
            dispatcher_factory=IdlePump, epoch_factory=epoch_factory)
        parent.next_cohort = mock.Mock(return_value={"status": "next-cohort-held"})
        return parent

    def test_restart_cleans_before_fresh_discovery_without_republishing(self):
        self.proof.publish()
        parent = self.parent()
        def advance(saved):
            self.assertEqual(cleanup.pending(self.proof.database, self.fixture.owner), [])
            with closing(store.connect(self.proof.database)) as db:
                self.assertEqual(db.execute("SELECT count(*) FROM owner_reservations").fetchone()[0], 0)
            return {"status": "next-cohort-held"}
        parent.next_cohort.side_effect = advance
        with mock.patch.object(parent, "publish", side_effect=AssertionError("do not republish")):
            result = parent.tick()
        self.assertEqual(result["status"], "running")
        parent.next_cohort.assert_called_once()
        self.assertIn("b", self.ticked)
        self.assertEqual(cleanup.pending(self.proof.database, self.fixture.owner), [])

    def test_last_target_publication_is_cleaned_before_global_completion(self):
        self.proof.publish()
        with closing(store.connect(self.proof.database)) as db, db:
            db.execute("UPDATE canary_runs SET target_epochs=1,completed_epochs=1 WHERE id=?", (self.fixture.owner,))
        parent = self.parent()
        self.assertEqual(parent.tick()["status"], "target-complete")
        parent.next_cohort.assert_not_called()
        with closing(store.connect(self.proof.database)) as db:
            self.assertEqual(db.execute("SELECT count(*) FROM owner_reservations").fetchone()[0], 0)
            self.assertTrue(store.leasing_paused(db))
            self.assertEqual(db.execute("SELECT count(*) FROM events WHERE event_type=?", (cleanup.EVENT,)).fetchone()[0], 1)

    def test_failure_holds_only_affected_lane_and_cooldown_preserves_peer(self):
        self.proof.publish()
        parent = self.parent()
        peer = next(item for item in parent.saved() if item["id"] == "b")
        child = mock.Mock(poll=mock.Mock(return_value=None))
        parent.tasks["peer"] = {"kind": "build", "lane": peer, "child": child}
        before = self.proof.retained()
        with mock.patch.object(cleanup, "release_published", side_effect=ValueError("retained gate changed")) as release:
            for _ in range(2):
                result = parent.tick()
                self.assertEqual(result["lanes"]["a"]["status"], "integration-cleanup-failed")
            release.assert_called_once()
            parent.cleanup_waits[self.proof.epoch_id] = (0, result["lanes"]["a"])
            parent.tick()  # Same reason is retained once, even after the cooldown expires.
            self.assertEqual(release.call_count, 2)
        self.assertEqual(self.ticked, ["b", "b", "b"])
        self.assertIs(parent.tasks["peer"]["child"], child)
        self.assertEqual(self.proof.retained(), before)
        parent.next_cohort.assert_not_called()
        with closing(store.connect(self.proof.database)) as db:
            self.assertFalse(store.leasing_paused(db))
            self.assertEqual(db.execute("SELECT count(*) FROM events WHERE event_type=?", (cleanup.FAILED,)).fetchone()[0], 1)

    def test_normal_tick_does_not_run_a_cleanup_proof(self):
        parent = self.parent()
        with mock.patch.object(cleanup, "release_published", side_effect=AssertionError("no published integration")):
            self.assertEqual(parent.tick()["status"], "running")
        self.assertCountEqual(self.ticked, ["a", "b"])
        self.assertEqual(cleanup.pending(self.proof.database, self.fixture.owner), [])

    def test_one_cleanup_per_tick_and_publishing_race_holds_intake(self):
        self.proof.publish()
        parent = self.parent()
        work = cleanup.pending(self.proof.database, self.fixture.owner)[0]
        second = {**work, "epoch_id": "later-published-epoch", "lane_id": "b"}
        with mock.patch.object(cleanup, "pending", side_effect=[[work, second], [second]]), \
                mock.patch.object(cleanup, "release_published", wraps=cleanup.release_published) as release:
            self.assertEqual(set(parent.cleanup_integrations()), {"b"})
            release.assert_called_once()
        # A publication that appears after the first tick query is held until
        # the next tick's single proof slot, not sent directly to fresh intake.
        parent = self.parent()
        with mock.patch.object(cleanup, "pending", side_effect=[[], [work]]), \
                mock.patch.object(cleanup, "release_published") as release:
            result = parent.tick()
            release.assert_not_called()
        self.assertEqual(result["lanes"]["a"]["status"], "integration-cleanup-pending")
        parent.next_cohort.assert_not_called()


if __name__ == "__main__":
    unittest.main()
