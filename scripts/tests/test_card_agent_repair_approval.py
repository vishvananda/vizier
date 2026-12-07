from contextlib import closing
import copy
import json
import unittest
from unittest import mock

import test_card_agent_supervisor as supervisor_tests
import card_agent_epoch_repair as repair
import card_agent_store as store
from card_agent_review import digest


class RepairApprovalTests(unittest.TestCase):
    setUp = supervisor_tests.SupervisorTests.setUp
    build_once = supervisor_tests.SupervisorTests.build_once
    proposal = supervisor_tests.SupervisorTests.proposal
    finish = supervisor_tests.SupervisorTests.finish
    validated_replacement = supervisor_tests.SupervisorTests.validated_replacement

    def prepared(self, decision="owner-review"):
        plan, _ = self.proposal()
        self.finish(plan, {"decision": decision, "summary": "Needs a typed target contract.", "replacements": []})
        job = self.manifest["replacements"][0]["job"]
        job["claims"]["serialized_boundaries"] = ["artifact-codec"]
        path = self.root / "repair.json"
        path.write_text(json.dumps(self.manifest))
        approval = {"manifest_sha256": store.sha256(path), "approved_by": "integration-owner",
                    "reason": "Approved typed target repair.", "supervisor_job_id": plan["job_id"],
                    "serialized_boundaries": ["artifact-codec"],
                    "compatibility_decision": "Bump the catalog codec; old engines reject the new catalog."}
        return path, approval

    def test_exact_owner_approval_resumes_normal_validation_and_preserves_lifetime(self):
        path, approval = self.prepared()
        with self.assertRaisesRegex(ValueError, "separate owner decision"):
            repair.admit(self.db, path)
        self.assertEqual(repair.admit(self.db, path, owner_approval=approval)["status"], "admitted")
        self.assertEqual(repair.admit(self.db, path, owner_approval=approval)["status"], "already-admitted")
        self.assertEqual(repair.complete(self.db, self.epoch)["status"], "waiting")
        candidate = self.validated_replacement()
        self.assertEqual(repair.complete(self.db, self.epoch)["status"], "applied")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE kind='supervisor'").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='epoch-repair-owner-authorized'").fetchone()[0], 1)
            old = db.execute("SELECT * FROM candidate_lifecycle WHERE candidate_id=?", (self.candidate,)).fetchone()
            new = db.execute("SELECT * FROM candidate_lifecycle WHERE candidate_id=?", (candidate,)).fetchone()
            for key in ("origin_candidate_id", "created_epoch", "expires_after_epoch", "refresh_generation"):
                self.assertEqual(old[key], new[key])
            self.assertEqual(db.execute("SELECT superseded_by FROM candidates WHERE id=?",
                                        (self.candidate,)).fetchone()[0], candidate)

    def test_changed_manifest_scope_and_wrong_refusal_cannot_grant(self):
        path, approval = self.prepared()
        for key, value in (("manifest_sha256", "0" * 64), ("serialized_boundaries", []),
                           ("supervisor_job_id", "missing"), ("approved_by", "")):
            bad = {**approval, key: value}
            with self.assertRaises(ValueError):
                repair.admit(self.db, path, owner_approval=bad)
        self.manifest["reason"] = "Changed after approval"
        path.write_text(json.dumps(self.manifest))
        with self.assertRaisesRegex(ValueError, "exact manifest"):
            repair.admit(self.db, path, owner_approval=approval)
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(repair.pending(db, self.epoch))
            self.assertFalse(db.execute("SELECT 1 FROM events WHERE event_type='epoch-repair-owner-authorized'").fetchone())

    def test_evidence_only_finding_does_not_grant_baseline_edits(self):
        finding = {"severity": "blocking", "owner": "policy/protected-baseline.json",
                   "counterexample": "Proof paths are not available on the review host.",
                   "repair": "Deliver the retained proof, not a writable baseline grant."}
        with closing(store.connect(self.db)) as db, db:
            row = db.execute("SELECT result_json FROM jobs WHERE id=?", (self.manifest["review_id"],)).fetchone()
            receipt = json.loads(row[0])
            receipt["result"]["findings"].append(finding)
            db.execute("UPDATE jobs SET result_json=? WHERE id=?", (json.dumps(receipt), self.manifest["review_id"]))
            proof = self.root / "proof.json"
            proof.write_text('{"retained":true}')
            proof_digest = store.register_artifact(db, proof, "application/json")
        path, approval = self.prepared()
        with self.assertRaisesRegex(ValueError, "cover every blocking"):
            repair.admit(self.db, path, owner_approval=approval)
        entry = {"finding_digest": digest(finding), "workflow_commit": "a" * 40,
                 "artifact_digests": [proof_digest], "reason": "The trusted publisher supplies the proof."}
        approval["workflow_evidence"] = [entry]
        with mock.patch("card_agent_repair_approval.subprocess.check_output", return_value="a" * 40):
            for key, value in (("finding_digest", "b" * 64), ("workflow_commit", "b" * 40),
                               ("artifact_digests", ["b" * 64])):
                bad = copy.deepcopy(approval)
                bad["workflow_evidence"][0][key] = value
                with self.assertRaises(ValueError):
                    repair.admit(self.db, path, owner_approval=bad)
            self.assertEqual(repair.admit(self.db, path, owner_approval=approval)["status"], "admitted")
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(db.execute("SELECT 1 FROM claims WHERE claim_key='path:policy/protected-baseline.json'").fetchone())
        proof.write_text("corrupt")
        with self.assertRaisesRegex(ValueError, "missing or corrupt"):
            repair.complete(self.db, self.epoch)

    def test_corrupt_receipt_and_removed_approval_stop_handoff(self):
        path, approval = self.prepared()
        repair.admit(self.db, path, owner_approval=approval)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE events SET payload_json='{}' WHERE event_type='epoch-repair-owner-authorized'")
        with self.assertRaisesRegex(ValueError, "approval event is missing"):
            repair.complete(self.db, self.epoch)

    def test_deferral_is_not_owner_review(self):
        path, approval = self.prepared("defer")
        with self.assertRaisesRegex(ValueError, "refusal boundary"):
            repair.admit(self.db, path, owner_approval=approval)

    def test_artifact_version_grant_requires_ledger_before_model_execution(self):
        path, approval = self.prepared()
        job = self.manifest["replacements"][0]["job"]
        job["claims"]["serialized_boundaries"] = ["artifact-codec", "version-migration"]
        job["path_grant"]["exact"].append("crates/vizier-content-magic/src/artifact.rs")
        path.write_text(json.dumps(self.manifest))
        approval.update(manifest_sha256=store.sha256(path), serialized_boundaries=job["claims"]["serialized_boundaries"])
        with self.assertRaisesRegex(ValueError, "must grant policy/version-migrations.json"):
            repair.admit(self.db, path, owner_approval=approval)
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(repair.pending(db, self.epoch))

    def test_original_required_paths_and_evidence_cannot_be_weakened_by_owner_repair(self):
        path, approval = self.prepared()
        self.manifest["replacements"][0]["job"]["path_grant"]["required"] = ["crates/example/src/state.rs"]
        path.write_text(json.dumps(self.manifest))
        approval["manifest_sha256"] = store.sha256(path)
        with self.assertRaisesRegex(ValueError, "required paths"):
            repair.admit(self.db, path, owner_approval=approval)

    def test_large_grants_are_limited_to_typed_astra_foundations(self):
        import card_agent_contract as contract
        job = copy.deepcopy(self.manifest["replacements"][0]["job"])
        job.update(job_kind="typed-foundation", route="B")
        job["delivery_scope"] = "engine-local"
        job["claims"]["semantic"] = ["target-conjunction"]
        job["claims"]["serialized_boundaries"] = ["typed-ir", "semantic-hash", "artifact-codec",
            "rules-text-renderer", "rules-text-decoder", "version-migration"]
        job["evidence"].update(compiler_tests=["vizier-content-magic-compiler::target_test"],
                               runtime_tests=["vizier-magic::target_test"],
                               roundtrip_tests=["vizier-content-magic-compiler::target_roundtrip"],
                               foundation_cases=["foundation.target_conjunction"])
        job["path_grant"]["exact"] += [f"crates/example/src/owner_{i}.rs" for i in range(60)]
        job["path_grant"]["max_changed_files"] = len(job["path_grant"]["exact"])
        contract.parse_job(job)
        job["execution_profile"] = "luna-edit"
        with self.assertRaisesRegex(ValueError, "path grant"):
            contract.parse_job(job)

    def test_only_terminal_candidate_free_file_claims_can_be_handed_off(self):
        path, approval = self.prepared()
        stopped = {**self.original, "job_id": "stopped-editor"}
        claim = "path:crates/example/src/state.rs"
        with closing(store.connect(self.db)) as db, db:
            wave = db.execute("SELECT wave_id FROM jobs WHERE id=?", (self.original["job_id"],)).fetchone()[0]
            db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                       "VALUES(?,?,'compiler-cluster','A',0,'queued',?,?,?)",
                       (stopped["job_id"], wave, json.dumps(stopped), store.now(), store.now()))
            db.execute("INSERT INTO claims(claim_key,claim_kind,job_id) VALUES(?,'path',?)", (claim, stopped["job_id"]))
        with self.assertRaisesRegex(ValueError, "existing ownership"):
            repair.admit(self.db, path, owner_approval=approval)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='needs_foundation' WHERE id=?", (stopped["job_id"],))
            from card_agent_repair_approval import terminal_claim
            # The selected source has a retained candidate and must never qualify.
            self.assertIsNone(terminal_claim(db, claim, self.original["job_id"]))
            self.assertIsNone(terminal_claim(db, "oracle:reserved", stopped["job_id"]))
        self.assertEqual(repair.admit(self.db, path, owner_approval=approval)["status"], "admitted")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT job_id FROM claims WHERE claim_key=?", (claim,)).fetchone()[0],
                             self.manifest["replacements"][0]["job"]["job_id"])
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (stopped["job_id"],)).fetchone()[0], "needs_foundation")
            self.assertTrue(db.execute("SELECT 1 FROM events WHERE event_type='terminal-claim-handed-to-repair'").fetchone())


if __name__ == "__main__":
    unittest.main()
