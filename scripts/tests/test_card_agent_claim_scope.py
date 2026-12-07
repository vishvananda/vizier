"""A staging worker cannot consume work outside its retained selection."""

import json
from pathlib import Path
import tempfile
import unittest

from test_card_agent_workflow import coordinator, implementation_job


class ScopedClaimTests(unittest.TestCase):
    def test_exact_scope_cannot_fall_through_to_another_ready_job(self):
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            with coordinator.connect(database) as db:
                coordinator.create_schema(db)
                db.execute("INSERT INTO waves VALUES(?,?,?,?,?)", ("wave", "DRK", "a" * 40, 1, coordinator.now()))
                for name in ("first", "second", "third"):
                    job = json.loads(json.dumps(implementation_job("compiler-cluster")).replace("example", name)
                                     .replace("11111111-1111-4111-8111-111111111111",
                                              {"first": "1", "second": "2", "third": "3"}[name] * 8 + "-1111-4111-8111-111111111111"))
                    job["dependencies"] = [] if name != "third" else ["missing-dependency"]
                    job["claims"]["source_domains"] = [f"rules.{name}"]
                    coordinator.insert_job(db, "wave", job)
            second = "drk-compiler-cluster-second"
            self.assertIsNone(coordinator.claim_job(database, "test", None, 60,
                              job_ids=[second], base_commit="b" * 40))
            claimed = coordinator.claim_job(database, "test", None, 60,
                                            job_ids=[second], base_commit="a" * 40)
            self.assertEqual(claimed["job_id"], second)
            self.assertIsNone(coordinator.claim_job(database, "test-2", None, 60, job_ids=[second]))
            self.assertIsNone(coordinator.claim_job(database, "test-2", None, 60,
                              job_ids=["drk-compiler-cluster-third"]))
            self.assertEqual(coordinator.claim_job(database, "test-2", None, 60)["job_id"],
                             "drk-compiler-cluster-first")

    def test_lost_ownership_blocks_scoped_claim(self):
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            job = implementation_job("compiler-cluster")
            job["dependencies"] = []
            with coordinator.connect(database) as db:
                coordinator.create_schema(db)
                db.execute("INSERT INTO waves VALUES(?,?,?,?,?)", ("wave", "DRK", "a" * 40, 1, coordinator.now()))
                coordinator.insert_job(db, "wave", job)
                db.execute("DELETE FROM claims WHERE claim_kind='source-domain'")
            self.assertIsNone(coordinator.claim_job(database, "test", None, 60,
                              job_ids=[job["job_id"]], base_commit="a" * 40))

    def test_invalid_scope_is_rejected_before_opening_database(self):
        for arguments in ({"job_ids": []}, {"job_ids": ["a", "a"]},
                          {"job_ids": ["x' OR 1=1"]}, {"base_commit": "main"}):
            with self.subTest(arguments=arguments), self.assertRaisesRegex(ValueError, "scoped claim"):
                coordinator.claim_job(Path("/missing/queue.sqlite"), "test", None, 60, **arguments)

    def test_scoped_claim_honors_only_unexpired_reservations(self):
        for expires, allowed in ((None, False), (2, False), (1, True)):
            with self.subTest(expires=expires), tempfile.TemporaryDirectory() as directory:
                database = Path(directory) / "queue.sqlite"
                job = implementation_job("compiler-cluster")
                job["dependencies"] = []
                with coordinator.connect(database) as db:
                    coordinator.create_schema(db)
                    db.execute("INSERT INTO waves VALUES(?,?,?,?,?)", ("wave", "DRK", "a" * 40, 1, coordinator.now()))
                    coordinator.insert_job(db, "wave", job)
                    db.execute("INSERT INTO epochs(id, epoch_number, status, base_commit, "
                               "source_digests_json, workflow_versions_json, created_at, updated_at) "
                               "VALUES('epoch-2',2,'frozen',?,'{}','{}',?,?)",
                               ("a" * 40, coordinator.now(), coordinator.now()))
                    key = db.execute("SELECT claim_key FROM claims LIMIT 1").fetchone()[0]
                    db.execute("INSERT INTO owner_reservations VALUES(?,?,?,?,?,?)",
                               (key, "other-owner", "reserved", expires, coordinator.now(), coordinator.now()))
                claimed = coordinator.claim_job(database, "test", None, 60,
                                                job_ids=[job["job_id"]], base_commit="a" * 40)
                self.assertEqual(claimed is not None, allowed)
