from contextlib import closing
import json
import unittest

import test_card_agent_foundation_authority as fixtures
import card_agent_repair_handoff as handoff
import card_agent_store as store


class RepairHandoffTests(unittest.TestCase):
    setUp = fixtures.FoundationAuthorityTests.setUp
    build_once = fixtures.FoundationAuthorityTests.build_once
    finish = fixtures.FoundationAuthorityTests.finish
    proposal = fixtures.FoundationAuthorityTests.proposal
    admit = fixtures.FoundationAuthorityTests.admit

    def peer(self, path):
        with closing(store.connect(self.db)) as db, db:
            original = db.execute("SELECT * FROM jobs WHERE kind='typed-foundation' LIMIT 1").fetchone()
            if original is None:
                original = db.execute("SELECT * FROM jobs WHERE kind='compiler-cluster' LIMIT 1").fetchone()
            if original is None:
                original = db.execute("SELECT * FROM jobs WHERE kind='parsed-consumer' LIMIT 1").fetchone()
            job = json.loads(original["job_json"])
            job["job_id"] = "untouched-peer"
            db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                       "VALUES(?,?,?,'B',2,'queued',?,?,?)",
                       (job["job_id"], original["wave_id"], original["kind"], json.dumps(job), store.now(), store.now()))
            for key in ("path:" + path, "oracle:untouched-peer"):
                db.execute("INSERT INTO claims(claim_key,job_id,claim_kind) VALUES(?,?,?)",
                           (key, job["job_id"], "path" if key.startswith("path:") else "oracle"))
            return job

    def test_approved_repair_defers_untouched_peer_and_preserves_other_ownership(self):
        plan, result = self.proposal()
        path = "crates/vizier-magic/src/game/actions.rs"
        result["replacements"][0]["assignment"]["path_grant"]["exact"].append(path)
        original = self.peer(path)
        admitted, _ = self.admit(plan, result)
        self.assertEqual(admitted["status"], "admitted")
        with closing(store.connect(self.db)) as db:
            row = db.execute("SELECT * FROM jobs WHERE id='untouched-peer'").fetchone()
            self.assertEqual(row["status"], "needs_review")
            self.assertEqual(json.loads(row["job_json"]), original)
            self.assertIsNone(row["result_json"])
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE job_id='untouched-peer'").fetchone()[0], 0)
            self.assertEqual(db.execute("SELECT job_id FROM claims WHERE claim_key='oracle:untouched-peer'").fetchone()[0], "untouched-peer")
            self.assertEqual(db.execute("SELECT job_id FROM claims WHERE claim_key=?", ("path:" + path,)).fetchone()[0], admitted["jobs"][0])
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='unstarted-reservation-deferred'").fetchone()[0], 1)

    def test_started_leased_or_nonpath_claim_never_yields(self):
        path = "crates/vizier-magic/src/game/actions.rs"
        self.peer(path)
        with closing(store.connect(self.db)) as db, db:
            self.assertIsNone(handoff.unstarted_claim(db, "oracle:untouched-peer", "untouched-peer"))
            self.assertIsNotNone(handoff.unstarted_claim(db, "path:" + path, "untouched-peer"))
            db.execute("UPDATE jobs SET status='leased',worker='peer-worker' WHERE id='untouched-peer'")
            self.assertIsNone(handoff.unstarted_claim(db, "path:" + path, "untouched-peer"))
            db.execute("UPDATE jobs SET status='queued',worker=NULL WHERE id='untouched-peer'")
            store.record_event(db, "job", "untouched-peer", "job-leased", {"worker": "peer-worker"})
            self.assertIsNone(handoff.unstarted_claim(db, "path:" + path, "untouched-peer"))

    def test_later_conflict_rolls_back_deferral(self):
        plan, result = self.proposal()
        path = "crates/vizier-magic/src/game/actions.rs"
        result["replacements"][0]["assignment"]["path_grant"]["exact"].append(path)
        self.peer(path)
        # A nontransferable semantic reservation rejects the whole transaction.
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO claims(claim_key,job_id,claim_kind) VALUES('semantic:ability.text-context','untouched-peer','semantic')")
        with self.assertRaisesRegex(ValueError, "conflicts with existing ownership"):
            self.admit(plan, result)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id='untouched-peer'").fetchone()[0], "queued")
            self.assertEqual(db.execute("SELECT job_id FROM claims WHERE claim_key=?", ("path:" + path,)).fetchone()[0], "untouched-peer")
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='unstarted-reservation-deferred'").fetchone()[0], 0)


if __name__ == "__main__":
    unittest.main()
