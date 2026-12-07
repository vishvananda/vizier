"""Intake shares lane evidence/publication checks without changing ownership."""

from pathlib import Path
import tempfile
import unittest

import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_worksets as intake
from test_card_agent_lanes import AUTHORITY, BASE, DELIVERY, SOURCES, seed_database, seed_job, seed_epoch, seed_build


class WorksetDependencyTests(unittest.TestCase):
    def setUp(self):
        root = tempfile.TemporaryDirectory()
        self.addCleanup(root.cleanup)
        self.db = seed_database(Path(root.name) / "queue.sqlite")
        self.addCleanup(self.db.close)
        seed_job(self.db, "foundation", status="investigated")
        self.job = seed_job(self.db, "source", status="needs_review", dependencies=["foundation"])

    def blockers(self, **kwargs):
        return intake.blockers(self.db, self.job, "source", promoted_only=True, **kwargs)

    def test_only_completed_investigation_is_evidence(self):
        for kind, status in (("parsed-consumer", "investigated"), ("supervisor", "investigated"),
                             ("investigation", "queued"), ("typed-foundation", "verified-candidate")):
            with self.subTest(kind=kind, status=status), self.db:
                self.db.execute("UPDATE jobs SET kind=?,status=? WHERE id='foundation'", (kind, status))
                self.assertTrue(self.blockers())
        with self.db:
            self.db.execute("UPDATE jobs SET kind='investigation',status='investigated' WHERE id='foundation'")
        before = list(self.db.iterdump())
        self.assertEqual(self.blockers(), [])
        self.assertEqual(list(self.db.iterdump()), before)

    def test_published_implementation_requires_target_base_ancestry(self):
        with self.db:
            self.db.execute("UPDATE jobs SET status='promoted' WHERE id='foundation'")
        self.assertIn("absent from the pinned", self.blockers()[0])
        seed_epoch(self.db, "delivery", job_id="foundation")
        seed_build(self.db, "delivery")
        self.assertIn("absent from the pinned", self.blockers()[0])
        # Intake reassesses a historical source on its lane's execution base.
        self.assertEqual(self.blockers(base_commit=DELIVERY), [])
        self.assertTrue(self.blockers(base_commit="f" * 40))

    def test_lane_implementation_needs_actual_publication_receipt(self):
        lanes.create_lane(self.db, "A", AUTHORITY, BASE, SOURCES)
        lanes.assign_jobs(self.db, "A", 1, ["foundation"], AUTHORITY)
        seed_epoch(self.db, "delivery", job_id="foundation")
        lanes.attach_epoch(self.db, "A", 1, "delivery", AUTHORITY)
        build = seed_build(self.db, "delivery", completed=False)
        with self.db:
            self.db.execute("UPDATE jobs SET status='promoted' WHERE id='foundation'")
        self.assertTrue(self.blockers(base_commit=DELIVERY))
        with self.db:
            self.db.execute("UPDATE epochs SET status='completed',delivery_commit=? WHERE id='delivery'", (DELIVERY,))
        self.assertTrue(self.blockers(base_commit=DELIVERY))
        with self.db:
            stamp = store.now()
            self.db.execute("INSERT INTO artifacts VALUES('push-proof','application/json',1,'test:receipt',?)", (stamp,))
            self.db.execute("INSERT INTO lane_publications(token,lane_id,generation,build_id,owner,expected_main,status,"
                "lease_expires_at,receipt_digest,created_at,updated_at) VALUES('token','A',1,?,'publisher',?,'leased',?,'push-proof',?,?)",
                (build, BASE, "2099-01-01T00:00:00Z", stamp, stamp))
        self.assertTrue(self.blockers(base_commit=DELIVERY))
        with self.db:
            self.db.execute("UPDATE lane_publications SET status='published'")
        self.assertEqual(self.blockers(base_commit=DELIVERY), [])

    def test_completed_evidence_does_not_remove_claim_or_reservation_conflict(self):
        with self.db:
            self.db.execute("UPDATE jobs SET kind='investigation' WHERE id='foundation'")
            self.db.execute("INSERT INTO claims VALUES('path:cards/source','foundation','path')")
            stamp = store.now()
            self.db.execute("INSERT INTO owner_reservations(claim_key,owner,reason,created_at,updated_at) "
                            "VALUES('path:cards/source','foundation','retained owner',?,?)", (stamp, stamp))
        before = list(self.db.iterdump())
        reasons = self.blockers()
        self.assertEqual(len(reasons), 2)
        self.assertTrue(any(reason.startswith("owner conflict:") for reason in reasons))
        self.assertTrue(any(reason.startswith("reserved owner:") for reason in reasons))
        self.assertEqual(list(self.db.iterdump()), before)

    def test_legacy_unbound_status_semantics_are_unchanged(self):
        for status in ("investigated", "promoted"):
            with self.subTest(status=status), self.db:
                self.db.execute("UPDATE jobs SET status=? WHERE id='foundation'", (status,))
                self.assertEqual(intake.blockers(self.db, self.job, "source"), [])
                self.assertTrue(self.blockers())


if __name__ == "__main__":
    unittest.main()
