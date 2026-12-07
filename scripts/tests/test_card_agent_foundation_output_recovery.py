"""Retained model output crosses only its exact reviewed executor upgrade."""

import base64
from contextlib import closing
import copy
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import unittest
from unittest import mock

import card_agent_foundation_admission as admission
import card_agent_foundation_intake as fresh
import card_agent_foundation_output_recovery as recovery
import card_agent_lane_activation as activation
import card_agent_lane_adoption as adoption
import card_agent_lane_upgrade as upgrade
import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_workset_claim as claims
from card_agent_review import digest
from test_card_agent_astra import bridge
from test_card_agent_staging import coordinator
import test_card_agent_foundation_intake as fixtures


class FoundationOutputRecoveryTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.FoundationIntakeTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        for key in ("db", "repo", "root", "base", "owner", "source", "scope", "second"):
            setattr(self, key, getattr(self.fixture, key))
        self.repo = self.repo.resolve()
        packet = fresh.packet
        def historical_packet(*args, **kwargs):
            return {**packet(*args, **kwargs), "execution_profile": "astra-supervise"}
        with mock.patch.object(fresh, "packet", side_effect=historical_packet):
            self.packet = self.fixture.enqueue()
        self.original = self.fixture.result()
        self.original["assignment"]["contract_spec"] = "x" * 3990
        self.original["compatibility"]["serialized_boundaries"] = self.original["compatibility"].pop("boundaries")
        self.fixture.open_dispatch()
        with mock.patch.object(claims, "ROOT", self.repo):
            job = coordinator.claim_job(
                self.db, "retained-astra", None, 3600, authority=self.owner,
                execution_profile="astra-supervise", job_ids=[self.packet["job_id"]])
        self.assertIsNotNone(job)
        self.attempt = self.packet["job_id"] + "-retained-fixture"
        store.start_attempt(
            self.db, self.packet["job_id"], "retained-astra", self.attempt,
            kind="supervisor", base_commit=self.base)
        self.lease = {"job_id": self.packet["job_id"], "worker": "retained-astra",
                      "attempt_id": self.attempt, "authority": self.owner}
        self.state = {"stage": "editing", "model": "gpt-6-astra", "reasoning_effort": "xhigh", "placement": "local",
            "profile": "astra-supervise", "host": "test-mac", "timeout_seconds": 900,
            "usage": {"thread_id": "01234567-1234-1234-1234-123456789abc"}}
        self.artifacts = (self.root / "uploads").resolve()
        bridge.dispatch(self.db, self.artifacts, {"operation": "heartbeat", **self.lease, "state": self.state})
        correction = {"contract": "card-intake-plan-correction-v1", "error": "implementation job needs a bounded typed contract",
            "thread_id": self.state["usage"]["thread_id"], "original_timeout_seconds": 900,
            "remaining_seconds": 34.695, "correction_timeout_seconds": 34.695}
        self.data = {"result.json": json.dumps(self.original).encode(), "state.json": json.dumps(self.state).encode(),
            "executor.log": self.transcript().encode(), "result-correction.json": json.dumps(correction).encode()}
        self.hashes = {name: hashlib.sha256(data).hexdigest() for name, data in self.data.items()}
        for name, data in self.data.items():
            if name == "result-correction.json":
                # Maintenance copies this extra retained diagnostic with an
                # independently checked hash; the live bridge allowlist stays.
                (self.artifacts / self.attempt / name).write_bytes(data)
                continue
            bridge.dispatch(self.db, self.artifacts, {"operation": "put", **self.lease, "name": name,
                "data": base64.b64encode(data).decode(), "sha256": self.hashes[name]})
        self.reason = "executor exited 2; retained /Users/test/attempts/" + self.attempt
        bridge.dispatch(self.db, self.artifacts, {"operation": "fail", **self.lease, "reason": self.reason})
        for module in (activation, upgrade, recovery):
            self.enterContext(mock.patch.object(module, "ROOT", self.repo))
        self.install_upgrade()

    def transcript(self):
        from card_agent_review_evidence import materialize
        source = Path("/Users/test/attempts") / self.attempt / "review/source"
        directory = self.root / "model-evidence"
        evidence = materialize(self.packet["evidence"], directory)
        evidence = json.loads(json.dumps(evidence).replace(str(directory), str(source.parent / "evidence")))
        task = {**self.packet, "evidence": evidence}
        header = (f"OpenAI Codex vtest\n--------\nworkdir: {source}\nmodel: gpt-6-astra\nprovider: openai\n"
            f"approval: never\nsandbox: read-only\nreasoning effort: xhigh\nsession id: {self.state['usage']['thread_id']}\n--------\n")
        result = json.dumps(self.original)
        return header + "user\nRead-only task\nTASK\n" + json.dumps(task) + "\ncodex\n" + result + "\ntokens used\n123\n" + result + "\n"

    def install_upgrade(self):
        # Seed the already-trusted adoption/activation receipts. The existing
        # lane-upgrade suite tests their real preparation; apply the real new
        # workflow upgrade here against disposable Git commits and SQLite.
        with closing(store.connect(self.db)) as db, db:
            config = json.loads(db.execute("SELECT config_json FROM canary_runs WHERE id=?", (self.owner,)).fetchone()[0])
            self.old = config["workflow_commit"]
            adopted = {"contract": adoption.CONTRACT, "selection": {"parent_id": self.owner}}
            adopted_sha = activation._digest(adopted)
            config["independent_lanes"] = {"manifest_sha256": adopted_sha}
            activated = {"contract": activation.CONTRACT, "parent_id": self.owner, "old_commit": "0" * 40,
                "new_commit": self.old, "adoption_manifest_sha256": adopted_sha,
                "prior_config_sha256": activation._digest({**config, "workflow_commit": "0" * 40})}
            for event, manifest in (("lane-adoption-prepared", adopted), ("lane-activation-completed", activated)):
                store.record_event(db, "canary", self.owner, event,
                    {"manifest": manifest, "manifest_sha256": activation._digest(manifest)})
            db.execute("UPDATE canary_runs SET config_json=? WHERE id=?", (store.canonical_json(config), self.owner))
        scripts = self.repo / "scripts"
        scripts.mkdir(exist_ok=True)
        for name in ("card_agent_lane_activation.py", "card-agent-lane-activate.py", "card_agent_lane_upgrade.py",
                     "card-agent-lane-upgrade.py", "card_agent_foundation_output_recovery.py"):
            shutil.copyfile(Path(__file__).resolve().parents[1] / name, scripts / name)
        subprocess.run(("git", "add", "scripts"), cwd=self.repo, check=True)
        subprocess.run(("git", "commit", "-qm", "Bounded recovery executor"), cwd=self.repo, check=True)
        self.current = fresh.git(self.repo, "rev-parse", "HEAD")
        store.set_leasing_paused(self.db, True, "test stopped workflow upgrade")
        manifest = upgrade.plan(self.db, self.owner, self.current, "test-upgrade", "test owner", "reviewed bounded fix")
        self.assertEqual(upgrade.apply(self.db, manifest)["status"], "upgraded")

    def plan(self, **kwargs):
        return recovery.plan(self.db, self.packet["job_id"], self.attempt, self.artifacts, self.repo,
                             kwargs.get("hashes", self.hashes))

    def apply(self, manifest=None):
        return recovery.apply(self.db, manifest or self.plan(), self.root / "recovery")

    def saved(self):
        with closing(store.connect(self.db)) as db:
            return {table: [tuple(row) for row in db.execute("SELECT * FROM " + table)]
                    for table in ("jobs", "attempts", "claims", "candidates", "validations", "card_worksets", "events")}

    def test_json_manifest_recovers_then_ordinary_collect_admit_and_claim_proof(self):
        before = self.saved()
        manifest = json.loads(json.dumps(self.plan()))
        self.assertEqual(before, self.saved())
        self.assertNotEqual(manifest["original_result_digest"], manifest["normalized_result_digest"])
        result = self.apply(manifest)
        after = self.saved()
        for table in ("attempts", "claims", "candidates", "validations", "card_worksets"):
            self.assertEqual(before[table], after[table])
        self.assertEqual(result["status"], "recovered")
        with closing(store.connect(self.db)) as db:
            self.assertTrue(store.leasing_paused(db))
            row = db.execute("SELECT * FROM jobs WHERE id=?", (self.packet["job_id"],)).fetchone()
            self.assertEqual(row["job_json"], manifest["boundary"]["failure"]["job"]["job_json"])
            self.assertEqual(row["failure_reason"], self.reason)
            receipt = json.loads(row["result_json"])
            self.assertEqual(receipt["result"], self.original)
            self.assertEqual(receipt["workflow_commit"], self.old)
            self.assertTrue(recovery.authorized(db, self.packet, self.current))
        for name, data in self.data.items():
            self.assertEqual((self.artifacts / self.attempt / name).read_bytes(), data)
        store.set_leasing_paused(self.db, False, "test parent resumed")
        self.assertEqual(self.fixture.collect(self.packet)["status"], "reassessed")
        admitted = admission.admit(self.db, self.packet["job_id"], self.repo, self.root / "admitted", **self.scope)
        self.assertEqual(admitted["status"], "admitted")
        with closing(store.connect(self.db)) as db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (admitted["job_id"],)).fetchone()
            self.assertTrue(claims.proof(db, claims.workset(db, row["id"]), row))
            self.assertEqual((row["automatic_edit_retries"], row["automatic_validation_retries"]), (1, 0))
        with mock.patch.object(claims, "ROOT", self.repo):
            job = coordinator.claim_job(self.db, "foundation-editor", None, 3600, authority=self.owner,
                execution_profile="astra-implement", job_ids=[admitted["job_id"]], base_commit=self.base)
        self.assertIsNotNone(job)
        self.assertEqual(job["job_id"], admitted["job_id"])
        self.assertEqual(job["execution_profile"], "astra-implement")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE job_id=?", (self.packet["job_id"],)).fetchone()[0], 1)
        coordinator.fail_job(self.db, admitted["job_id"], "foundation-editor",
            "test editor stopped after proving the shared claim")
        with self.assertRaisesRegex(ValueError, "original failed"):
            self.apply(manifest)

    def test_unrelated_peer_lease_heartbeat_and_parent_progress_do_not_change_cas(self):
        manifest = self.plan()
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO lane_jobs(job_id,lane_id,generation,role,created_at) VALUES(?,'b',1,'work',?)",
                       (self.second["job_id"], store.now()))
            db.execute("UPDATE jobs SET status='leased',worker='peer',updated_at=? WHERE id=?", (store.now(), self.second["job_id"]))
            db.execute("UPDATE canary_runs SET completed_epochs=1,updated_at=?", (store.now(),))
        # The new reservation is relevant capacity; plan with that peer lease,
        # then prove heartbeats and progress within remaining budget are disjoint.
        manifest = self.plan()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET updated_at='2099-01-01' WHERE id=?", (self.second["job_id"],))
            store.record_event(db, "lane", "b", "test-peer-heartbeat", {})
        self.assertEqual(self.apply(manifest)["status"], "recovered")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.second["job_id"],)).fetchone()[0], "leased")

    def test_wrong_hash_and_terminal_artifact_tampering_fail_before_recovery(self):
        before = self.saved()
        with self.assertRaisesRegex(ValueError, "independently checked"):
            self.plan(hashes={**self.hashes, "result.json": "a" * 64})
        for name in recovery.FILES:
            path = self.artifacts / self.attempt / name
            path.write_bytes(self.data[name] + b" ")
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "independently checked"):
                self.plan()
            path.write_bytes(self.data[name])
        self.assertEqual(before, self.saved())

    def test_terminal_transcript_requires_exact_attachment_path_digest_and_size(self):
        log = self.data["executor.log"].decode()
        start, tail = log.split("\nTASK\n", 1)
        task, end = json.JSONDecoder().raw_decode(tail)
        for field, value in (("path", "/tmp/untrusted-source.json"), ("sha256", "0" * 64), ("size_bytes", 1)):
            changed = copy.deepcopy(task)
            changed["evidence"][1]["attachment"][field] = value
            invalid = (start + "\nTASK\n" + json.dumps(changed) + tail[end:]).encode()
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "immutable task evidence"):
                recovery.retained.transcript_proof(invalid, self.packet, self.attempt, self.state, self.original)

    def test_stale_generation_source_and_workflow_reject_the_original_manifest(self):
        manifest = self.plan()
        changes = (
            ("UPDATE pipeline_lanes SET generation=2 WHERE id='a'", ()),
            ("UPDATE jobs SET failure_reason='changed history' WHERE id=?", (self.source["job_id"],)),
            ("UPDATE events SET payload_json='{}' WHERE event_type=?", (upgrade.EVENT,)),
        )
        for sql, params in changes:
            with closing(store.connect(self.db)) as db:
                db.execute("BEGIN")
                db.execute(sql, params)
                with self.subTest(sql=sql):
                    # A real committed race is exercised below; verify the
                    # trusted predicates against each changed DB snapshot here.
                    with self.assertRaises((ValueError, KeyError)):
                        if "events" in sql:
                            recovery._executor(db, fresh.contract.context(self.packet)[0], self.repo)
                        else:
                            fresh.retained_packet(db, self.packet["job_id"], self.repo,
                                historical=True, include_paused=True, **self.scope)
                db.rollback()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET automatic_edit_retries=1 WHERE id=?", (self.packet["job_id"],))
        with self.assertRaisesRegex(ValueError, "boundary"):
            self.apply(manifest)

    def test_same_lane_pending_work_or_closed_cohort_cannot_recover(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO lane_jobs(job_id,lane_id,generation,role,created_at) VALUES(?,'a',1,'work',?)",
                       (self.second["job_id"], store.now()))
            db.execute("UPDATE jobs SET status='queued' WHERE id=?", (self.second["job_id"],))
        with self.assertRaisesRegex(ValueError, "drained unfrozen"):
            self.plan()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='failed' WHERE id=?", (self.second["job_id"],))
            store.record_event(db, "lane", "a", "lane-admission-closed", {"generation": 1, "reason": "exhausted"})
        with self.assertRaisesRegex(ValueError, "drained unfrozen"):
            self.plan()

    def test_recovery_event_failure_rolls_back_job_and_preserves_spent_attempt(self):
        manifest = self.plan()
        before = self.saved()
        event = store.record_event
        def fail(db, kind, entity, name, payload, **kwargs):
            if name == "supervisor-finished":
                raise ValueError("injected receipt failure")
            return event(db, kind, entity, name, payload, **kwargs)
        with mock.patch.object(store, "record_event", side_effect=fail), self.assertRaisesRegex(ValueError, "injected"):
            self.apply(manifest)
        self.assertEqual(before, self.saved())

    def test_scoped_cas_rechecks_source_after_hashing_outside_writer(self):
        manifest = self.plan()
        register = store.register_artifact
        changed = False
        def raced(db, path, media_type):
            nonlocal changed
            self.assertFalse(db.in_transaction, "artifact hashing must precede its short registration write")
            if not changed and "foundation-recovered-review" in Path(path).name:
                changed = True
                with closing(store.connect(self.db)) as peer, peer:
                    peer.execute("UPDATE jobs SET failure_reason='concurrent source change' WHERE id=?", (self.source["job_id"],))
            return register(db, path, media_type)
        with mock.patch.object(store, "register_artifact", side_effect=raced), self.assertRaisesRegex(ValueError, "source changed"):
            self.apply(manifest)
        self.assertTrue(changed)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.packet["job_id"],)).fetchone()[0], "failed")
            self.assertFalse(db.execute("SELECT 1 FROM events WHERE event_type=?", (recovery.EVENT,)).fetchone())

    def test_ordinary_old_planned_receipt_has_no_upgrade_exception(self):
        self.fixture.retain(self.packet, self.fixture.receipt(self.packet, self.original))
        store.set_leasing_paused(self.db, False, "test resume")
        with self.assertRaisesRegex(ValueError, "stale"):
            self.fixture.collect(self.packet)
        with self.assertRaisesRegex(ValueError, "stale"):
            admission.admit(self.db, self.packet["job_id"], self.repo, self.root / "admitted", **self.scope)

    def test_manifest_normalization_and_actual_validator_checkout_are_exact(self):
        manifest = self.plan()
        changed = copy.deepcopy(manifest)
        changed["normalized_result_digest"] = "0" * 64
        with self.assertRaisesRegex(ValueError, "boundary or original evidence"):
            self.apply(changed)
        with closing(store.connect(self.db)) as db, self.assertRaisesRegex(ValueError, "clean current validator"):
            recovery._executor(db, fresh.contract.context(self.packet)[0], self.root)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE pipeline_lanes SET pause_reason='retained operator pause' WHERE id='a'")
        self.assertEqual(self.apply()["status"], "recovered")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "a")["pause_reason"], "retained operator pause")
            self.assertTrue(store.leasing_paused(db))

    def test_changed_recovery_evidence_remains_rejected_after_admission(self):
        self.apply()
        store.set_leasing_paused(self.db, False, "test resume")
        admitted = admission.admit(self.db, self.packet["job_id"], self.repo, self.root / "admitted", **self.scope)
        self.assertEqual(admitted["status"], "admitted")
        for name in recovery.FILES:
            path = self.artifacts / self.attempt / name
            path.write_bytes(self.data[name] + b" ")
            with closing(store.connect(self.db)) as db:
                row = db.execute("SELECT * FROM jobs WHERE id=?", (admitted["job_id"],)).fetchone()
                with self.subTest(name=name), self.assertRaises(ValueError):
                    claims.proof(db, claims.workset(db, row["id"]), row)
            path.write_bytes(self.data[name])


if __name__ == "__main__":
    unittest.main()
