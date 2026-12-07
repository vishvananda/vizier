"""Standing packet approval spends only with checked fresh-cohort admission."""

from contextlib import closing
import copy
import json
from pathlib import Path
import subprocess
import sys
import unittest
from unittest import mock

import test_card_agent_lane_packet_admission as fixtures
import card_agent_lane_packet_policy as policy
from card_agent_lane_packet_policy import packets, sources, store, lanes, continuation


class PacketPolicyTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.FreshPacketTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo, self.root, self.owner = self.fixture.db, self.fixture.repo, self.fixture.root, self.fixture.owner
        self.snapshot = self.fixture.fixture.snapshot
        self.approval = {**self.fixture.approval, "max_additional_cohorts": 1}
        self.scope = {"lane_id": "a", "generation": 2, "authority": self.owner}

    def activate(self, approval=None):
        return policy.activate(self.db, self.repo, self.snapshot, **self.scope, approval=approval or self.approval)

    def prepare(self):
        active = self.activate()
        return packets.plan(self.db, self.repo, self.snapshot, **self.scope, approval=self.fixture.approval,
            policy={key: active[key] for key in ("event_id", "policy_sha256")})

    def state(self):
        return self.fixture.fixture.state()

    def test_activation_binds_sources_without_config_or_cohort_mutation(self):
        with closing(store.connect(self.db)) as db:
            parent = dict(lanes._parent(db, self.owner))
            before = continuation.budget(db, self.owner)
        activated = self.activate()
        manifest = activated["manifest"]
        self.assertEqual(manifest["source_digests"], {"TST": sources.hashlib.sha256(self.snapshot.read_bytes()).hexdigest()})
        self.assertEqual(len(manifest["source_receipts"]), 1)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(dict(lanes._parent(db, self.owner)), parent)
            self.assertEqual(continuation.budget(db, self.owner), before)
            self.assertEqual(policy.spends(db, activated), [])
        before = self.state()
        self.assertEqual(self.activate()["status"], "already-active")
        self.assertEqual(self.state(), before)
        with self.assertRaisesRegex(ValueError, "cannot renew"):
            self.activate({**self.approval, "max_additional_cohorts": 2})
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE events SET payload_json=json_set(payload_json,'$.manifest.approval.max_additional_cohorts',2) "
                       "WHERE event_type=?", (policy.ACTIVATED,))
        with self.assertRaisesRegex(ValueError, "policy receipt"):
            policy.tick(self.db, **self.scope)

    def test_activation_caps_and_unapproved_pins_reject_without_writes(self):
        before = self.state()
        for approval, reason in (({**self.approval, "max_cards": 13}, "twelve"),
                ({**self.approval, "max_additional_cohorts": 24}, "remaining"),
                ({**self.approval, "sets": ["LEG"]}, "source pins")):
            with self.subTest(approval=approval), self.assertRaisesRegex(ValueError, reason):
                self.activate(approval)
            self.assertEqual(self.state(), before)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET config_json=json_set(config_json,'$.max_cards',3) WHERE id=?", (self.owner,))
        with self.assertRaisesRegex(ValueError, "lane card allowance"):
            self.activate()

    def test_active_reports_malformed_or_wrong_parent_receipt_as_value_error(self):
        original = self.activate()
        values = ["{", "null", "[]", json.dumps({"manifest": {"parent": {"id": self.owner}}})]
        wrong = copy.deepcopy(original["manifest"])
        wrong["parent"]["id"] = "another-parent"
        values.append(json.dumps({"manifest": wrong, "policy_sha256": sources.digest(wrong)}))
        with closing(store.connect(self.db)) as db:
            for value in values:
                with self.subTest(value=value[:70]), db:
                    db.execute("UPDATE events SET payload_json=? WHERE id=?", (value, original["event_id"]))
                    with self.assertRaises(ValueError):
                        policy.active(db, self.db, "a", self.owner)

    def test_tick_spends_once_atomically_and_preserves_peer_history(self):
        self.fixture.fixture.peer()
        activated = self.activate()
        before = self.fixture.retained()
        with closing(store.connect(self.db)) as db:
            peer = lanes.lane(db, "b")
            old = dict(db.execute("SELECT * FROM jobs WHERE id='tst-parsed-01'").fetchone())
        result = policy.tick(self.db, **self.scope)
        self.assertEqual((result["status"], result["generation"], result["card_count"]), ("admitted", 3, 4))
        self.assertEqual(self.fixture.retained(), before)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "b"), peer)
            self.assertEqual(dict(db.execute("SELECT * FROM jobs WHERE id='tst-parsed-01'").fetchone()), old)
            self.assertEqual(policy.spends(db, activated), [3])
        with closing(store.connect(self.db)) as db, db:
            for job_id in result["job_ids"]:
                db.execute("UPDATE jobs SET status='needs_review' WHERE id=?", (job_id,))
        self.assertEqual(policy.tick(self.db, **{**self.scope, "generation": 3})["reason"], "policy-exhausted")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(policy.spends(db, activated), [3])

    def test_atomic_rollback_keeps_spend_available_and_repeat_is_idempotent(self):
        manifest = self.prepare()
        before = self.state()
        record = store.record_event
        def fail(db, entity, identity, event, value):
            if event == packets.EVENT:
                raise ValueError("injected final receipt failure")
            return record(db, entity, identity, event, value)
        with mock.patch.object(store, "record_event", side_effect=fail), self.assertRaisesRegex(ValueError, "injected"):
            packets.apply(self.db, manifest)
        self.assertEqual(self.state(), before)
        self.assertEqual(packets.apply(self.db, manifest)["status"], "admitted")
        before = self.state()
        self.assertEqual(packets.apply(self.db, manifest)["status"], "already-admitted")
        self.assertEqual(self.state(), before)

    def test_binding_and_receipt_tampering_are_failures_not_holds(self):
        manifest = self.prepare()
        for field, value in (("event_id", 999999), ("event_id", True), ("policy_sha256", "0" * 64)):
            changed = copy.deepcopy(manifest)
            changed["policy"][field] = value
            before = self.state()
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "standing policy"):
                packets.apply(self.db, changed)
            self.assertEqual(self.state(), before)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE events SET payload_json=json_set(payload_json,'$.manifest.approval.reason','tampered') "
                       "WHERE event_type=?", (sources.EVENT,))
        with self.assertRaisesRegex(ValueError, "source approval receipt changed"):
            policy.tick(self.db, **self.scope)

    def test_claim_and_capacity_holds_spend_nothing(self):
        activated = self.activate()
        planned = self.fixture.plan()
        claim = "path:" + planned["inputs"]["jobs"][0]["path_grant"]["exact"][0]
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO claims(claim_key,job_id,claim_kind) VALUES(?,'tst-parsed-01','path')", (claim,))
        before = self.state()
        result = policy.tick(self.db, **self.scope)
        self.assertEqual(result["reason"], "claims")
        self.assertEqual(self.state(), before)
        with closing(store.connect(self.db)) as db, db:
            db.execute("DELETE FROM claims WHERE claim_key=?", (claim,))
            db.execute("UPDATE planner_policy SET epoch_candidate_limit=1,horizon_epochs=1")
        before = self.state()
        self.assertEqual(policy.tick(self.db, **self.scope)["reason"], "capacity")
        self.assertEqual(self.state(), before)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(policy.spends(db, activated), [])

    def test_peer_reservation_consumes_remaining_parent_allowance(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET target_epochs=4 WHERE id=?", (self.owner,))
            db.execute("UPDATE events SET payload_json=json_set(payload_json,'$.target_epochs',4) WHERE event_type=?",
                       (continuation.BUDGET,))
        self.activate()
        with closing(store.connect(self.db)) as db, db:
            remaining = continuation.budget(db, self.owner)
            self.assertEqual(remaining["remaining_epochs"], 1)
            # A peer's opened cohort remains charged even before publication.
            store.record_event(db, "lane", "b", continuation.RESERVED, {
                "authority": self.owner, "lane_id": "b", "generation": 2,
                "budget_event_id": remaining["budget_event_id"]})
        before = self.state()
        self.assertEqual(policy.tick(self.db, **self.scope)["reason"], "parent-budget")
        self.assertEqual(self.state(), before)

    def test_hard_global_twenty_four_card_horizon_survives_larger_planner_limit(self):
        peer = self.fixture.fixture.peer(count=8)
        with closing(store.connect(self.db)) as db, db:
            for group, count in ((1, 8), (2, 7)):
                other = copy.deepcopy(peer)
                other["job_id"] = "unbound-queued-history-" + str(group)
                path = f"unbound-{group}.txt"
                other["path_grant"] = {"exact": [path], "required": [path], "max_changed_files": 1}
                other["cards"] = [{**card, "oracle_id": f"60000000-0000-4000-8000-{group * 100 + index:012d}"}
                                  for index, card in enumerate(peer["cards"][:count], start=1)]
                fixtures.fixtures.coordinator.insert_job(db, "drk-wave", other)
            db.execute("UPDATE planner_policy SET epoch_candidate_limit=24,horizon_epochs=2")
        self.activate()
        before = self.state()
        self.assertEqual(policy.tick(self.db, **self.scope)["reason"], "capacity")
        self.assertEqual(self.state(), before)

    def test_pool_empty_and_nonpublished_boundary_do_not_open_work(self):
        self.activate()
        self.fixture.old_card(5)
        with closing(store.connect(self.db)) as db, db:
            for index in range(6, 9):
                db.execute("UPDATE card_identities SET implementation_status='verified' WHERE oracle_id=?",
                           (f"30000000-0000-4000-8000-{index:012d}",))
        before = self.state()
        self.assertEqual(policy.tick(self.db, **self.scope)["reason"], "pool-empty")
        self.assertEqual(self.state(), before)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE pipeline_lanes SET phase='planning' WHERE id='a'")
        self.assertEqual(policy.tick(self.db, **self.scope)["reason"], "not-published")

    def test_invalid_identity_and_missing_publication_proof_are_not_holds(self):
        self.activate()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE card_identities SET name='forged' WHERE oracle_id='30000000-0000-4000-8000-000000000005'")
        with self.assertRaisesRegex(ValueError, "identity changed"):
            policy.tick(self.db, **self.scope)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE card_identities SET name='Card 5' WHERE oracle_id='30000000-0000-4000-8000-000000000005'")
            db.execute("UPDATE events SET payload_json=json_set(payload_json,'$.receipt_digest','corrupt') "
                       "WHERE entity_type='lane' AND entity_id='a' AND event_type='lane-published' "
                       "AND json_extract(payload_json,'$.generation')=2")
        with self.assertRaises(ValueError):
            policy.tick(self.db, **self.scope)

    def test_unrelated_peer_progress_does_not_invalidate_admission(self):
        manifest = self.prepare()
        original = packets.plan
        self.fixture.fixture.peer()
        def peer(*args, **kwargs):
            value = original(*args, **kwargs)
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE pipeline_lanes SET updated_at='peer-heartbeat' WHERE id='b'")
                store.record_event(db, "job", "peer-active", "lease-heartbeat", {"worker": "peer-worker"})
            return value
        with mock.patch.object(packets, "plan", side_effect=peer):
            self.assertEqual(packets.apply(self.db, manifest)["status"], "admitted")

    def test_claim_race_is_a_hold_without_spend_or_generation_advance(self):
        manifest = self.prepare()
        original = packets.plan
        key = "path:" + manifest["inputs"]["jobs"][0]["path_grant"]["exact"][0]
        def race(*args, **kwargs):
            value = original(*args, **kwargs)
            with closing(store.connect(self.db)) as db, db:
                db.execute("INSERT INTO claims(claim_key,job_id,claim_kind) VALUES(?,'tst-parsed-01','path')", (key,))
            return value
        with mock.patch.object(packets, "plan", side_effect=race), self.assertRaises(packets.Held) as held:
            packets.apply(self.db, manifest)
        self.assertEqual(held.exception.report["reason"], "claims")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "a")["generation"], 2)
            self.assertEqual(policy.spends(db, policy.active(db, self.db, "a", self.owner)), [])

    def test_cli_reports_success_and_expected_failure(self):
        approval = self.root / "policy-approval.json"
        approval.write_text(json.dumps(self.approval))
        cli = str(Path(policy.__file__).with_name("card-agent-lane-packet-policy.py"))
        command = [sys.executable, cli, "activate", str(self.db), "--repo", str(self.repo), "--snapshot", str(self.snapshot),
            "--approval", str(approval), "--authority", self.owner, "--lane-id", "a", "--generation", "2"]
        report = self.root / "activate-policy.json"
        process = subprocess.run([*command, "--report", str(report)], capture_output=True, text=True)
        self.assertEqual(process.returncode, 0, process.stderr)
        self.assertEqual(json.loads(report.read_text())["status"], "active")
        report = self.root / "failed-policy.json"
        process = subprocess.run([sys.executable, cli, "tick", str(self.db), "--authority", self.owner,
            "--lane-id", "a", "--generation", "999", "--report", str(report)], capture_output=True, text=True)
        self.assertEqual(process.returncode, 1, process.stderr)
        result = json.loads(report.read_text())
        self.assertEqual((result["status"], result["reason"], result["generation"]), ("failed", "ValueError", 999))
        missing = list(command)
        missing[missing.index("--approval") + 1] = str(self.root / "missing-approval.json")
        report = self.root / "missing-policy.json"
        process = subprocess.run([*missing, "--report", str(report)], capture_output=True, text=True)
        self.assertEqual(process.returncode, 1, process.stderr)
        self.assertEqual(json.loads(report.read_text())["reason"], "FileNotFoundError")
        report = self.root / "tick-policy.json"
        process = subprocess.run([sys.executable, cli, "tick", str(self.db), "--authority", self.owner,
            "--lane-id", "a", "--generation", "2", "--report", str(report)], capture_output=True, text=True)
        self.assertEqual(process.returncode, 0, process.stderr)
        self.assertEqual(json.loads(report.read_text())["status"], "admitted")


if __name__ == "__main__":
    unittest.main()
