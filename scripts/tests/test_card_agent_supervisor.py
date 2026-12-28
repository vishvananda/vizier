import base64
from contextlib import closing
import copy
import hashlib
import json
from pathlib import Path
import subprocess
import unittest
from unittest import mock

import test_card_agent_epoch_repair as repair_tests
from test_card_agent_astra import bridge, review
from test_card_agent_epoch_build import output
import card_agent_supervisor as supervisor
import card_agent_supervisor_contract as contract
import card_agent_epoch_repair as repair
import card_agent_store as store
from card_agent_review import digest, gate
from card_agent_profiles import invocation, lane_receipt


class SupervisorTests(unittest.TestCase):
    setUp = repair_tests.EpochRepairTests.setUp
    build_once = repair_tests.EpochRepairTests.build_once
    validated_replacement = repair_tests.EpochRepairTests.validated_replacement

    def proposal(self):
        plan = supervisor.enqueue(self.db, self.epoch)
        source = contract.context(plan)[1][0]
        result = {"decision": "repair", "summary": "Repair the shared owner with a copied-ability witness.",
                  "replacements": [{"candidate_id": self.candidate, "assignment": {
                      key: copy.deepcopy(source["job"][key]) for key in contract.ASSIGNMENT_FIELDS}}]}
        return plan, result

    def finish(self, plan, result):
        store.set_leasing_paused(self.db, False, "execute supervisor")
        envelope = bridge.dispatch(self.db, self.root / "artifacts", {"operation": "claim", "worker": "local-astra"})
        self.assertEqual(envelope["job"]["job_id"], plan["job_id"])
        lease = dict(job_id=plan["job_id"], worker="local-astra", attempt_id=envelope["attempt_id"])
        receipt = {
            "policy": contract.POLICY, "job_digest": digest(plan), "commit": plan["base_ref"],
            "tree": output(("git", "rev-parse", f"{plan['base_ref']}^{{tree}}"), self.repo),
            "execution": lane_receipt(plan["execution_profile"]),
            "wall_seconds": 1, "result": result,
        }
        data = json.dumps(receipt).encode()
        bridge.dispatch(self.db, self.root / "artifacts", {"operation": "put", **lease, "name": "review.json",
                        "data": base64.b64encode(data).decode(), "sha256": hashlib.sha256(data).hexdigest()})
        state = json.dumps({**invocation(plan["execution_profile"]), "stage": "editing"}).encode()
        bridge.dispatch(self.db, self.root / "artifacts", {"operation": "put", **lease, "name": "state.json",
                        "data": base64.b64encode(state).decode(), "sha256": hashlib.sha256(state).hexdigest()})
        bridge.dispatch(self.db, self.root / "artifacts", {"operation": "finish", **lease})
        store.set_leasing_paused(self.db, True, "admit proposal")
        return receipt

    def test_planning_is_deduplicated_and_does_not_transfer_claims(self):
        plan, result = self.proposal()
        self.assertEqual(supervisor.enqueue(self.db, self.epoch), plan)
        self.finish(plan, result)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE kind='supervisor'").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM candidates").fetchone()[0], 1)
            self.assertIsNone(repair.pending(db, self.epoch))
            self.assertTrue(db.execute("SELECT 1 FROM claims WHERE job_id=?", (self.original["job_id"],)).fetchone())

    def test_proposal_cannot_approve_or_edit_identity_or_weaken_evidence(self):
        plan, result = self.proposal()
        for mutate in (
            lambda r: r.update(decision="approve"),
            lambda r: r["replacements"][0]["assignment"].update(base_ref="0" * 40),
            lambda r: r["replacements"][0]["assignment"].update(cards=[]),
            lambda r: r["replacements"][0]["assignment"]["evidence"].update(set_cases=[]),
            lambda r: r["replacements"][0]["assignment"]["path_grant"].update(required=[]),
            lambda r: r["replacements"][0]["assignment"]["claims"].update(serialized_boundaries=["public-protocol"]),
        ):
            bad = copy.deepcopy(result)
            mutate(bad)
            with self.assertRaises(ValueError):
                contract.parse_result(bad, plan)
        receipt = self.finish(plan, result)
        with self.assertRaises(ValueError):
            gate(plan, receipt, plan["base_ref"], receipt["tree"])

    def test_automatic_admission_keeps_exact_manifest_and_independent_validation(self):
        plan, result = self.proposal()
        self.finish(plan, result)
        # The fixture uses cards/knights.txt; production policy excludes that
        # synthetic root. Test the authority wiring independently of path rules.
        with mock.patch.object(contract, "allowed_path", return_value=True):
            admitted = supervisor.supervise(self.db, self.epoch, self.root / "plans", self.repo, timeout=0)
            self.assertEqual(admitted["status"], "admitted")
            again = supervisor.supervise(self.db, self.epoch, self.root / "plans", self.repo, timeout=0)
            self.assertEqual(again["status"], "already-admitted")
        with closing(store.connect(self.db)) as db:
            payload = json.loads(repair.pending(db, self.epoch)["payload_json"])
            self.assertEqual(payload["supervisor"]["job_id"], plan["job_id"])
            path = repair.artifact(db, payload["manifest_digest"])
            self.manifest = repair.read_manifest(path)
        self.assertEqual(repair.complete(self.db, self.epoch)["status"], "waiting")
        self.validated_replacement()
        self.assertEqual(repair.complete(self.db, self.epoch)["status"], "applied")

    def test_refreshed_candidate_repair_uses_epoch_base_without_rewriting_intake(self):
        # Model the retained state after a deterministic refresh: the verified
        # candidate follows the accepted delivery, while its original intake
        # and wave still name the earlier base.
        old_base = "1" * 40
        with closing(store.connect(self.db)) as db, db:
            source = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (self.original["job_id"],)).fetchone()[0])
            source["base_ref"] = old_base
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (json.dumps(source), source["job_id"]))
            db.execute("UPDATE waves SET base_commit=?", (old_base,))
        plan, result = self.proposal()
        self.finish(plan, result)
        with closing(store.connect(self.db)) as db, mock.patch.object(contract, "allowed_path", return_value=True):
            manifest, _ = supervisor.authorized_manifest(db, plan["job_id"], self.repo)
        self.assertEqual(manifest["replacements"][0]["job"]["base_ref"], self.base)
        self.assertEqual(contract.context(plan)[1][0]["job"]["base_ref"], old_base)
        with mock.patch.object(contract, "allowed_path", return_value=True), self.assertRaisesRegex(ValueError, "accepted green delivery"):
            supervisor.supervise(self.db, self.epoch, self.root / "plans", self.repo, timeout=0)
        with closing(store.connect(self.db)) as db, db:
            # A frozen candidate's base alone cannot mint a new green wave.
            self.assertEqual(db.execute("SELECT COUNT(*) FROM waves").fetchone()[0], 1)
            db.execute("INSERT INTO epochs(id,epoch_number,status,base_commit,delivery_commit,source_digests_json,workflow_versions_json,created_at,updated_at) "
                       "VALUES('previous',0,'completed',?,?,'{}','{}','2000','2000')", (old_base, self.base))
            db.execute("INSERT INTO epoch_builds(id,epoch_id,build_number,status,executor,branch,worktree,frozen_base,delivery_commit,started_at,updated_at) "
                       "VALUES('previous:build','previous',1,'accepted','test','previous','unused',?,?,'2000','2000')", (old_base, self.base))
        # Keep the formerly derived manifest intact; corrected binding gets a
        # content-addressed file, not an overwrite or another supervisor run.
        legacy = self.root / "plans" / f"{plan['job_id']}.json"
        legacy.write_text("retained prior binding")
        with mock.patch.object(contract, "allowed_path", return_value=True):
            admitted = supervisor.supervise(self.db, self.epoch, self.root / "plans", self.repo, timeout=0)
        self.assertEqual(admitted["status"], "admitted")
        self.assertEqual(legacy.read_text(), "retained prior binding")
        with closing(store.connect(self.db)) as db:
            replacement = db.execute("SELECT j.job_json,w.base_commit FROM jobs j JOIN waves w ON j.wave_id=w.id WHERE j.id=?", (admitted["jobs"][0],)).fetchone()
            self.assertEqual(replacement["base_commit"], self.base)
            self.assertEqual(json.loads(replacement["job_json"])["base_ref"], self.base)
            self.assertEqual(json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (source["job_id"],)).fetchone()[0]), source)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE kind='supervisor'").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE kind='supervisor'").fetchone()[0], 1)

    def test_policy_and_review_changes_cannot_relaunch_a_planner(self):
        plan, result = self.proposal()
        self.finish(plan, result)
        with mock.patch.dict(contract.AUTHORITY, max_added_paths=13):
            with self.assertRaisesRegex(ValueError, "budget cannot reset"):
                supervisor.enqueue(self.db, self.epoch)
        with closing(store.connect(self.db)) as db, db:
            row = db.execute("SELECT result_json FROM jobs WHERE id=?", (plan["failure_fingerprint"],)).fetchone()
            receipt = json.loads(row[0])
            receipt["result"]["summary"] = "Changed findings"
            db.execute("UPDATE jobs SET result_json=? WHERE id=?", (json.dumps(receipt), plan["failure_fingerprint"]))
        with closing(store.connect(self.db)) as db, self.assertRaisesRegex(ValueError, "stale"):
            supervisor.authorized_manifest(db, plan["job_id"], self.repo)

    def test_supervised_repair_receives_one_review_beyond_legacy_cap(self):
        plan, result = self.proposal()
        self.finish(plan, result)
        with closing(store.connect(self.db)) as db, db:
            original = db.execute("SELECT * FROM jobs WHERE id=?", (plan["failure_fingerprint"],)).fetchone()
            prior = json.loads(original["job_json"])
            prior["job_id"] = "earlier-supervised-review"
            db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                       "VALUES(?,?,'semantic-review','D',5,'failed',?,'2000','2000')",
                       (prior["job_id"], original["wave_id"], json.dumps(prior)))
        with mock.patch.object(contract, "allowed_path", return_value=True):
            supervisor.supervise(self.db, self.epoch, self.root / "plans", self.repo, timeout=0)
        with closing(store.connect(self.db)) as db:
            payload = json.loads(repair.pending(db, self.epoch)["payload_json"])
            self.manifest = repair.read_manifest(repair.artifact(db, payload["manifest_digest"]))
        self.validated_replacement()
        repair.complete(self.db, self.epoch)
        require = repair_tests.semantic.require_review
        # Simulate the prior executor retaining a repaired boundary, then
        # refusing to enqueue its review at the obsolete two-review limit.
        with mock.patch.object(repair_tests.builder, "materialize_snapshots"), mock.patch.object(
            repair_tests.semantic, "enqueue", side_effect=ValueError("lineage review budget exhausted; integration owner must decide"),
        ):
            stopped = self.build_once("legacy-cap")
        import card_agent_supervised_review as supervised_review
        with closing(store.connect(self.db)) as db:
            self.assertTrue(supervised_review.resumable_enqueue(db, self.epoch, stopped["build_id"]))
            with mock.patch.dict(contract.AUTHORITY, max_epoch_reviews=2):
                self.assertFalse(supervised_review.resumable_enqueue(db, self.epoch, stopped["build_id"]))
        with mock.patch.object(repair_tests.builder, "materialize_snapshots"), mock.patch.object(
            repair_tests.semantic, "require_review", side_effect=lambda *args: require(*args, timeout=0),
        ):
            built = self.build_once("supervised")
        self.assertEqual(built["status"], "waiting-review", built.get("reason"))
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE kind='semantic-review'").fetchone()[0], 3)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='review-supervisor-authorized'").fetchone()[0], 1)
            latest = json.loads(db.execute("SELECT job_json FROM jobs WHERE kind='semantic-review' "
                                           "ORDER BY created_at DESC LIMIT 1").fetchone()[0])
            ids = sorted(r[0] for r in db.execute("SELECT id FROM jobs WHERE kind='semantic-review'"))
            self.assertIsNone(supervised_review.authorization(db, latest, ids))

    def test_non_review_failure_does_not_reuse_old_rejection(self):
        import card_agent_epoch_checkpoint as checkpoint
        with closing(store.connect(self.db)) as db, db:
            row = repair.event(db, self.epoch, "review-boundary-retained")
            content = json.loads(checkpoint.artifact(db, json.loads(row["payload_json"])["digest"]).read_text())
            content["target"] = "f" * 40
            path = self.root / "new-boundary.json"
            path.write_text(json.dumps(content))
            value = store.register_artifact(db, path, "application/json")
            store.record_event(db, "epoch", self.epoch, "review-boundary-retained", {"digest": value})
            workflows = json.loads(db.execute("SELECT workflow_versions_json FROM epochs WHERE id=?", (self.epoch,)).fetchone()[0])
        with mock.patch.object(supervisor, "supervise") as launch:
            self.assertFalse(supervisor.resume_failed(self.db, self.base, workflows, self.root, self.repo, lambda: None))
            launch.assert_not_called()

    def test_epoch_review_cap_does_not_reset_for_supervision(self):
        plan, _ = self.proposal()
        with closing(store.connect(self.db)) as db, db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (plan["failure_fingerprint"],)).fetchone()
            for index in range(contract.AUTHORITY["max_epoch_reviews"]):
                job = json.loads(row["job_json"])
                job["job_id"] = f"extra-review-{index}"
                db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                           "VALUES(?,?,'semantic-review','D',5,'failed',?,?,?)",
                           (job["job_id"], row["wave_id"], json.dumps(job), store.now(), store.now()))
        with self.assertRaisesRegex(ValueError, "automatic semantic repair budget"):
            supervisor.enqueue(self.db, self.epoch)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE kind='supervisor'").fetchone()[0], 1)

    def test_refusal_and_deferral_are_terminal_without_spending_again(self):
        plan, _ = self.proposal()
        self.finish(plan, {"decision": "defer", "summary": "Shared owners require a consolidated packet.", "replacements": []})
        for _ in range(2):
            with self.assertRaisesRegex(ValueError, "defer.*Shared owners"):
                supervisor.supervise(self.db, self.epoch, self.root / "plans", self.repo, timeout=0)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE kind='supervisor'").fetchone()[0], 1)
            self.assertIsNone(repair.pending(db, self.epoch))

    def test_attributable_candidate_is_quarantined_and_survivor_can_rebuild(self):
        from test_card_agent_epoch_build import job, seed_candidate, ORACLES
        import card_agent_epoch_checkpoint as checkpoints
        import card_agent_epoch_quarantine as quarantine

        # Rebuild the fixture with both candidates present at the immutable
        # semantic-review boundary.
        self.root = self.root / "two-candidate"
        self.root.mkdir()
        self.repo, self.base = repair_tests.create_repo(self.root / "repo")
        self.db = self.root / "queue.sqlite"
        self.original = job("FEM", "knights", ORACLES[0], "cards/knights.txt")
        self.candidate = seed_candidate(self.db, self.root, self.repo, self.base, self.original)
        survivor_job = job("DRK", "survivor", ORACLES[1], "cards/survivor.txt")
        survivor = seed_candidate(self.db, self.root, self.repo, self.base, survivor_job)
        self.epoch = repair_tests.epoch.freeze_epoch(
            self.db, self.base, {"prompt": "test"}, self.root / "epoch.json",
            candidate_ids=[self.candidate, survivor], max_cards=2,
        )["epoch_id"]
        require = repair_tests.semantic.require_review
        with mock.patch.object(repair_tests.builder, "materialize_snapshots"), mock.patch.object(
            repair_tests.semantic, "require_review", side_effect=lambda *args: require(*args, timeout=0),
        ):
            self.build = self.build_once("initial")
        with closing(store.connect(self.db)) as db, db:
            row = db.execute("SELECT * FROM jobs WHERE kind='semantic-review'").fetchone()
            review_job = json.loads(row["job_json"])
            receipt = {
                "policy": repair_tests.POLICY, "job_digest": digest(review_job),
                "commit": review_job["base_ref"],
                "tree": repair_tests.output(("git", "rev-parse", f"{review_job['base_ref']}^{{tree}}"), self.repo),
                "execution": lane_receipt("astra-review"),
                "result": {"decision": "repair", "summary": "Candidate-local counterexample.",
                           "findings": [{"severity": "blocking", "owner": "cards/knights.txt",
                                         "counterexample": "Copied ability is ignored.",
                                         "repair": "Use the existing owner."}],
                           "evidence": [entry["label"] for entry in review_job["evidence"]]},
            }
            db.execute("UPDATE jobs SET status='needs_review',result_json=? WHERE id=?",
                       (json.dumps(receipt), row["id"]))
            db.execute("UPDATE epoch_builds SET status='failed' WHERE id=?", (self.build["build_id"],))
        store.set_leasing_paused(self.db, True, "review failed")
        plan = supervisor.enqueue(self.db, self.epoch)
        header, _ = contract.context(plan)
        finding = next(value for value in header["findings"]["findings"] if value["severity"] == "blocking")
        result = {
            "decision": "quarantine",
            "summary": "The selected card needs an owner redesign; keep the independent card moving.",
            "replacements": [],
            "quarantines": [{"candidate_id": self.candidate, "finding_digests": [digest(finding)]}],
        }
        self.finish(plan, result)
        outcome = supervisor.supervise(self.db, self.epoch, self.root / "plans", self.repo, timeout=0)
        self.assertEqual(outcome["status"], "quarantined")
        with closing(store.connect(self.db)) as db:
            rows = db.execute("SELECT candidate_id,disposition FROM epoch_candidates "
                              "WHERE epoch_id=? ORDER BY position", (self.epoch,)).fetchall()
            self.assertEqual({row[0]: row[1] for row in rows},
                             {self.candidate: "quarantined", survivor: "selected"})
            self.assertEqual(db.execute("SELECT status FROM candidate_quarantine").fetchone()[0], "parked")
            self.assertEqual(db.execute("SELECT status FROM candidates WHERE id=?", (self.candidate,)).fetchone()[0],
                             "needs_review")
            self.assertTrue(quarantine.can_resume(db, self.epoch, self.build["build_id"]))
        contexts, frozen = repair_tests.builder.epoch_context(self.db, self.epoch)
        self.assertEqual([value["candidate"]["id"] for value in contexts], [survivor])
        self.assertIsNone(checkpoints.restore(self.db, frozen, contexts, self.repo))
        self.assertFalse(supervisor.resume_failed(
            self.db, self.base, {"prompt": "test"}, self.root / "plans", self.repo, mock.Mock()
        ))

    def test_quarantine_rejects_shared_or_dependent_attribution(self):
        plan, _ = self.proposal()
        header, _ = contract.context(plan)
        finding = next(value for value in header["findings"]["findings"] if value["severity"] == "blocking")
        invalid = {"decision": "quarantine", "summary": "Cannot isolate it.", "replacements": [],
                   "quarantines": [{"candidate_id": self.candidate,
                                     "finding_digests": ["0" * 64]}]}
        with self.assertRaisesRegex(ValueError, "uniquely attributable"):
            contract.parse_result(invalid, plan)
        invalid["quarantines"][0]["finding_digests"] = [digest(finding)]
        contract.parse_result(invalid, plan)
        self.finish(plan, invalid)
        with self.assertRaisesRegex(ValueError, "at least one unaffected survivor"):
            supervisor.supervise(self.db, self.epoch, self.root / "plans", self.repo, timeout=0)

    def test_corrupt_or_wrong_lane_receipt_never_grants_files(self):
        plan, result = self.proposal()
        receipt = self.finish(plan, result)
        with closing(store.connect(self.db)) as db, db:
            receipt["execution"]["profile"] = "luna-edit"
            db.execute("UPDATE jobs SET result_json=? WHERE id=?", (json.dumps(receipt), plan["job_id"]))
            with self.assertRaisesRegex(ValueError, "task/tree/lane contract"):
                supervisor.authorized_manifest(db, plan["job_id"], self.repo)
            receipt["execution"] = lane_receipt(plan["execution_profile"])
            receipt["result"]["summary"] = "Receipt no longer matches artifact"
            db.execute("UPDATE jobs SET result_json=? WHERE id=?", (json.dumps(receipt), plan["job_id"]))
            with self.assertRaisesRegex(ValueError, "artifact.*corrupt"):
                supervisor.authorized_manifest(db, plan["job_id"], self.repo)

    def test_owner_conflict_and_manifest_tampering_are_atomic(self):
        plan, result = self.proposal()
        self.finish(plan, result)
        with mock.patch.object(contract, "allowed_path", return_value=True):
            with closing(store.connect(self.db)) as db:
                manifest, _ = supervisor.authorized_manifest(db, plan["job_id"], self.repo)
            manifest["reason"] = "tampered"
            path = self.root / "tampered.json"
            path.write_text(json.dumps(manifest))
            with self.assertRaisesRegex(ValueError, "differs"):
                repair.admit(self.db, path, supervisor_job_id=plan["job_id"], repo=self.repo)
            with closing(store.connect(self.db)) as db, db:
                db.execute("INSERT INTO owner_reservations VALUES(?,?,?,?,?,?)", (
                    "path:cards/knights.txt", "another-worker", "reserved", 1, store.now(), store.now()))
            with self.assertRaisesRegex(ValueError, "existing ownership"):
                supervisor.supervise(self.db, self.epoch, self.root / "plans", self.repo, timeout=0)
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(repair.pending(db, self.epoch))
            self.assertEqual(db.execute("SELECT status FROM candidates WHERE id=?", (self.candidate,)).fetchone()[0], "verified")

    def test_running_canary_can_admit_only_its_verified_supervisor(self):
        from test_card_agent_canary import seed_frozen_review
        plan, result = self.proposal()
        self.finish(plan, result)
        seed_frozen_review(self.db, self.root, self.base)
        with closing(store.connect(self.db)) as db, db:
            store.acquire_lease_authority(db, "canary-supervisor")
            db.execute("INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,config_json,started_at,updated_at) "
                       "VALUES('canary-supervisor','running','arn-atq-review',?,?,2,'{}',?,?)",
                       (self.base, self.base, store.now(), store.now()))
            db.execute("UPDATE queue_control SET leasing_paused=0")
        with mock.patch.object(contract, "allowed_path", return_value=True):
            for authority in (None, "wrong-canary"):
                with self.assertRaisesRegex(ValueError, "another lease authority"):
                    supervisor.supervise(self.db, self.epoch, self.root / "plans", self.repo, authority=authority, timeout=0)
            self.assertEqual(supervisor.supervise(self.db, self.epoch, self.root / "plans", self.repo,
                                                 authority="canary-supervisor", timeout=0)["status"], "admitted")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT lease_authority FROM queue_control").fetchone()[0], "canary-supervisor")
            self.assertFalse(store.leasing_paused(db))

    def test_resume_invokes_plan_then_existing_validation_without_replanning(self):
        plan, result = self.proposal()
        self.finish(plan, result)
        original_supervise = supervisor.supervise
        def admitted(*args, **kwargs):
            outcome = original_supervise(*args, **kwargs)
            with closing(store.connect(self.db)) as db, db:
                payload = json.loads(repair.pending(db, self.epoch)["payload_json"])
                self.manifest = repair.read_manifest(repair.artifact(db, payload["manifest_digest"]))
                db.execute("UPDATE jobs SET status='candidate-unverified' WHERE id=?", (outcome["jobs"][0],))
            return outcome
        validate = mock.Mock(side_effect=self.validated_replacement)
        with mock.patch.object(contract, "allowed_path", return_value=True), mock.patch.object(supervisor, "supervise", side_effect=admitted):
            self.assertTrue(supervisor.resume_failed(self.db, self.base, {"prompt": "test"}, self.root / "plans", self.repo, validate))
            self.assertFalse(supervisor.resume_failed(self.db, self.base, {"prompt": "test"}, self.root / "plans", self.repo, validate))
        validate.assert_called_once()

    def test_dashboard_attributes_planning_cost_without_recounting_cards(self):
        from card_agent_dashboard_read import read
        from card_agent_dashboard import summarize
        plan, result = self.proposal()
        self.finish(plan, result)
        rows = read(self.db)["tables"]["jobs"]
        planning = next(r for r in rows if r["id"] == plan["job_id"])
        self.assertEqual(planning["cost_candidate_ids"], [self.candidate])
        self.assertEqual(planning["cards"], [])
        self.assertEqual(len(summarize(read(self.db))["cards"]), 1)

    def test_readonly_executor_runs_the_supervisor_contract_and_cleans_its_tree(self):
        plan, result = self.proposal()
        scripts = self.repo / "scripts"
        scripts.mkdir(exist_ok=True)
        (scripts / "card-agent-astra-supervisor-prompt-v1.txt").write_text("Plan a bounded repair.")
        fake = self.root / "fake-supervisor"
        fake.write_text("#!/usr/bin/env python3\nimport sys\nfrom pathlib import Path\nPath(sys.argv[2]).write_text("
                        + repr(json.dumps(result)) + ")\n")
        fake.chmod(0o700)
        with mock.patch.object(review, "ROOT", self.repo), mock.patch.object(
            review, "git", side_effect=lambda checkout, *args, **_: subprocess.check_output(
                ["git", *args], cwd=checkout, text=True).strip(),
        ):
            receipt = review.run(plan, self.root / "supervisor-attempt", agent=fake)
        self.assertEqual(receipt["policy"], contract.POLICY)
        self.assertEqual(receipt["execution"]["profile"], "astra-supervise")
        self.assertEqual(receipt["result"], result)
        self.assertTrue((self.root / "supervisor-attempt/review.json").is_file())
        self.assertFalse((self.root / "supervisor-attempt/source").exists())

    def test_path_budget_and_runtime_evidence_are_deterministic(self):
        plan, result = self.proposal()
        assignment = result["replacements"][0]["assignment"]
        assignment["path_grant"]["exact"].append("crates/vizier-magic/src/game/triggers_state.rs")
        with mock.patch.object(contract, "allowed_path", return_value=True):
            with self.assertRaisesRegex(ValueError, "typed-foundation evidence"):
                contract.manifest(plan, result, self.repo)
            assignment["path_grant"]["exact"] = ["cards/knights.txt"] + [
                f"compliance/cases/foundation/05-effects/extra-{i}.check" for i in range(13)]
            with self.assertRaisesRegex(ValueError, "path budget"):
                contract.manifest(plan, result, self.repo)


