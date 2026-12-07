from contextlib import closing
import json
from pathlib import Path
import tempfile
import unittest

from test_card_agent_store import coordinator, parsed_job
import card_agent_store as store


class CandidateRetryTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.database = self.root / "queue.sqlite"
        self.job = parsed_job()
        with closing(store.connect(self.database)) as db:
            store.create_schema(db)
            with db:
                db.execute("INSERT INTO waves(id,set_code,base_commit,green_base,created_at) VALUES('wave','DRK',?,1,?)",
                           (self.job["base_ref"], store.now()))
                coordinator.insert_job(db, "wave", self.job)
                first = self.candidate("b")
                self.first_id = store.record_candidate(db, self.job["job_id"], None, first)
                db.execute("UPDATE jobs SET status='candidate-unverified',candidate_json=? WHERE id=?",
                           (json.dumps(first), self.job["job_id"]))
                db.execute("UPDATE candidate_lifecycle SET created_epoch=0,expires_after_epoch=1,refresh_generation=2 WHERE candidate_id=?",
                           (self.first_id,))
        coordinator.claim_validation(self.database, "validator", 300)
        coordinator.fail_validation(self.database, self.job["job_id"], "validator", "missing document lifecycle status")
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET automatic_edit_retries=1,automatic_validation_retries=2 WHERE id=?", (self.job["job_id"],))
            self.original = dict(db.execute("SELECT * FROM candidates WHERE id=?", (self.first_id,)).fetchone())
            self.life = dict(db.execute("SELECT * FROM candidate_lifecycle WHERE candidate_id=?", (self.first_id,)).fetchone())
            self.validation = dict(db.execute("SELECT * FROM validations").fetchone())

    def candidate(self, commit, base=None):
        bundle = self.root / f"{commit}.bundle"
        bundle.write_bytes(f"immutable candidate {commit}".encode())
        return {"contract": "card-edit-candidate-v1", "job_id": self.job["job_id"],
                "base_commit": base or self.job["base_ref"], "commit": commit * 40, "tree": commit * 40,
                "bundle": str(bundle), "bundle_sha256": store.sha256(bundle), "changed_paths": self.job["path_grant"]["exact"]}

    def test_manual_retry_and_fresh_finish_preserve_budgets_lifetime_and_history(self):
        coordinator.retry_job(self.database, self.job["job_id"])
        claimed = coordinator.claim_job(self.database, "owner-correction", None, 300,
                                       job_ids=[self.job["job_id"]], base_commit=self.job["base_ref"])
        self.assertEqual(claimed, self.job)
        store.start_attempt(self.database, self.job["job_id"], "owner-correction", "doc-correction", kind=self.job["job_kind"],
                            base_commit=self.job["base_ref"])
        result = {"contract": "card-edit-result-v1", "schema_version": 1, "job_id": self.job["job_id"],
                  "decision": "completed", "summary": "Add the required documentation lifecycle line.",
                  "case_ids": self.job["evidence"]["set_cases"], "test_filters": [], "changed_semantics": [],
                  "changed_serialization": [], "remaining_clauses": [], "commit_message": "Declare document lifecycle", "reason": ""}
        result_path, candidate_path = self.root / "result.json", self.root / "candidate.json"
        result_path.write_text(json.dumps(result))
        second = self.candidate("c")
        candidate_path.write_text(json.dumps(second))
        store.update_attempt(self.database, "doc-correction", "candidate", {"stage": "candidate", "result": result, "candidate": second})
        coordinator.finish_job(self.database, self.job["job_id"], "owner-correction", result_path, candidate_path, "doc-correction")
        with closing(store.connect(self.database)) as db:
            row = db.execute("SELECT status,automatic_edit_retries,automatic_validation_retries,job_json FROM jobs WHERE id=?",
                             (self.job["job_id"],)).fetchone()
            self.assertEqual(tuple(row)[:3], ("candidate-unverified", 1, 2))
            self.assertEqual(json.loads(row["job_json"]), self.job)
            self.assertEqual(dict(db.execute("SELECT * FROM candidates WHERE id=?", (self.first_id,)).fetchone()), self.original)
            self.assertEqual(dict(db.execute("SELECT * FROM validations").fetchone()), self.validation)
            latest = store.latest_candidate(db, self.job["job_id"])
            self.assertEqual((latest["generation"], latest["status"], latest["attempt_id"]), (2, "unverified", "doc-correction"))
            life = dict(db.execute("SELECT * FROM candidate_lifecycle WHERE candidate_id=?", (latest["id"],)).fetchone())
            self.assertEqual(life, {**self.life, "candidate_id": latest["id"]})
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='candidate-recorded'").fetchone()[0], 2)
        self.assertEqual(Path(json.loads(self.original["metadata_json"])["bundle"]).read_bytes(),
                         b"immutable candidate b")

    def test_changed_base_does_not_implicitly_inherit_same_assignment_lifetime(self):
        with closing(store.connect(self.database)) as db, db:
            changed = {**self.job, "base_ref": "d" * 40}
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (json.dumps(changed), self.job["job_id"]))
            identity = store.record_candidate(db, self.job["job_id"], None, self.candidate("e", changed["base_ref"]))
            life = db.execute("SELECT * FROM candidate_lifecycle WHERE candidate_id=?", (identity,)).fetchone()
            self.assertEqual(life["origin_candidate_id"], identity)
            self.assertEqual(life["refresh_generation"], 0)


if __name__ == "__main__":
    unittest.main()
