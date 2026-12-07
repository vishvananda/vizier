"""Automatic Luna decomposition must not multiply deliberate Astra budgets."""

from contextlib import closing
import copy
from pathlib import Path
import tempfile
import unittest

from test_card_agent_store import coordinator, parsed_job, store


class ConsumerSplitProfileTests(unittest.TestCase):
    def seed(self, database, profile, status):
        job = parsed_job()
        if profile is not None:
            job["execution_profile"] = profile
        second = copy.deepcopy(job["cards"][0])
        second.update(name="Second", oracle_id="22222222-2222-4222-8222-222222222222",
                      case_id="set.DRK.second", case_path="compliance/cases/sets/DRK/second.mtg")
        job["cards"].append(second)
        for key in ("exact", "required"):
            job["path_grant"][key].append(second["case_path"])
        job["path_grant"]["max_changed_files"] = 2
        job["evidence"]["set_cases"].append(second["case_id"])
        with closing(store.connect(database)) as db, db:
            store.create_schema(db)
            db.execute("INSERT INTO waves(id,set_code,base_commit,green_base,created_at) VALUES('wave','DRK',?,1,?)",
                       (job["base_ref"], store.now()))
            coordinator.insert_job(db, "wave", job)
            db.execute("UPDATE jobs SET status=?,automatic_edit_retries=1 WHERE id=?", (status, job["job_id"]))
        return job

    def snapshot(self, database):
        with closing(store.connect(database)) as db:
            return {table: [tuple(row) for row in db.execute(f"SELECT * FROM {table}")]
                    for table in ("jobs", "claims", "events", "attempts")}

    def test_automatic_split_leaves_astra_clusters_and_budgets_untouched(self):
        for profile in ("astra-implement", "astra-optimize"):
            for status in ("needs_foundation", "failed"):
                with self.subTest(profile=profile, status=status), tempfile.TemporaryDirectory() as directory:
                    root = Path(directory)
                    database = root / "queue.sqlite"
                    self.seed(database, profile, status)
                    before = self.snapshot(database)
                    result = coordinator.split_ready_consumers(database, root / "split")
                    self.assertEqual(result, {"parents": [], "created": [], "single_card_reviews": []})
                    self.assertEqual(self.snapshot(database), before)
                    self.assertFalse((root / "split").exists())

    def test_automatic_split_keeps_explicit_and_legacy_luna_behavior(self):
        for profile in (None, "luna-edit"):
            with self.subTest(profile=profile), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                database = root / "queue.sqlite"
                job = self.seed(database, profile, "needs_foundation")
                result = coordinator.split_ready_consumers(database, root / "split")
                self.assertEqual(result["parents"], [job["job_id"]])
                self.assertEqual(len(result["created"]), 2)

    def test_explicit_operator_split_still_accepts_an_astra_cluster(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            job = self.seed(database, "astra-implement", "needs_foundation")
            children = coordinator.split_consumer(database, job["job_id"], root / "split")
            self.assertEqual(len(children), 2)
            self.assertTrue(all(child["execution_profile"] == "astra-implement" for child in children))


if __name__ == "__main__":
    unittest.main()
