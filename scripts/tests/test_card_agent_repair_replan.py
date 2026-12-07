import base64
from contextlib import closing
import copy
import hashlib
import json
import unittest
from unittest import mock

import test_card_agent_foundation_authority as fixtures
from test_card_agent_supervisor import bridge, contract, repair, store, supervisor
import card_agent_contract as card
import card_agent_repair_replan as replan


class RepairReplanTests(unittest.TestCase):
    build_once = fixtures.FoundationAuthorityTests.build_once
    finish = fixtures.FoundationAuthorityTests.finish
    validated_replacement = fixtures.FoundationAuthorityTests.validated_replacement

    def setUp(self):
        fixtures.FoundationAuthorityTests.setUp(self)
        self.first_plan, self.first_result = fixtures.FoundationAuthorityTests.proposal(self)
        self.unsupported = "vizier-magic::tests::unsupported_command_ability_copy"
        self.first_result["replacements"][0]["assignment"]["evidence"]["runtime_tests"].append(self.unsupported)
        _, self.first_payload = fixtures.FoundationAuthorityTests.admit(self, self.first_plan, self.first_result)
        self.first_manifest = copy.deepcopy(self.manifest)
        self.old_job = self.manifest["replacements"][0]["job"]["job_id"]
        self.block_editor(self.old_job)

    def block_editor(self, identity):
        store.set_leasing_paused(self.db, False, "execute repair")
        envelope = bridge.dispatch(self.db, self.root / "artifacts", {"operation": "claim", "worker": "local-astra"})
        self.assertEqual(envelope["job"]["job_id"], identity)
        lease = {"job_id": identity, "worker": "local-astra", "attempt_id": envelope["attempt_id"]}
        result = {
            "contract": card.RESULT_CONTRACT, "schema_version": 1, "job_id": identity,
            "decision": "needs_review", "summary": "No command copies an ability in this engine.",
            "reason": "The invented command-level witness requires an unrelated new feature.",
            "case_ids": [], "test_filters": [], "changed_semantics": [],
            "changed_serialization": [], "remaining_clauses": [], "commit_message": "",
        }
        for name, value in (("result.json", result), ("state.json", {"schema_version": 1, "stage": "needs_review"})):
            data = store.canonical_json(value).encode()
            bridge.dispatch(self.db, self.root / "artifacts", {
                "operation": "put", **lease, "name": name, "data": base64.b64encode(data).decode(),
                "sha256": hashlib.sha256(data).hexdigest(),
            })
        bridge.dispatch(self.db, self.root / "artifacts", {"operation": "finish", **lease})
        store.set_leasing_paused(self.db, True, "admit replan")

    def corrected(self):
        plan = replan.enqueue(self.db, self.epoch)
        result = copy.deepcopy(self.first_result)
        result["summary"] = "Preserve typed text through existing production paths and representational copying."
        evidence = result["replacements"][0]["assignment"]["evidence"]["runtime_tests"]
        evidence.remove(self.unsupported)
        evidence.append("vizier-magic::tests::text_context_representation_copy")
        return plan, result

    def proposed(self):
        plan, result = self.corrected()
        self.finish(plan, result)
        with mock.patch.object(contract, "allowed_path", return_value=True):
            proposal = replan.propose(self.db, self.epoch, self.root / "replans", self.repo, timeout=0)
        return plan, proposal

    def grown_feedback(self):
        """Grow the retained terminal feedback past the bounded evidence item."""
        with closing(store.connect(self.db)) as db, db:
            row = db.execute("SELECT result_json FROM jobs WHERE id=?", (self.old_job,)).fetchone()
            result = json.loads(row[0])
            result["summary"] = "No command copies an ability in this engine. " * 45
            result["reason"] = "The invented command-level witness requires an unrelated new feature. " * 29
            result["remaining_clauses"] = [f"clause {i}: " + "retained editor detail " * 21 for i in range(32)]
            db.execute("UPDATE jobs SET result_json=? WHERE id=?", (json.dumps(result), self.old_job))
        return result

    def oversized(self):
        """Build the real packet whose planning context outgrew one bounded item."""
        plan, _ = self.corrected()
        header, _ = contract.context(plan)
        header["replan"]["guidance"] += "".join(
            f" Clause {i} still needs an executable witness." for i in range(1200))
        self.assertGreater(len(store.canonical_json(header)), contract.MAX_EVIDENCE_BYTES)
        with closing(store.connect(self.db)) as db:
            entry = supervisor.context_evidence(db, plan, header)
        return {**plan, "evidence": [entry, *plan["evidence"][1:]]}, header

    def test_ordinary_planning_context_stays_a_plain_evidence_item(self):
        from card_agent_review_evidence import decode_attachment
        plan, _ = self.corrected()
        self.assertIsNone(decode_attachment(plan["evidence"][0]))
        self.assertEqual(contract.context(plan)[0]["epoch_id"], self.epoch)

    def test_oversized_planning_context_is_attached_losslessly_within_the_item_limit(self):
        from card_agent_review_evidence import decode_attachment
        plan, header = self.oversized()
        entry = plan["evidence"][0]
        self.assertLessEqual(len(entry["content"]), contract.MAX_EVIDENCE_BYTES)
        name, data = decode_attachment(entry)
        self.assertEqual(name, "repair-context.json")
        self.assertGreater(len(data), contract.MAX_EVIDENCE_BYTES)
        self.assertEqual(json.loads(data), header)
        self.assertEqual(json.loads(entry["content"])["binding"]["target_commit"], plan["base_ref"])
        contract.parse_job(plan)
        decoded, candidates = contract.context(plan)
        self.assertEqual(decoded, header)
        self.assertEqual(decoded["replan"]["manifest"], self.first_manifest)
        self.assertEqual(candidates, [json.loads(item["content"]) for item in self.first_plan["evidence"][1:]])

    def test_attached_planning_context_cannot_be_retargeted_or_altered(self):
        plan, _ = self.oversized()
        with self.assertRaisesRegex(ValueError, "another target"):
            contract.context({**plan, "base_ref": "0" * 40})
        tampered = copy.deepcopy(plan)
        envelope = json.loads(tampered["evidence"][0]["content"])
        envelope["artifact"]["data"] = base64.b64encode(b'{"replan": "substituted"}').decode()
        content = store.canonical_json(envelope)
        tampered["evidence"][0] = {"label": "repair-context", "content": content,
                                   "sha256": hashlib.sha256(content.encode()).hexdigest()}
        with self.assertRaisesRegex(ValueError, "compressed review attachment"):
            contract.context(tampered)

    def test_attached_context_requires_the_exact_reviewed_target_receipt(self):
        plan, header = self.oversized()
        with closing(store.connect(self.db)) as db:
            with self.assertRaisesRegex(ValueError, "exact reviewed target receipt"):
                supervisor.context_evidence(db, {**plan, "base_ref": "0" * 40}, header)

    def test_grown_feedback_keeps_one_retained_replan_across_recomputation(self):
        from card_agent_review_evidence import decode_attachment
        result = self.grown_feedback()
        # The real cap is unchanged; this proves the packet, its retained
        # digest and its recomputation all survive the attached transport.
        with mock.patch.object(contract, "MAX_EVIDENCE_BYTES", 20000):
            plan = replan.enqueue(self.db, self.epoch)
            self.assertEqual(replan.enqueue(self.db, self.epoch), plan)
        self.assertIsNotNone(decode_attachment(plan["evidence"][0]))
        header, _ = contract.context(plan)
        self.assertEqual(header["replan"]["blocked_jobs"][0]["result"]["reason"], result["reason"])
        self.assertEqual(header["replan"]["blocked_jobs"][0]["result"]["remaining_clauses"],
                         result["remaining_clauses"])
        with closing(store.connect(self.db)) as db:
            self.assertEqual(len(replan.review_events(db, self.epoch, header["review_id"])), 1)

    def test_plan_retains_original_candidates_manifest_feedback_and_one_budget(self):
        plan, _ = self.corrected()
        self.assertEqual(replan.enqueue(self.db, self.epoch), plan)
        self.assertEqual(plan["evidence"][1:], self.first_plan["evidence"][1:])
        header, _ = contract.context(plan)
        context = header["replan"]
        self.assertEqual(context["manifest"], self.first_manifest)
        self.assertEqual(context["blocked_jobs"][0]["job_id"], self.old_job)
        self.assertEqual(context["prior_compatibility"], self.first_result["compatibility"])
        self.assertIn("no command exists", context["guidance"])
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='epoch-repair-replan-enqueued'").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE job_id=?", (self.old_job,)).fetchone()[0], 1)
            before = db.execute("SELECT result_json FROM jobs WHERE id=?", (self.first_plan["job_id"],)).fetchone()[0]
            self.assertEqual(json.loads(before)["result"], self.first_result)

    def test_wait_progress_can_pump_shared_work_without_admitting(self):
        plan, result = self.corrected()
        progress = mock.Mock(side_effect=lambda: self.finish(plan, result))
        with mock.patch.object(contract, "allowed_path", return_value=True):
            proposal = replan.propose(self.db, self.epoch, self.root / "replans", self.repo,
                                      timeout=5, poll_interval=0, progress=progress)
        self.assertEqual(proposal["status"], "ready")
        progress.assert_called_once()
        with closing(store.connect(self.db)) as db:
            self.assertEqual(json.loads(repair.pending(db, self.epoch)["payload_json"]), self.first_payload)
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.old_job,)).fetchone()[0], "needs_review")
            self.assertTrue(db.execute("SELECT 1 FROM claims WHERE job_id=?", (self.old_job,)).fetchone())

    def test_replacement_is_atomic_and_still_requires_fresh_validation(self):
        plan, proposal = self.proposed()
        with mock.patch.object(contract, "allowed_path", return_value=True):
            admitted = replan.apply(self.db, self.epoch, plan["job_id"], proposal["manifest_path"], self.repo)
            self.assertEqual(admitted["status"], "admitted")
            again = replan.apply(self.db, self.epoch, plan["job_id"], proposal["manifest_path"], self.repo)
            self.assertEqual(again["status"], "already-admitted")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.old_job,)).fetchone()[0], "superseded")
            self.assertFalse(db.execute("SELECT 1 FROM claims WHERE job_id=?", (self.old_job,)).fetchone())
            self.assertTrue(db.execute("SELECT 1 FROM claims WHERE job_id=?", (admitted["jobs"][0],)).fetchone())
            payload = json.loads(repair.pending(db, self.epoch)["payload_json"])
            self.manifest = repair.read_manifest(repair.artifact(db, payload["manifest_digest"]))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='epoch-repair-admitted'").fetchone()[0], 2)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE job_id=?", (self.old_job,)).fetchone()[0], 1)
        self.assertEqual(repair.complete(self.db, self.epoch)["status"], "waiting")
        self.validated_replacement()
        self.assertEqual(repair.complete(self.db, self.epoch)["status"], "applied")
        with closing(store.connect(self.db)) as db:
            from card_agent_repair_approval import require_retained
            require_retained(db, self.first_manifest, self.first_payload)
            require_retained(db, self.manifest, payload)

    def test_only_planner_added_proof_can_change(self):
        plan, result = self.corrected()
        contract.parse_result(result, plan)
        for mutate, message in (
            (lambda r: r["replacements"][0]["assignment"]["evidence"].update(set_cases=["FEM.replacement-proof"]), "evidence"),
            (lambda r: r["compatibility"].update(reason="Drop the prior data decision"), "compatibility decision"),
            (lambda r: r["replacements"][0]["assignment"]["claims"].update(semantic=["ability.unrelated-context"]), "foundation ownership"),
        ):
            invalid = copy.deepcopy(result)
            mutate(invalid)
            with self.assertRaisesRegex(ValueError, message):
                contract.parse_result(invalid, plan)

    def test_changed_feedback_cannot_reset_replan_budget(self):
        self.corrected()
        with closing(store.connect(self.db)) as db, db:
            row = db.execute("SELECT result_json FROM jobs WHERE id=?", (self.old_job,)).fetchone()
            result = json.loads(row[0])
            result["reason"] += " Changed later."
            db.execute("UPDATE jobs SET result_json=? WHERE id=?", (json.dumps(result), self.old_job))
        with self.assertRaisesRegex(ValueError, "budget exhausted"):
            replan.enqueue(self.db, self.epoch)

    def test_distinct_review_has_its_own_correction_budget(self):
        first, _ = self.corrected()
        original_packet = supervisor.packet

        def later_review(*args, **kwargs):
            plan, wave = original_packet(*args, **kwargs)
            header, _ = contract.context(plan)
            header["review_id"] = "review-independent-next"
            plan["evidence"][0] = supervisor.evidence("repair-context", header)
            return plan, wave

        # Independent review eligibility is enforced by supervisor.packet;
        # isolate the accounting boundary here without another engine build.
        with mock.patch.object(supervisor, "packet", side_effect=later_review):
            second = replan.enqueue(self.db, self.epoch)
            self.assertEqual(replan.enqueue(self.db, self.epoch), second)
        self.assertNotEqual(first["job_id"], second["job_id"])
        with closing(store.connect(self.db)) as db:
            self.assertEqual(len(replan.review_events(db, self.epoch,
                contract.context(first)[0]["review_id"])), 1)
            self.assertEqual(len(replan.review_events(db, self.epoch,
                "review-independent-next")), 1)

    def test_legacy_packet_is_regenerated_without_changing_receipt(self):
        with mock.patch.object(replan, "VERSION", replan.LEGACY_VERSION):
            legacy, _ = self.corrected()
        self.assertEqual(replan.enqueue(self.db, self.epoch), legacy)
        context = contract.context(legacy)[0]["replan"]
        self.assertEqual(context["max_replans_per_epoch"], 1)
        replan.validate_budget(context)

    def test_second_terminal_repair_cannot_purchase_another_replan(self):
        plan, proposal = self.proposed()
        with mock.patch.object(contract, "allowed_path", return_value=True):
            admitted = replan.apply(self.db, self.epoch, plan["job_id"], proposal["manifest_path"], self.repo)
        self.block_editor(admitted["jobs"][0])
        for _ in range(2):
            with self.assertRaisesRegex(ValueError, "budget exhausted"):
                replan.enqueue(self.db, self.epoch)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='epoch-repair-replan-enqueued'").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE job_id=?", (plan["job_id"],)).fetchone()[0], 1)

    def test_live_or_candidate_jobs_cannot_replan(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='leased' WHERE id=?", (self.old_job,))
        with self.assertRaisesRegex(ValueError, "blocked candidate-free"):
            replan.enqueue(self.db, self.epoch)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='needs_review',candidate_json='{}' WHERE id=?", (self.old_job,))
        with self.assertRaisesRegex(ValueError, "blocked candidate-free"):
            replan.enqueue(self.db, self.epoch)

    def test_conflicting_grant_rolls_back_prior_claim_release(self):
        plan, result = self.corrected()
        path = "crates/vizier-magic/src/game/other_owner_tests.rs"
        result["replacements"][0]["assignment"]["path_grant"]["exact"].append(path)
        self.finish(plan, result)
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO owner_reservations VALUES(?,?,?,?,?,?)",
                       (f"path:{path}", "unrelated-editor", "active ownership", 1, store.now(), store.now()))
        with mock.patch.object(contract, "allowed_path", return_value=True):
            proposal = replan.propose(self.db, self.epoch, self.root / "replans", self.repo, timeout=0)
            with self.assertRaisesRegex(ValueError, "existing ownership"):
                replan.apply(self.db, self.epoch, plan["job_id"], proposal["manifest_path"], self.repo)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.old_job,)).fetchone()[0], "needs_review")
            self.assertTrue(db.execute("SELECT 1 FROM claims WHERE job_id=?", (self.old_job,)).fetchone())
            self.assertEqual(json.loads(repair.pending(db, self.epoch)["payload_json"]), self.first_payload)
            self.assertFalse(db.execute("SELECT 1 FROM events WHERE event_type='epoch-repair-replan-applied'").fetchone())

    def test_wrong_epoch_and_live_queue_cannot_apply(self):
        plan, proposal = self.proposed()
        with self.assertRaisesRegex(ValueError, "another epoch"):
            replan.apply(self.db, "other-epoch", plan["job_id"], proposal["manifest_path"], self.repo)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='leased' WHERE id=?", (self.original["job_id"],))
        with self.assertRaisesRegex(ValueError, "quiescent queue"):
            replan.apply(self.db, self.epoch, plan["job_id"], proposal["manifest_path"], self.repo)


if __name__ == "__main__":
    unittest.main()
