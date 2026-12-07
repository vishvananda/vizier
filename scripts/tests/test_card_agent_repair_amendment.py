from contextlib import closing
import copy
import json
import unittest

import test_card_agent_repair_approval as fixtures
import card_agent_epoch_repair as repair
import card_agent_repair_amendment as amendment
import card_agent_store as store


class RepairAmendmentTests(unittest.TestCase):
    setUp = fixtures.RepairApprovalTests.setUp
    build_once = fixtures.RepairApprovalTests.build_once
    proposal = fixtures.RepairApprovalTests.proposal
    finish = fixtures.RepairApprovalTests.finish
    prepared = fixtures.RepairApprovalTests.prepared

    def blocked(self):
        path, approval = self.prepared()
        repair.admit(self.db, path, owner_approval=approval)
        previous = store.sha256(path)
        job = self.manifest["replacements"][0]["job"]
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='failed',failure_reason='missing ledger grant',automatic_edit_retries=1 WHERE id=?",
                       (job["job_id"],))
        job["path_grant"]["exact"].append("policy/version-migrations.json")
        job["path_grant"]["max_changed_files"] += 1
        job["contract_spec"] += " Update the reserved version ledger."
        path = self.root / "amended.json"
        path.write_text(json.dumps(self.manifest))
        approval["manifest_sha256"] = store.sha256(path)
        return path, approval, previous

    def test_scope_amendment_retains_job_budget_review_and_prior_failure(self):
        path, approval, previous = self.blocked()
        self.assertEqual(amendment.amend(self.db, path, approval, previous)["status"], "amended")
        self.assertEqual(amendment.amend(self.db, path, approval, previous)["status"], "already-amended")
        with closing(store.connect(self.db)) as db:
            row = db.execute("SELECT * FROM jobs WHERE id='repair-knights-one'").fetchone()
            self.assertEqual(row["status"], "queued")
            self.assertEqual(row["automatic_edit_retries"], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM candidates").fetchone()[0], 1)
            prior = json.loads(db.execute("SELECT payload_json FROM events WHERE event_type='repair-scope-amended'").fetchone()[0])
            self.assertEqual(prior["prior_job"]["failure_reason"], "missing ledger grant")
            self.assertEqual(prior["supersedes"], previous)
            self.assertEqual(json.loads(repair.pending(db, self.epoch)["payload_json"])["manifest_digest"], store.sha256(path))
        self.assertEqual(repair.complete(self.db, self.epoch)["status"], "waiting")
        self.manifest["replacements"][0]["job"]["path_grant"]["exact"].append("another.rs")
        third = self.root / "third.json"
        third.write_text(json.dumps(self.manifest))
        approval["manifest_sha256"] = store.sha256(third)
        with self.assertRaisesRegex(ValueError, "amendment budget exhausted"):
            amendment.amend(self.db, third, approval, store.sha256(path))

    def test_amendment_cannot_change_base_identity_or_compatibility(self):
        path, approval, previous = self.blocked()
        original = copy.deepcopy(self.manifest)
        for key, value in (("base_ref", "0" * 40), ("job_id", "fresh-retry-id")):
            self.manifest = copy.deepcopy(original)
            self.manifest["replacements"][0]["job"][key] = value
            path.write_text(json.dumps(self.manifest))
            approval["manifest_sha256"] = store.sha256(path)
            with self.assertRaisesRegex(ValueError, "cannot change job"):
                amendment.amend(self.db, path, approval, previous)
        self.manifest = original
        path.write_text(json.dumps(self.manifest))
        approval["manifest_sha256"] = store.sha256(path)
        approval["compatibility_decision"] = "Another version policy"
        with self.assertRaisesRegex(ValueError, "compatibility decision"):
            amendment.amend(self.db, path, approval, previous)


if __name__ == "__main__":
    unittest.main()
