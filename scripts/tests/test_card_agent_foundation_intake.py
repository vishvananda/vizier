"""Fresh foundation reassessment uses the shared reviewer, never an editor."""

from contextlib import closing
import copy
import json
from pathlib import Path
import subprocess
import sys
import unittest
from unittest import mock

import card_agent_contract as card
import card_agent_foundation_intake as fresh
import card_agent_foundation_intake_contract as contract
import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_supervisor_contract as supervisor
import card_agent_workset_batch as batch
import card_agent_workset_claim as claims
import card_agent_workset_dispatch as dispatch
import card_agent_worksets as intake
from card_agent_profiles import lane_receipt
from card_agent_review import digest
from card_agent_supervisor import evidence
import test_card_agent_lane_intake as fixtures
from test_card_agent_astra import review


class FoundationIntakeTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.LaneIntakeTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        for key in ("db", "repo", "root", "base", "owner", "second"):
            setattr(self, key, getattr(self.fixture, key))
        self.source = self.foundation(self.fixture.first)
        self.workflow = fresh.git(self.repo, "rev-parse", "HEAD")
        self.scope = dict(authority=self.owner, lane_id="a", generation=1)
        self.proofs = {group: [f"vizier-magic::tests::{group}_foundation"]
                       for group in ("hash", "checkpoint", "replay", "compatibility")}
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET config_json=?", (store.canonical_json(
                {"workflow_commit": self.workflow, "max_cards": 12, "workers": 6, "validators": 2}),))

    def foundation(self, source):
        job = copy.deepcopy(source)
        job.update(job_kind="typed-foundation", route="B", delivery_scope="engine-local", execution_profile="astra-implement")
        job["claims"]["semantic"] = ["foundation.test"]
        job["claims"]["serialized_boundaries"] = ["semantic-hash"]
        job["evidence"].update(foundation_cases=["foundation.05-effects.test"],
            compiler_tests=["vizier-content-magic-compiler::tests::foundation"],
            roundtrip_tests=["vizier-content-magic-compiler::tests::foundation_roundtrip"],
            runtime_tests=[f"vizier-magic::tests::{group}_foundation" for group in ("hash", "checkpoint", "replay", "compatibility")])
        card.parse_job(job)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET kind=?,route=?,job_json=? WHERE id=?",
                (job["job_kind"], job["route"], store.canonical_json(job), job["job_id"]))
        return job

    def enqueue(self, source=None, **scope):
        return fresh.enqueue(self.db, (source or self.source)["job_id"], self.repo, self.root / "fresh", **(scope or self.scope))

    def result(self, decision="planned"):
        return {"decision": decision, "summary": "Preserve the pinned hash contract and add exact runtime proof.",
            "assignment": {key: copy.deepcopy(self.source[key]) for key in supervisor.ASSIGNMENT_FIELDS} if decision == "planned" else None,
            "compatibility": {"strategy": "unchanged", "boundaries": ["semantic-hash"],
                "reason": "The existing representation remains byte-compatible.", "tests": self.proofs} if decision == "planned" else None}

    def receipt(self, plan, result=None):
        header, _ = contract.context(plan)
        return {"policy": contract.POLICY, "job_digest": digest(plan), "commit": plan["base_ref"],
            "tree": header["tree_binding"]["target_tree"], "workflow_commit": self.workflow,
            "execution": lane_receipt(plan["execution_profile"]),
            "wall_seconds": 1, "result": result or self.result()}

    def retain(self, plan, receipt=None):
        receipt = receipt or self.receipt(plan)
        path = self.root / (digest(receipt) + "-receipt.json")
        path.write_text(store.canonical_json(receipt))
        with closing(store.connect(self.db)) as db, db:
            checksum = store.register_artifact(db, path, "application/json")
            db.execute("UPDATE jobs SET status='investigated',result_json=? WHERE id=?", (store.canonical_json(receipt), plan["job_id"]))
            store.record_event(db, "job", plan["job_id"], "supervisor-finished", {"artifact_digest": checksum})
        return path

    def collect(self, plan, **scope):
        return fresh.collect(self.db, plan["job_id"], self.repo, **(scope or self.scope))

    def open_dispatch(self):
        self.enterContext(mock.patch.object(dispatch.Dispatcher, "run"))
        return self.enterContext(dispatch.running(self.db, None, self.base, self.root / "state", 6,
            authority=self.owner, repo=self.repo, lane_id="a", generation=1))

    def test_disjoint_peer_progress_does_not_invalidate_retained_decision(self):
        plan = self.enqueue()
        path = self.retain(plan)
        receipt = path.read_bytes()
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO claims VALUES('path:crates/vizier-magic/src/peer.rs',?,'path')", (self.second["job_id"],))
            db.execute("INSERT INTO owner_reservations(claim_key,owner,reason,created_at,updated_at) "
                "VALUES('path:crates/vizier-magic/src/other.rs',?,'peer progress',?,?)",
                (self.second["job_id"], store.now(), store.now()))
            db.execute("UPDATE jobs SET updated_at='2099-01-01' WHERE id=?", (self.second["job_id"],))
            db.execute("UPDATE canary_runs SET completed_epochs=1,updated_at='2099-01-01'")
        self.assertEqual(self.enqueue(), plan)
        outcome = self.collect(plan)
        self.assertEqual(outcome["status"], "reassessed")
        self.assertEqual(outcome["current"]["remaining_epochs"], 1)
        self.assertEqual(path.read_bytes(), receipt)

    def test_current_applicable_owners_report_conflict_without_changing_proof(self):
        plan = self.enqueue()
        self.retain(plan)
        outcome = self.collect(plan)
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO owner_reservations(claim_key,owner,reason,created_at,updated_at) "
                "VALUES(?,?,'peer owns foundation',?,?)",
                ("serialization:semantic-hash", self.second["job_id"], store.now(), store.now()))
        changed = self.collect(plan)
        self.assertEqual(changed["receipt_digest"], outcome["receipt_digest"])
        self.assertEqual(changed["proposal_digest"], outcome["proposal_digest"])
        self.assertTrue(changed["current"]["conflicts"], changed)
        self.assertFalse(changed["implementation_authorized"])

    def test_wrong_lane_generation_and_source_history_are_rejected(self):
        plan = self.enqueue()
        self.retain(plan)
        for scope in ({**self.scope, "lane_id": "b"}, {**self.scope, "generation": 2}, {**self.scope, "authority": "wrong"}):
            with self.subTest(scope=scope), self.assertRaises(ValueError):
                self.collect(plan, **scope)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET failure_reason='rewritten source history' WHERE id=?", (self.source["job_id"],))
        with self.assertRaisesRegex(ValueError, "stale"):
            self.collect(plan)

    def test_receipt_requires_exact_lane_tree_workflow_and_retained_artifact(self):
        plan = self.enqueue()
        for key, replacement in (("policy", "forged"), ("job_digest", "0" * 64), ("commit", "0" * 40),
                ("tree", "0" * 40), ("workflow_commit", "0" * 40),
                ("execution", {"model": "gpt-5.6-luna", "reasoning_effort": "low"})):
            receipt = self.receipt(plan)
            receipt[key] = replacement
            self.retain(plan, receipt)
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, "receipt changed"):
                self.collect(plan)
        self.retain(plan)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE events SET payload_json='{}' WHERE event_type='supervisor-finished'")
        with self.assertRaisesRegex(ValueError, "receipt changed"):
            self.collect(plan)

    def test_forged_or_out_of_authority_assignments_are_rejected(self):
        plan = self.enqueue()
        self.assertEqual(contract.preflight(self.result(), plan, self.repo), self.result())
        for change in (
                lambda r: r.update(decision="admit"),
                lambda r: r["assignment"].update(base_ref="0" * 40),
                lambda r: r["assignment"]["claims"].update(serialized_boundaries=[]),
                lambda r: r["assignment"]["evidence"].update(runtime_tests=[]),
                lambda r: r["compatibility"]["tests"].update(checkpoint=[]),
                lambda r: r["compatibility"]["tests"].update(replay=["vizier-magic::tests::undeclared"]),
                lambda r: r["compatibility"].update(strategy="discard-old-games"),
                lambda r: r["assignment"]["path_grant"]["exact"].append("scripts/card-agent-bridge.py")):
            result = copy.deepcopy(self.result())
            change(result)
            with self.subTest(change=change), self.assertRaises(ValueError):
                contract.preflight(result, plan, self.repo)
        forged = copy.deepcopy(plan)
        header, _ = contract.context(forged)
        header["authority"]["max_added_paths"] += 1
        forged["evidence"][0] = evidence("foundation-context", header)
        with self.assertRaisesRegex(ValueError, "authority"):
            contract.parse_job(forged)

    def test_full_preflight_preserves_long_raw_alias_result_and_rejects_invalid_grant(self):
        plan = self.enqueue()
        result = self.result()
        result["assignment"]["contract_spec"] = "x" * 3990
        result["compatibility"]["serialized_boundaries"] = result["compatibility"].pop("boundaries")
        original = store.canonical_json(result)
        self.assertEqual(contract.preflight(result, plan, self.repo), json.loads(original))
        self.assertGreater(len(contract.proposal(plan, result)["contract_spec"]), 4000)
        self.assertEqual(store.canonical_json(result), original)
        result["assignment"]["path_grant"]["exact"].append("scripts/card-agent-bridge.py")
        with self.assertRaises(ValueError):
            contract.preflight(result, plan, self.repo)

    def test_trusted_preflight_cli_reads_stdin_and_checks_assembled_proposal(self):
        from card_agent_supervisor_output import preflight_guidance
        plan = self.enqueue()
        draft = self.result()
        draft["assignment"]["contract_spec"] = "x" * 4000
        job_path = self.root / "job.json"
        job_path.write_text(store.canonical_json(plan))
        command = [sys.executable, str(Path(review.__file__).resolve()), "preflight", str(job_path), "--repo", str(self.repo)]
        before = job_path.read_bytes()
        result = subprocess.run(command, input=json.dumps(draft), text=True, capture_output=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout), {"status": "preflight-passed", "decision": "planned",
                                                    "implementation_authorized": False})
        draft["assignment"]["contract_spec"] += "x"
        result = subprocess.run(command, input=json.dumps(draft), text=True, capture_output=True)
        self.assertEqual(result.returncode, 2)
        self.assertIn("bounded typed contract", result.stderr)
        self.assertEqual(job_path.read_bytes(), before)
        guidance = preflight_guidance(self.root, self.repo)
        self.assertIn(str(Path(review.__file__).resolve()), guidance)
        self.assertNotIn("\nTASK\n", guidance)

    def test_only_completed_investigation_dependencies_are_evidence(self):
        with closing(store.connect(self.db)) as db, db:
            source = copy.deepcopy(self.source)
            source["dependencies"] = [self.second["job_id"]]
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(source), source["job_id"]))
            db.execute("INSERT INTO dependencies VALUES(?,?)", (source["job_id"], self.second["job_id"]))
            db.execute("UPDATE jobs SET status='investigated' WHERE id=?", (self.second["job_id"],))
        with self.assertRaisesRegex(ValueError, "only an investigation"):
            self.enqueue()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET kind='investigation' WHERE id=?", (self.second["job_id"],))
        plan = self.enqueue()
        self.assertEqual(contract.context(plan)[1]["dependencies"][0]["kind"], "investigation")
        self.source = source
        self.retain(plan)
        self.assertEqual(self.collect(plan)["status"], "reassessed")

    def test_frozen_or_closed_boundary_cannot_enqueue_a_fresh_review(self):
        with closing(store.connect(self.db)) as db, db:
            store.record_event(db, "lane", "a", "lane-admission-closed", {"generation": 1, "reason": "cohort exhausted"})
        with self.assertRaisesRegex(ValueError, "open admission"):
            self.enqueue()
        with closing(store.connect(self.db)) as db:
            self.assertFalse(lanes.job_membership(db, self.source["job_id"]))
            self.assertFalse(db.execute("SELECT 1 FROM jobs WHERE kind='supervisor'").fetchone())

    def test_static_lane_and_executor_boundary_cannot_change_during_review(self):
        plan = self.enqueue()
        self.retain(plan)
        with closing(store.connect(self.db)) as db:
            prior = db.execute("SELECT config_json FROM canary_runs WHERE id=?", (self.owner,)).fetchone()[0]
        with closing(store.connect(self.db)) as db, db:
            config = json.loads(prior)
            config["workflow_commit"] = "0" * 40
            db.execute("UPDATE canary_runs SET config_json=?", (store.canonical_json(config),))
        with self.assertRaisesRegex(ValueError, "stale"):
            self.collect(plan)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET config_json=?", (prior,))
            db.execute("UPDATE pipeline_lanes SET source_digests_json=? WHERE id='a'", (store.canonical_json({"FEM": "b" * 64}),))
        with self.assertRaises(ValueError):
            self.collect(plan)

    def test_current_capacity_change_retains_review_without_authorizing_work(self):
        plan = self.enqueue()
        path = self.retain(plan)
        retained = path.read_bytes()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET completed_epochs=target_epochs")
            store.record_event(db, "lane", "a", "lane-admission-closed", {"generation": 1, "reason": "bounded cohort drained"})
        result = self.collect(plan)
        self.assertEqual(result["status"], "reassessed")
        self.assertEqual(result["current"]["remaining_epochs"], 0)
        self.assertEqual(result["current"]["cohort"]["status"], "cohort-exhausted")
        self.assertFalse(result["implementation_authorized"])
        self.assertEqual(path.read_bytes(), retained)

    def test_existing_workset_cannot_become_a_fresh_source_budget(self):
        self.fixture.plan(self.second, "b")
        source = self.foundation(self.second)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='investigated' WHERE kind='supervisor'")
        with self.assertRaisesRegex(ValueError, "existing workset review budget"):
            self.enqueue(source, authority=self.owner, lane_id="b", generation=1)

    def test_parent_horizon_exhaustion_rejects_enqueue_without_consuming_review(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE planner_policy SET epoch_candidate_limit=1,horizon_epochs=1")
            db.execute("UPDATE jobs SET status='queued' WHERE id=?", (self.second["job_id"],))
        with self.assertRaisesRegex(ValueError, "card budget"):
            self.enqueue()
        with closing(store.connect(self.db)) as db:
            self.assertFalse(db.execute("SELECT 1 FROM events WHERE event_type=?", (fresh.ENQUEUED,)).fetchone())

    def test_retained_source_artifact_and_collected_decision_are_immutable(self):
        plan = self.enqueue()
        self.retain(plan)
        original = self.collect(plan)
        changed = self.receipt(plan, self.result("park"))
        self.retain(plan, changed)
        with self.assertRaisesRegex(ValueError, "cannot be replaced"):
            self.collect(plan)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(json.loads(db.execute("SELECT payload_json FROM events WHERE event_type=?", (fresh.COLLECTED,)).fetchone()[0])["receipt_digest"], original["receipt_digest"])
            header, _ = contract.context(plan)
            path = fresh.artifact(db, header["source_digest"])
        path.write_text("{}")
        with self.assertRaises(ValueError):
            self.collect(plan)

    def test_shared_review_capacity_and_one_source_budget(self):
        plan = self.enqueue()
        with self.assertRaisesRegex(ValueError, "pending intake"):
            self.fixture.plan(self.second, "a")
        self.fixture.plan(self.second, "b")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(batch.pending(db), 2)
            self.assertEqual(batch.pending(db, lane_id="a", generation=1), 1)
            self.assertEqual(batch.cohort_pending(db, "a", 1)["id"], plan["job_id"])
        self.retain(plan, self.receipt(plan, self.result("park")))
        self.assertEqual(self.collect(plan)["decision"], "park")
        third = self.foundation(self.fixture.fixture.seed("third", "00000000-0000-4000-8000-000000000003"))
        with closing(store.connect(self.db)) as db, db:
            config = json.loads(db.execute("SELECT config_json FROM canary_runs").fetchone()[0])
            config["workflow_commit"] = fresh.git(self.repo, "rev-parse", "HEAD")
            db.execute("UPDATE canary_runs SET config_json=?", (store.canonical_json(config),))
        next_plan = self.enqueue(third)
        self.assertNotEqual(next_plan["job_id"], plan["job_id"])
        with closing(store.connect(self.db)) as db:
            self.assertEqual(batch.pending(db), 2)
            self.assertEqual(batch.lane_cohort(db, "a", 1)["reserved_cards"], 2)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE lane_jobs SET generation=2 WHERE job_id=?", (self.source["job_id"],))
        with self.assertRaises(ValueError):
            self.enqueue()

    def test_legacy_park_receipt_survives_executor_advance_for_new_source_only(self):
        original_packet = fresh.packet
        def legacy_packet(*args, **kwargs):
            plan = original_packet(*args, **kwargs)
            header, _ = contract.context(plan)
            header["budget"]["reviews_per_lane_generation"] = 1
            plan["evidence"][0] = evidence("foundation-context", header)
            return contract.parse_job(plan)
        with mock.patch.object(fresh, "packet", side_effect=legacy_packet):
            plan = self.enqueue()
        path = self.retain(plan, self.receipt(plan, self.result("park")))
        outcome = self.collect(plan)
        retained = path.read_bytes()
        fresh.git(self.repo, "commit", "--allow-empty", "-m", "Advance the test executor")
        workflow = fresh.git(self.repo, "rev-parse", "HEAD")
        with closing(store.connect(self.db)) as db, db:
            config = json.loads(db.execute("SELECT config_json FROM canary_runs").fetchone()[0])
            config["workflow_commit"] = workflow
            db.execute("UPDATE canary_runs SET config_json=?", (store.canonical_json(config),))
        second = self.enqueue(self.foundation(self.second))
        self.assertEqual(contract.context(second)[0]["budget"]["reviews_per_lane_generation"], 12)
        self.assertEqual(path.read_bytes(), retained)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (plan["job_id"],)).fetchone()[0]), plan)
            collected = json.loads(db.execute("SELECT payload_json FROM events WHERE entity_id=? AND event_type=?",
                (plan["job_id"], fresh.COLLECTED)).fetchone()[0])
            self.assertEqual(collected["receipt_digest"], outcome["receipt_digest"])
            self.assertEqual(len(fresh.records(db)), 2)
        with self.assertRaises(ValueError):
            self.enqueue()  # The old source does not receive a second job on the new executor.

    def test_only_exact_collected_parks_or_refusals_open_serial_foundation_intake(self):
        plan = self.enqueue()
        second = self.foundation(self.second)
        for decision in ("planned", "park", "refused"):
            self.retain(plan, self.receipt(plan, self.result(decision)))
            with self.subTest(uncollected=decision), self.assertRaisesRegex(ValueError, "terminal park"):
                self.enqueue(second)
        self.assertEqual(self.collect(plan)["decision"], "refused")
        with closing(store.connect(self.db)) as db:
            db.execute("BEGIN")
            store.record_event(db, "job", plan["job_id"], fresh.BLOCKED, {"reason": "retained failure"})
            with self.assertRaisesRegex(ValueError, "terminal park"):
                fresh.require_new_decision(db, "a", 1, self.owner, self.repo)
            db.rollback()
        self.assertNotEqual(self.enqueue(second)["job_id"], plan["job_id"])

    def test_prior_decision_change_fences_second_enqueue_before_writer_commit(self):
        plan = self.enqueue()
        self.retain(plan, self.receipt(plan, self.result("park")))
        self.collect(plan)
        second = self.foundation(self.second)
        original = intake.transaction
        from contextlib import contextmanager
        @contextmanager
        def changed(database):
            with closing(store.connect(database)) as db, db:
                store.record_event(db, "job", plan["job_id"], fresh.BLOCKED, {"reason": "concurrent exact decision change"})
            with original(database) as db:
                yield db
        with mock.patch.object(intake, "transaction", side_effect=changed), self.assertRaisesRegex(ValueError, "boundary changed"):
            self.enqueue(second)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(len(fresh.records(db)), 1)
            self.assertIsNone(lanes.job_membership(db, second["job_id"]))

    def test_claim_requires_dispatcher_and_never_retries_a_spent_review(self):
        plan = self.enqueue()
        with closing(store.connect(self.db)) as db, mock.patch.object(claims, "ROOT", self.repo):
            row = db.execute("SELECT * FROM jobs WHERE id=?", (plan["job_id"],)).fetchone()
            self.assertFalse(claims.ready(db, row, self.owner))
        self.open_dispatch()
        with closing(store.connect(self.db)) as db, db, mock.patch.object(claims, "ROOT", self.repo):
            row = db.execute("SELECT * FROM jobs WHERE id=?", (plan["job_id"],)).fetchone()
            self.assertTrue(claims.ready(db, row, self.owner))
            db.execute("INSERT INTO attempts(id,job_id,attempt_number,worker,kind,stage,base_commit,state_json,started_at,updated_at) "
                "VALUES('spent',?,1,'reviewer','supervisor','failed',?,'{}',?,?)",
                (plan["job_id"], self.base, store.now(), store.now()))
            self.assertFalse(claims.ready(db, row, self.owner))

    def test_new_source_alias_cannot_review_an_attempted_oracle_again(self):
        plan = self.enqueue()
        self.retain(plan, self.receipt(plan, self.result("park")))
        self.collect(plan)
        alias = self.foundation(self.second)
        alias["cards"][0]["oracle_id"] = self.source["cards"][0]["oracle_id"]
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(alias), alias["job_id"]))
            db.execute("UPDATE job_cards SET oracle_id=? WHERE job_id=?", (alias["cards"][0]["oracle_id"], alias["job_id"]))
            before = fresh.source_snapshot(db, self.source["job_id"], self.base, self.repo)
            self.assertIn(alias["cards"][0]["oracle_id"], fresh.attempted_cards(db, "a", 1))
        # The existing immutable membership guard can reject the alias before
        # packet preparation reaches the cohort's attempted-card check.
        with self.assertRaisesRegex(ValueError, "card already belongs|attempted cohort card"):
            self.enqueue(alias)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(fresh.source_snapshot(db, self.source["job_id"], self.base, self.repo), before)
            self.assertEqual(len(fresh.records(db)), 1)
            self.assertIsNone(lanes.job_membership(db, alias["job_id"]))


if __name__ == "__main__":
    unittest.main()
