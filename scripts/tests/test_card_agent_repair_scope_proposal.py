from contextlib import closing
import base64
import copy
import hashlib
import json
import subprocess
import sys
import unittest
from unittest import mock

import test_card_agent_repair_replan as fixtures
from test_card_agent_supervisor import contract, repair, store, supervisor
from test_card_agent_astra import bridge
from test_card_agent_epoch_build import output
import card_agent_repair_replan as replan
import card_agent_repair_scope_proposal as scope
from card_agent_profiles import invocation, lane_receipt


class ScopeProposalTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.RepairReplanTests()
        self.addCleanup(self.fixture.doCleanups)
        self.fixture.setUp()
        self.db, self.root, self.repo, self.epoch = self.fixture.db, self.fixture.root, self.fixture.repo, self.fixture.epoch
        plan, proposed = self.fixture.proposed()
        with mock.patch.object(contract, "allowed_path", return_value=True):
            admitted = replan.apply(self.db, self.epoch, plan["job_id"], proposed["manifest_path"], self.repo)
        self.job_id = admitted["jobs"][0]
        self.fixture.block_editor(self.job_id)
        with closing(store.connect(self.db)) as db:
            self.prior = json.loads(repair.pending(db, self.epoch)["payload_json"])
            self.manifest = repair.read_manifest(repair.artifact(db, self.prior["manifest_digest"]))
        self.path = "crates/vizier-magic-state/src/state/merkle_hash.rs"
        self.witness = "vizier-magic::state::merkle_hash::tests::profile_30_has_a_frozen_known_answer"

    def proposal(self):
        plan = scope.enqueue(self.db, self.epoch)
        before = self.manifest["replacements"][0]["job"]
        assignment = {key: copy.deepcopy(before[key]) for key in contract.ASSIGNMENT_FIELDS}
        assignment["path_grant"]["exact"].append(self.path)
        assignment["path_grant"]["max_changed_files"] += 1
        assignment["evidence"]["roundtrip_tests"].append(self.witness)
        assignment["contract_spec"] += " Pin old event32/hash30; preserve frozen answers."
        return plan, {"decision": "repair", "summary": "Add the missing frozen-hash proof owner.",
            "replacements": [{"candidate_id": self.fixture.candidate, "assignment": assignment}],
            "compatibility": copy.deepcopy(self.prior["owner_approval"]["compatibility_decision"])}

    def prepared(self):
        plan, result = self.proposal()
        self.fixture.finish(plan, result)
        with mock.patch.object(contract, "allowed_path", return_value=True):
            prepared = scope.prepare(self.db, self.epoch, plan["job_id"], self.root / "scope", self.repo)
        return plan, prepared

    def snapshot(self):
        with closing(store.connect(self.db)) as db:
            return {table: [tuple(row) for row in db.execute(f"SELECT * FROM {table} ORDER BY rowid")]
                    for table in ("jobs", "attempts", "claims", "candidates", "validations", "events")}

    def test_spent_replan_can_use_one_fresh_scope_receipt_without_resetting_any_counter(self):
        with closing(store.connect(self.db)) as db, db:
            # Match the live second semantic review without changing its
            # frozen receipt: another failed review consumes the legacy cap.
            row = db.execute("SELECT * FROM jobs WHERE id=?", (self.manifest["review_id"],)).fetchone()
            value = json.loads(row["job_json"])
            value["job_id"] = "earlier-review"
            db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                       "VALUES(?,?,'semantic-review','D',5,'failed',?,'2000','2000')",
                       (value["job_id"], row["wave_id"], json.dumps(value)))
            db.execute("UPDATE jobs SET automatic_edit_retries=1,automatic_validation_retries=1 WHERE id=?", (self.job_id,))
            old_job = dict(db.execute("SELECT * FROM jobs WHERE id=?", (self.job_id,)).fetchone())
            old_attempts = [tuple(r) for r in db.execute("SELECT * FROM attempts WHERE job_id=?", (self.job_id,))]
        plan, prepared = self.prepared()
        with mock.patch.object(contract, "allowed_path", return_value=True):
            result = scope.apply(self.db, self.epoch, plan["job_id"], prepared["manifest_path"], prepared["supersedes"], self.repo)
            self.assertEqual(result["status"], "amended")
            self.assertEqual(scope.apply(self.db, self.epoch, plan["job_id"], prepared["manifest_path"], prepared["supersedes"], self.repo)["status"], "already-amended")
        self.assertEqual(result["jobs"], [self.job_id])
        self.assertEqual(repair.complete(self.db, self.epoch)["status"], "waiting")
        with closing(store.connect(self.db)) as db:
            job = db.execute("SELECT * FROM jobs WHERE id=?", (self.job_id,)).fetchone()
            self.assertEqual((job["automatic_edit_retries"], job["automatic_validation_retries"]), (1, 1))
            self.assertEqual([tuple(r) for r in db.execute("SELECT * FROM attempts WHERE job_id=?", (self.job_id,))], old_attempts)
            retained = json.loads(db.execute("SELECT payload_json FROM events WHERE entity_id=? AND event_type='repair-scope-amended'", (self.job_id,)).fetchone()[0])
            self.assertEqual(retained["prior_job"], old_job)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='epoch-repair-replan-enqueued'").fetchone()[0], 1)
            current = json.loads(repair.pending(db, self.epoch)["payload_json"])
            amended = repair.read_manifest(repair.artifact(db, current["manifest_digest"]))
            from card_agent_repair_approval import require_retained
            require_retained(db, self.manifest, self.prior)
            require_retained(db, amended, current)
            self.assertEqual(current["owner_approval"]["approved_by"], f"astra:{plan['job_id']}")
            self.assertEqual(current["owner_approval"]["compatibility_decision"], self.prior["owner_approval"]["compatibility_decision"])
            self.assertTrue(db.execute("SELECT 1 FROM claims WHERE job_id=? AND claim_key=?", (self.job_id, "path:" + self.path)).fetchone())
        with self.assertRaisesRegex(ValueError, "amendment budget exhausted"):
            scope.enqueue(self.db, self.epoch)
        self.fixture.manifest = amended
        self.fixture.validated_replacement()
        self.assertEqual(repair.complete(self.db, self.epoch)["status"], "applied")

    def test_planning_is_nonblocking_deduplicated_and_preserves_candidate_evidence(self):
        before = self.snapshot()
        plan, _ = self.proposal()
        self.assertEqual(scope.enqueue(self.db, self.epoch), plan)
        self.assertEqual(plan["evidence"][1:], self.fixture.first_plan["evidence"][1:])
        self.assertEqual(scope.prepare(self.db, self.epoch, plan["job_id"], self.root, self.repo)["status"], "waiting")
        after = self.snapshot()
        for table in ("claims", "attempts", "candidates", "validations"):
            self.assertEqual(after[table], before[table])
        self.assertEqual(sum(row[3] == scope.EVENT for row in after["events"]), 1)

    def test_omitted_duplicate_compatibility_uses_retained_scope_decision(self):
        plan, expected = self.proposal()
        raw = copy.deepcopy(expected)
        del raw["compatibility"]
        self.assertEqual(contract.parse_result(raw, plan), expected)
        self.assertNotIn("compatibility", raw)
        with mock.patch.object(contract, "allowed_path", return_value=True):
            authority = contract.context(plan)[0]["authority"]
            self.assertEqual(contract.manifest(plan, raw, self.repo, authority=authority),
                             contract.manifest(plan, expected, self.repo, authority=authority))
        for value in (None, {}, {**expected["compatibility"], "reason": "changed"}):
            with self.assertRaises(ValueError):
                contract.parse_result({**raw, "compatibility": value}, plan)

    def test_result_cannot_change_compatibility_claims_evidence_or_contract_obligations(self):
        plan, good = self.proposal()
        self.assertEqual(contract.parse_result(good, plan), good)
        for mutate in (
                lambda r: r["compatibility"].update(reason="another strategy"),
                lambda r: r["replacements"][0]["assignment"]["claims"]["semantic"].append("new.owner"),
                lambda r: r["replacements"][0]["assignment"]["evidence"].update(runtime_tests=[]),
                lambda r: r["replacements"][0]["assignment"].update(contract_spec="Discard original proof"),
                lambda r: r["replacements"][0]["assignment"]["path_grant"].update(exact=[self.path]),
                lambda r: r["replacements"][0]["assignment"].update(examples=["crates/other/example.rs"])):
            invalid = copy.deepcopy(good)
            mutate(invalid)
            with self.assertRaises(ValueError):
                contract.parse_result(invalid, plan)
        header, _ = contract.context(plan)
        before = header["scope_amendment"]["manifest"]["replacements"][0]["job"]
        before["contract_spec"] = "x" * 3946
        good["replacements"][0]["assignment"]["contract_spec"] = before["contract_spec"] + " Pin old event32/hash30; preserve frozen answers."
        plan["evidence"][0] = supervisor.evidence("repair-context", header)
        self.assertEqual(contract.parse_result(good, plan), good)

    def test_stale_feedback_cannot_purchase_another_scope_proposal(self):
        self.proposal()
        with closing(store.connect(self.db)) as db, db:
            row = db.execute("SELECT result_json FROM jobs WHERE id=?", (self.job_id,)).fetchone()
            result = json.loads(row[0])
            result["reason"] += " later change"
            db.execute("UPDATE jobs SET result_json=? WHERE id=?", (json.dumps(result), self.job_id))
        with self.assertRaisesRegex(ValueError, "budget exhausted"):
            scope.enqueue(self.db, self.epoch)

    def test_conflicting_added_owner_rolls_back_the_entire_amendment(self):
        plan, prepared = self.prepared()
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO owner_reservations VALUES(?,?,?,?,?,?)", ("path:" + self.path, "other-worker", "owned", 1, store.now(), store.now()))
        before = self.snapshot()
        with mock.patch.object(contract, "allowed_path", return_value=True), self.assertRaisesRegex(ValueError, "conflicts with ownership"):
            scope.apply(self.db, self.epoch, plan["job_id"], prepared["manifest_path"], prepared["supersedes"], self.repo)
        self.assertEqual(self.snapshot(), before)

    def test_wrong_epoch_active_queue_or_tampered_receipt_cannot_amend(self):
        plan, prepared = self.prepared()
        with self.assertRaisesRegex(ValueError, "another epoch"):
            scope.apply(self.db, "wrong", plan["job_id"], prepared["manifest_path"], prepared["supersedes"], self.repo)
        store.set_leasing_paused(self.db, False, "busy")
        with self.assertRaisesRegex(ValueError, "paused, quiescent"):
            scope.apply(self.db, self.epoch, plan["job_id"], prepared["manifest_path"], prepared["supersedes"], self.repo)
        store.set_leasing_paused(self.db, True, "ready")
        with closing(store.connect(self.db)) as db, db:
            receipt = json.loads(db.execute("SELECT result_json FROM jobs WHERE id=?", (plan["job_id"],)).fetchone()[0])
            receipt["result"]["summary"] = "Retained receipt bytes were changed after completion."
            db.execute("UPDATE jobs SET result_json=? WHERE id=?", (json.dumps(receipt), plan["job_id"]))
        before = self.snapshot()
        # A still-well-formed decision with changed bytes fails its immutable
        # artifact binding.
        with self.assertRaisesRegex(ValueError, "artifact is missing or corrupt"):
            scope.apply(self.db, self.epoch, plan["job_id"], prepared["manifest_path"], prepared["supersedes"], self.repo)
        self.assertEqual(self.snapshot(), before)

    def test_maintenance_uses_existing_bridge_and_receipts_without_unpausing(self):
        plan, result = self.proposal()
        request = {"operation": "claim", "worker": "maintenance-astra", "scope_proposal": plan["job_id"]}
        before = self.snapshot()
        self.assertIsNone(bridge.dispatch(self.db, self.root / "artifacts", {"operation": "claim", "worker": "ordinary-astra"}))
        envelope = bridge.dispatch(self.db, self.root / "artifacts", request)
        self.assertEqual(envelope["job"], plan)
        self.assertIsNone(envelope["authority"])
        with closing(store.connect(self.db)) as db:
            self.assertTrue(store.leasing_paused(db))
            self.assertGreater(store.live_lease_count(db), 0)
        with self.assertRaisesRegex(ValueError, "quiescent"):
            bridge.dispatch(self.db, self.root / "artifacts", request)
        lease = {"job_id": plan["job_id"], "worker": request["worker"], "attempt_id": envelope["attempt_id"]}
        bridge.dispatch(self.db, self.root / "artifacts", {"operation": "heartbeat", **lease})
        receipt = {"policy": contract.POLICY, "job_digest": scope.digest(plan), "commit": plan["base_ref"],
                   "tree": output(("git", "rev-parse", f"{plan['base_ref']}^{{tree}}"), self.repo),
                   "execution": lane_receipt(plan["execution_profile"]),
                   "wall_seconds": 1, "result": result}
        data = json.dumps(receipt).encode()
        bridge.dispatch(self.db, self.root / "artifacts", {"operation": "put", **lease, "name": "review.json",
                        "data": base64.b64encode(data).decode(), "sha256": hashlib.sha256(data).hexdigest()})
        state = json.dumps({**invocation(plan["execution_profile"]), "stage": "editing"}).encode()
        bridge.dispatch(self.db, self.root / "artifacts", {"operation": "put", **lease, "name": "state.json",
                        "data": base64.b64encode(state).decode(), "sha256": hashlib.sha256(state).hexdigest()})
        bridge.dispatch(self.db, self.root / "artifacts", {"operation": "finish", **lease})
        with closing(store.connect(self.db)) as db:
            self.assertTrue(store.leasing_paused(db))
            self.assertEqual(store.live_lease_count(db), 0)
        with mock.patch.object(contract, "allowed_path", return_value=True):
            prepared = scope.prepare(self.db, self.epoch, plan["job_id"], self.root / "scope", self.repo)
            self.assertEqual(prepared["status"], "ready")
        after = self.snapshot()
        for table in ("claims", "candidates", "validations"):
            self.assertEqual(after[table], before[table])
        self.assertEqual(next(r for r in after["jobs"] if r[0] == self.job_id),
                         next(r for r in before["jobs"] if r[0] == self.job_id))
        with self.assertRaisesRegex(ValueError, "unattempted"):
            bridge.dispatch(self.db, self.root / "artifacts", request)

    def test_maintenance_rejects_foreign_work_authority_unpause_and_stale_packet(self):
        plan, _ = self.proposal()
        request = {"operation": "claim", "worker": "maintenance-astra", "scope_proposal": plan["job_id"]}
        for change in ({"scope_proposal": self.job_id}, {"scope_proposal": self.fixture.first_plan["job_id"]},
                       {"authority": "foreign"}, {"follow_canary": True}):
            before = self.snapshot()
            with self.assertRaises(ValueError):
                bridge.dispatch(self.db, self.root / "artifacts", {**request, **change})
            self.assertEqual(self.snapshot(), before)
        store.set_leasing_paused(self.db, False, "ordinary leasing")
        with self.assertRaisesRegex(ValueError, "paused, quiescent"):
            bridge.dispatch(self.db, self.root / "artifacts", request)
        store.set_leasing_paused(self.db, True, "paused")
        with closing(store.connect(self.db)) as db, db:
            store.acquire_lease_authority(db, "other-parent")
        with self.assertRaisesRegex(ValueError, "another lease authority"):
            bridge.dispatch(self.db, self.root / "artifacts", request)
        with closing(store.connect(self.db)) as db, db:
            store.release_lease_authority(db, "other-parent")
            changed = copy.deepcopy(plan)
            changed["subject"] += " changed"
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (json.dumps(changed), plan["job_id"]))
        before = self.snapshot()
        with self.assertRaisesRegex(ValueError, "exact retained"):
            bridge.dispatch(self.db, self.root / "artifacts", request)
        self.assertEqual(self.snapshot(), before)

    def test_cli_enqueues_then_polls_the_same_retained_job(self):
        command = [sys.executable, str(scope.Path(scope.__file__)), "enqueue", str(self.db), self.epoch]
        enqueued = json.loads(subprocess.check_output(command, text=True))
        command[2] = "poll"
        command += ["--job-id", enqueued["job_id"]]
        polled = json.loads(subprocess.check_output(command, text=True))
        self.assertEqual(polled, {**enqueued, "status": "waiting"})

    def test_scope_allowance_is_over_retained_assignment_not_a_renewed_replan(self):
        plan, result = self.proposal()
        header, sources = contract.context(plan)
        previous = header["scope_amendment"]["manifest"]["replacements"][0]["job"]
        original = set(sources[0]["job"]["path_grant"]["exact"])
        additions = 48 - len(set(previous["path_grant"]["exact"]) - original)
        paths = [f"crates/vizier-magic/src/game/previous_scope_{i}.rs" for i in range(additions)]
        previous["path_grant"]["exact"].extend(paths)
        previous["path_grant"]["max_changed_files"] += additions
        assignment = result["replacements"][0]["assignment"]
        assignment["path_grant"]["exact"].extend(paths)
        assignment["path_grant"]["max_changed_files"] += additions
        plan["evidence"][0] = supervisor.evidence("repair-context", header)
        self.assertEqual(len(set(assignment["path_grant"]["exact"]) - original), 49)
        with mock.patch.object(contract, "allowed_path", return_value=True):
            contract.manifest(plan, result, self.repo, authority=header["authority"])
            ordinary = copy.deepcopy(plan)
            del header["scope_amendment"]
            ordinary["evidence"][0] = supervisor.evidence("repair-context", header)
            with self.assertRaisesRegex(ValueError, "repair path budget"):
                contract.manifest(ordinary, result, self.repo, authority=header["authority"])


if __name__ == "__main__":
    unittest.main()