class SupervisorPolicyTests(unittest.TestCase):
    def test_positive_path_policy_excludes_other_cards_protocols_and_workflow(self):
        original = {"path_grant": {"exact": ["compliance/cases/sets/FEM/knights.mtg", "scripts/policy.py"]}}
        for path in ("scripts/policy.py", "AGENTS.md", "crates/vizier-magic-state/src/state/entity.rs",
                     "crates/vizier-content-magic/src/model.rs", "crates/vizier-wire/src/protocol.rs",
                     "crates/vizier-magic/src/game/hash_tests.rs", "compliance/cases/sets/FEM/another.mtg"):
            self.assertFalse(contract.allowed_path(path, original, Path("."), "a" * 40), path)
        for path in ("compliance/cases/sets/FEM/knights.mtg", "compliance/cases/foundation/05-effects/copy.check",
                     "crates/vizier-magic/src/game/trigger_tests.rs"):
            self.assertTrue(contract.allowed_path(path, original, Path("."), "a" * 40), path)
        with mock.patch("card_agent_semantic_gate.git", return_value="120000 blob abc\tcrates/vizier-magic/src/game/triggers.rs"):
            self.assertFalse(contract.allowed_path("crates/vizier-magic/src/game/triggers.rs", original, Path("."), "a" * 40))
        routed = "crates/vizier-magic-state/src/state/characteristics.rs"
        with mock.patch("card_agent_semantic_gate.git", return_value=f"100644 blob abc\t{routed}"):
            self.assertFalse(contract.allowed_path(routed, original, Path("."), "a" * 40))
            self.assertTrue(contract.allowed_path(routed, original, Path("."), "a" * 40, {routed}))

    def test_build_loop_preserves_each_report_and_stops_after_one_repair(self):
        first, second = {"status": "failed"}, {"status": "ready"}
        build, recover = mock.Mock(side_effect=[first, second]), mock.Mock(return_value=True)
        self.assertIs(supervisor.build_with_repairs(build, recover), second)
        self.assertEqual(build.call_args_list, [mock.call(0), mock.call(1)])
        recover.assert_called_once()
        build, recover = mock.Mock(return_value={"status": "waiting-review"}), mock.Mock()
        supervisor.build_with_repairs(build, recover)
        recover.assert_not_called()

    def test_build_loop_can_apply_several_bounded_semantic_repairs(self):
        failed, ready = {"status": "failed"}, {"status": "ready"}
        build = mock.Mock(side_effect=[failed, failed, ready])
        recover = mock.Mock(side_effect=[True, True])
        self.assertIs(supervisor.build_with_repairs(build, recover), ready)
        self.assertEqual(build.call_args_list, [mock.call(0), mock.call(1), mock.call(2)])

    def test_profile_and_prompt_are_separate_from_approval(self):
        from card_agent_profiles import resolve
        profile = resolve("astra-supervise")
        self.assertEqual((profile.model, profile.reasoning_effort, profile.placement), ("gpt-6-astra", "low", "local"))
        self.assertEqual(review.contract_for({"job_kind": "supervisor"}), contract)
        prompt = (Path(__file__).resolve().parents[1] / profile.prompt).read_text()
        self.assertLess(len(prompt.split()), 330)


if __name__ == "__main__":
    unittest.main()
