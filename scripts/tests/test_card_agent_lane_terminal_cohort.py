"""Finished no-output packets yield a fresh cohort, never another old attempt."""

from contextlib import closing
import copy
import base64
import hashlib
import json
import subprocess
import threading
from concurrent.futures import ThreadPoolExecutor
import unittest
from unittest import mock

import card_agent_lane_generation as generation
import card_agent_lane_packet_policy as policy
import card_agent_lane_terminal_cohort as terminal
from card_agent_lane_terminal_cohort import continuation, lanes, packets, retained, sources, store
import test_card_agent_lane_source_admission as fixtures


class TerminalCohortTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.SourceAdmissionTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo, self.root, self.owner = self.fixture.db, self.fixture.repo, self.fixture.root, self.fixture.owner
        self.snapshot = self.fixture.snapshot
        initial = {**self.fixture.approval, "job_ids": ["tst-parsed-01"], "max_cards": 4}
        self.initial = sources.apply(self.db, self.fixture.plan(approval=initial))
        self.job_id = self.initial["job_ids"][0]
        self.base = self.initial["manifest"]["boundary"]["parent"]["current_base"]
        self.scope = dict(lane_id="a", generation=2, authority=self.owner)
        self.approval = {"sets": ["TST"], "max_cards": 4, "approved_by": "fixture-owner", "reason": "Continue disjoint cards."}
        self.active = policy.activate(self.db, self.repo, self.snapshot, **self.scope,
            approval={**self.approval, "max_additional_cohorts": 1})
        self.binding = {k: self.active[k] for k in ("event_id", "policy_sha256")}
        self.job = fixtures.coordinator.claim_job(self.db, "old-editor", None, 3600,
            **self.scope, job_ids=[self.job_id], base_commit=self.base)
        self.assertIsNotNone(self.job)
        store.start_attempt(self.db, self.job_id, "old-editor", "old-attempt", kind=self.job["job_kind"], base_commit=self.base)
        self.finish()
        self.enable()

    def finish(self):
        import card_agent_draft as draft
        attempt_id = getattr(self, "attempt_id", "old-attempt")
        data = b"retained unverified fixture\n"
        checkpoint = {"contract": draft.CONTRACT, "schema_version": 1, "verification": "unverified",
            "binding": draft.job_binding(self.job), "attempt_id": attempt_id, "parent": None,
            "files": [{"path": self.job["path_grant"]["exact"][0], "mode": "100644",
                       "content": base64.b64encode(data).decode(), "sha256": hashlib.sha256(data).hexdigest()}],
            "executor_provenance": {"workflow_commit": self.base},
            "notes": {key: None for key in ("result", "state", "tool_state", "log")}}
        self.archive = self.root / (attempt_id + "-draft-checkpoint.json")
        self.archive.write_bytes(draft.encode(checkpoint))
        self.archive_bytes = self.archive.read_bytes()
        result = {"contract": "card-edit-result-v1", "schema_version": 1, "job_id": self.job_id,
            "decision": "needs_review", "summary": "No candidate was delivered.", "reason": "Retain the bounded failure.",
            "commit_message": "", "case_ids": [], "test_filters": [], "changed_semantics": [],
            "changed_serialization": [], "remaining_clauses": []}
        path = self.root / (attempt_id + "-terminal-result.json")
        path.write_text(json.dumps(result))
        fixtures.coordinator.finish_job(self.db, self.job_id, "old-editor", path, attempt_id=attempt_id,
            attempt_state={"schema_version": 1, "stage": "needs_review", "result": result, "worktree_retained": False,
                "draft_checkpoint": {"path": str(self.archive), "sha256": hashlib.sha256(self.archive_bytes).hexdigest(),
                    "attempt_id": attempt_id, "verification": "unverified"}})

    def enable(self):
        return terminal.enable(self.db, **self.scope, approved_by="fixture-owner", reason="Park no-output cohorts; retain existing allowance.")

    def plan(self):
        return terminal.plan(self.db, self.repo, self.snapshot, **self.scope, approval=self.approval, policy=self.binding)

    def history(self):
        with closing(store.connect(self.db)) as db:
            return retained.history(db, "a", 2)

    def test_peer_live_survives_and_new_packet_really_leases_and_starts(self):
        self.fixture.peer()
        old = self.history()
        with closing(store.connect(self.db)) as db:
            saved = lanes.lane(db, "a")
            peer = dict(db.execute("SELECT * FROM attempts WHERE id='peer-attempt'").fetchone())
            budget = continuation.budget(db, self.owner)
        manifest = self.plan()
        self.assertEqual(self.history(), old)
        self.assertEqual([c["name"] for j in manifest["inputs"]["jobs"] for c in j["cards"]], ["Card 5", "Card 6", "Card 7", "Card 8"])
        result = terminal.apply(self.db, manifest)
        self.assertEqual((result["generation"], result["card_count"]), (3, 4))
        self.assertEqual(self.history(), old)
        self.assertEqual(generation.advanced(self.db, self.owner, saved)["generation"], 3)
        self.assertEqual(self.archive.read_bytes(), self.archive_bytes)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(dict(db.execute("SELECT * FROM attempts WHERE id='peer-attempt'").fetchone()), peer)
            self.assertEqual(continuation.budget(db, self.owner)["allocated_epochs"], budget["allocated_epochs"] + 1)
            self.assertEqual(continuation.budget(db, self.owner)["completed_epochs"], budget["completed_epochs"])
            self.assertEqual(policy.spends(db, self.active), [3])
            self.assertEqual(lanes.lane(db, "a")["source_digests"], saved["source_digests"])
        state = self.fixture.state()
        self.assertEqual(terminal.apply(self.db, manifest)["status"], "already-admitted")
        self.assertEqual(self.fixture.state(), state)
        job = manifest["inputs"]["jobs"][0]
        self.assertEqual(fixtures.coordinator.claim_job(self.db, "fresh-editor", None, 3600, authority=self.owner,
            lane_id="a", generation=3, base_commit=self.base, job_ids=[job["job_id"]]), job)
        store.start_attempt(self.db, job["job_id"], "fresh-editor", "fresh-attempt", kind=job["job_kind"], base_commit=self.base)
        self.assertEqual(self.history(), old)
        self.assertEqual(generation.advanced(self.db, self.owner, saved)["generation"], 3)

    def test_enablement_does_not_reset_or_silently_extend_old_policy(self):
        before = self.fixture.state()
        self.assertEqual(self.enable()["status"], "already-enabled")
        self.assertEqual(self.fixture.state(), before)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE events SET event_type='fixture-unrelated' WHERE event_type=?", (terminal.ENABLED,))
        self.assertEqual(policy.tick(self.db, **self.scope), {"status": "held", "reason": "not-published"})
        with self.assertRaises(packets.Held):
            self.plan()

    def test_reopened_attempt_wrong_result_claims_and_incoming_dependency_reject(self):
        cases = [
            ("UPDATE attempts SET finished_at=NULL WHERE id='old-attempt'", "unfinished"),
            ("UPDATE jobs SET result_json=json_set(result_json,'$.reason','changed') WHERE id=?", "upload evidence"),
            ("DELETE FROM claims WHERE job_id=? AND claim_kind='path'", "claims"),
            ("INSERT INTO dependencies(job_id,dependency_id) SELECT id,? FROM jobs WHERE id<>? LIMIT 1", "incoming"),
            ("UPDATE jobs SET status='queued' WHERE id=?", "drained"),
        ]
        for sql, reason in cases:
            with self.subTest(sql=sql), closing(store.connect(self.db)) as db:
                db.execute("BEGIN")
                db.execute(sql, (self.job_id,) * sql.count("?"))
                with self.assertRaisesRegex(ValueError, reason):
                    terminal.boundary(db, **self.scope)

    def test_pending_continuation_and_candidate_never_disappear(self):
        with closing(store.connect(self.db)) as db:
            for event in ("terminal-retry-authorized", "candidate-retry-authorized", "draft-continuation-issued"):
                with self.subTest(event=event):
                    db.execute("BEGIN")
                    store.record_event(db, "job", self.job_id, event, {})
                    with self.assertRaisesRegex(ValueError, "draft"):
                        terminal.boundary(db, **self.scope)
                    db.rollback()
            db.execute("BEGIN")
            db.execute("UPDATE jobs SET candidate_json='{}' WHERE id=?", (self.job_id,))
            with self.assertRaisesRegex(ValueError, "candidate-free"):
                terminal.boundary(db, **self.scope)

    def test_no_output_requires_no_candidate_epoch_refresh_or_decision(self):
        original = self.history()
        examples = {
            "candidates": {"job_id": self.job_id},
            "reservations": {"owner": self.job_id},
            "refreshes": {"job_id": self.job_id, "status": "pending"},
            "epoch_members": {"generation": 2},
            "publications": {"generation": 2},
            "worksets": {"source_id": self.job_id},
        }
        for table, row in examples.items():
            snapshot = copy.deepcopy(original)
            snapshot[table].append(row)
            with self.subTest(table=table), self.assertRaisesRegex(ValueError, "owned work"):
                terminal.terminal_jobs(snapshot, 2, self.base)

    def test_stale_workflow_pins_scope_and_seal_fail_closed(self):
        manifest = self.plan()
        with closing(store.connect(self.db)) as db:
            for sql, parameters in (
                ("UPDATE pipeline_lanes SET generation=3 WHERE id='a'", ()),
                ("UPDATE pipeline_lanes SET source_digests_json='{}' WHERE id='a'", ()),
                ("UPDATE events SET payload_json=json_set(payload_json,'$.job_ids',json('[]')) "
                 "WHERE entity_id='a' AND event_type='lane-admission-closed' AND json_extract(payload_json,'$.generation')=2", ()),
                ("UPDATE attempts SET base_commit=? WHERE id='old-attempt'", ("f" * 40,)),
            ):
                with self.subTest(sql=sql):
                    db.execute("BEGIN")
                    db.execute(sql, parameters)
                    with self.assertRaises(ValueError):
                        terminal.boundary(db, **self.scope)
                    db.rollback()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET config_json=json_set(config_json,'$.workflow_commit',?) WHERE id=?",
                       ("f" * 40, self.owner))
        with self.assertRaisesRegex(ValueError, "retained history changed"):
            terminal.apply(self.db, manifest)

    def test_late_history_race_rolls_back_and_late_history_tamper_fences_generation(self):
        manifest = self.plan()
        original = terminal.plan
        def race(*args, **kwargs):
            checked = original(*args, **kwargs)
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE attempts SET state_json=json_set(state_json,'$.audit','late') WHERE id='old-attempt'")
            return checked
        with mock.patch.object(terminal, "plan", side_effect=race), self.assertRaisesRegex(ValueError, "before admission"):
            terminal.apply(self.db, manifest)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "a")["generation"], 2)
            self.assertEqual(policy.spends(db, self.active), [])
        manifest = self.plan()
        saved = manifest["boundary"]["lane"]
        terminal.apply(self.db, manifest)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='queued' WHERE id=?", (self.job_id,))
        with self.assertRaisesRegex(ValueError, "retained history"):
            generation.advanced(self.db, self.owner, saved)
        with self.assertRaisesRegex(ValueError, "retained history"):
            terminal.apply(self.db, manifest)

    def test_insertion_failure_rolls_back_every_charge_and_closure(self):
        manifest = self.plan()
        before = self.fixture.state()
        with mock.patch.object(packets, "insert_packets", side_effect=ValueError("injected insertion")), self.assertRaisesRegex(ValueError, "injected"):
            terminal.apply(self.db, manifest)
        self.assertEqual(self.fixture.state(), before)

    def test_parent_and_policy_budget_exhaustion_never_refreshes_allowance(self):
        with closing(store.connect(self.db)) as db:
            exhausted = {**continuation.budget(db, self.owner), "remaining_epochs": 0}
        with mock.patch.object(continuation, "budget", return_value=exhausted), self.assertRaises(packets.Held):
            self.plan()
        terminal.apply(self.db, self.plan())
        with closing(store.connect(self.db)) as db:
            with self.assertRaisesRegex(packets.Held, "consumed"):
                policy.require_binding(db, self.db, lanes.lane(db, "a"), self.approval, self.binding)

    def test_archival_bytes_tamper_rejects_without_new_attempt_or_charge(self):
        self.archive.write_bytes(self.archive_bytes + b" ")
        before = self.fixture.state()
        with self.assertRaises(ValueError):
            self.plan()
        self.assertEqual(self.fixture.state(), before)

    def test_duplicate_apply_race_spends_once(self):
        manifest = self.plan()
        barrier, original = threading.Barrier(2), terminal.plan
        def checked(*args, **kwargs):
            result = original(*args, **kwargs)
            barrier.wait(timeout=20)
            return result
        with mock.patch.object(terminal, "plan", side_effect=checked), ThreadPoolExecutor(max_workers=2) as pool:
            results = list(pool.map(lambda _: terminal.apply(self.db, manifest), range(2)))
        self.assertEqual(sorted(r["status"] for r in results), ["admitted", "already-admitted"])
        with closing(store.connect(self.db)) as db:
            self.assertEqual(policy.spends(db, self.active), [3])

    def test_accepted_base_race_is_held_not_a_lane_failure(self):
        manifest = self.plan()
        original = terminal.plan
        # Exercise the post-preparation CAS, before any proof at the new base
        # is selected. A later policy poll must prepare that base independently.
        def race(*args, **kwargs):
            value = original(*args, **kwargs)
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE canary_runs SET current_base=? WHERE id=?", (self.fixture.fixture.base, self.owner))
            return value
        with mock.patch.object(terminal, "plan", side_effect=race), self.assertRaises(packets.Held) as held:
            terminal.apply(self.db, manifest)
        self.assertEqual(held.exception.report["reason"], "accepted-base-changed")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "a")["generation"], 2)
            self.assertEqual(lanes.lane(db, "a")["pause_reason"], "")
            self.assertEqual(policy.spends(db, self.active), [])
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET current_base=? WHERE id=?", (self.base, self.owner))
        self.assertEqual(policy.tick(self.db, **self.scope)["status"], "admitted")

    def test_parent_schedules_actual_terminal_refill_subprocess(self):
        from card_agent_lane_runner import Parent
        from test_card_agent_lane_runner import IdlePump
        with closing(store.connect(self.db)) as db, db:
            config = json.loads(db.execute("SELECT config_json FROM canary_runs WHERE id=?", (self.owner,)).fetchone()[0])
            config["workflow_versions"] = json.loads(db.execute("SELECT workflow_versions_json FROM epochs LIMIT 1").fetchone()[0])
            db.execute("UPDATE canary_runs SET config_json=? WHERE id=?", (json.dumps(config), self.owner))
        children = []
        def start(command):
            child = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
            children.append(child)
            return child
        parent = Parent(self.db, self.owner, self.repo, self.root / "parent", self.root / "slots",
            self.fixture.fixture.fixture.ledger, start, dispatcher_factory=IdlePump, publish=True)
        result = parent.tick()
        self.assertEqual(result["lanes"]["a"]["status"], "preparing-next-cohort")
        self.assertEqual(len(children), 1)
        output, _ = children[0].communicate(timeout=30)
        self.assertEqual(children[0].returncode, 0, output)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "a")["generation"], 3)
            self.assertFalse(store.leasing_paused(db))


class RetiredTerminalTests(unittest.TestCase):
    def test_actual_retirement_chain_allows_fresh_packet_not_old_retry(self):
        import gzip
        import test_card_agent_lane_settled_admission as fixture_module
        original = fixture_module.source_files
        def sixteen_cards():
            _, files = original()
            key = "fixtures/cards/sets/TST/candidates.jsonl"
            cards = [json.loads(line) for line in files[key].splitlines()]
            for n in range(9, 17):
                cards.append({**cards[0], "oracle_id": f"30000000-0000-4000-8000-{n:012d}", "id": f"printing-{n}",
                              "name": f"Card {n}", "collector_number": str(n)})
            files[key] = "".join(json.dumps(c) + "\n" for c in cards)
            packed = gzip.compress(files[key].encode(), mtime=0)
            checksum = hashlib.sha256(packed).hexdigest()
            files["research/snapshot-manifest.json"] = json.dumps({"entries": {
                "default_cards": {"sha256": checksum, "updated_at": fixtures.SNAPSHOT_UPDATED_AT}, "oracle_cards": {"sha256": "a" * 64}}})
            collection = json.loads(files["fixtures/card-support/TST/collection.json"])
            collection.update(oracle_card_count=16, membership_source_sha256=checksum)
            files["fixtures/card-support/TST/collection.json"] = json.dumps(collection)
            files["fixtures/cards/sets/TST/audit.json"] = json.dumps({"schema_version": 3, "cards": [
                {"oracle_id": c["oracle_id"], "name": c["name"], "status": "parsed", "blockers": []} for c in cards]})
            return packed, files
        fixture = fixture_module.SettledAdmissionTests()
        with mock.patch.object(fixture_module, "source_files", side_effect=sixteen_cards):
            fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        result = fixture_module.admission.apply(fixture.db, fixture.plan())
        self.db, self.repo, self.root, self.owner, self.base = fixture.db, fixture.repo, fixture.root, fixture.owner, fixture.target
        self.job_id = result["job_ids"][0]
        scope = dict(lane_id="a", generation=4, authority=self.owner)
        self.job = fixtures.coordinator.claim_job(self.db, "old-editor", None, 3600, **scope,
            job_ids=[self.job_id], base_commit=self.base)
        self.assertIsNotNone(self.job)
        store.start_attempt(self.db, self.job_id, "old-editor", "old-attempt", kind=self.job["job_kind"], base_commit=self.base)
        TerminalCohortTests.finish(self)
        approval = {**fixture.approval, "max_additional_cohorts": 1}
        policy.activate(self.db, self.repo, fixture.snapshot, **scope, approval=approval)
        terminal.enable(self.db, **scope, approved_by="fixture-owner", reason="Preserve retired history while admitting disjoint work.")
        from types import SimpleNamespace
        peer_scope = dict(lane_id="c", generation=2, authority=self.owner)
        with closing(store.connect(self.db)) as db:
            peer_id = db.execute("SELECT job_id FROM lane_jobs WHERE lane_id='c' AND generation=2").fetchone()[0]
        peer_job = fixtures.coordinator.claim_job(self.db, "old-editor", None, 3600, **peer_scope,
            job_ids=[peer_id], base_commit=self.base)
        self.assertIsNotNone(peer_job)
        store.start_attempt(self.db, peer_id, "old-editor", "peer-terminal", kind=peer_job["job_kind"], base_commit=self.base)
        TerminalCohortTests.finish(SimpleNamespace(root=self.root, db=self.db, base=self.base, job_id=peer_id,
                                                  job=peer_job, attempt_id="peer-terminal"))
        active_peer = policy.activate(self.db, self.repo, fixture.snapshot, **peer_scope, approval=approval)
        terminal.enable(self.db, **peer_scope, approved_by="fixture-owner", reason="Continue the same bounded peer allowance.")
        with closing(store.connect(self.db)) as db:
            saved = lanes.lane(db, "a")
            history = retained.history(db, "a", 4)
            active_a = policy.active(db, self.db, "a", self.owner)
        manifests = [terminal.plan(self.db, self.repo, fixture.snapshot, **s, approval=fixture.approval,
            policy={k: p[k] for k in ("event_id", "policy_sha256")}) for s, p in ((scope, active_a), (peer_scope, active_peer))]
        self.assertEqual(manifests[0]["inputs"]["jobs"], manifests[1]["inputs"]["jobs"])
        barrier, original_plan = threading.Barrier(2), terminal.plan
        def synchronized(*args, **kwargs):
            checked = original_plan(*args, **kwargs)
            barrier.wait(timeout=30)
            return checked
        def apply(manifest):
            try:
                return terminal.apply(self.db, manifest)
            except packets.Held as held:
                return held.report
        with mock.patch.object(terminal, "plan", side_effect=synchronized), ThreadPoolExecutor(max_workers=2) as pool:
            outcomes = list(pool.map(apply, manifests))
        self.assertEqual(sorted(r["status"] for r in outcomes), ["admitted", "held"])
        for n, s in enumerate((scope, peer_scope)):
            if outcomes[n]["status"] == "held":
                self.assertEqual(outcomes[n]["reason"], "oracle-history-changed")
                outcomes[n] = policy.tick(self.db, **s)
        result = outcomes[0]
        self.assertEqual((result["status"], result["generation"]), ("admitted", 5))
        self.assertEqual(outcomes[1]["status"], "admitted")
        self.assertTrue(set(result["job_ids"]).isdisjoint(outcomes[1]["job_ids"]))
        self.assertEqual(generation.advanced(self.db, self.owner, saved)["generation"], 5)
        job = fixtures.coordinator.claim_job(self.db, "new-editor", None, 3600, authority=self.owner,
            lane_id="a", generation=5, base_commit=self.base, job_ids=result["job_ids"])
        self.assertIsNotNone(job)
        store.start_attempt(self.db, job["job_id"], "new-editor", "new-attempt", kind=job["job_kind"], base_commit=self.base)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(retained.history(db, "a", 4), history)


class PublishedPacketPoolTests(unittest.TestCase):
    def test_existing_published_admission_reprepares_changed_shared_oracle_pool(self):
        import test_card_agent_lane_packet_admission as fixture_module
        fixture = fixture_module.FreshPacketTests()
        fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        manifest = fixture.plan()
        fixture.old_card(5)
        before = fixture.fixture.state()
        with self.assertRaises(packets.Held) as held:
            packets.apply(fixture.db, manifest)
        self.assertEqual(held.exception.report["reason"], "oracle-history-changed")
        self.assertEqual(fixture.fixture.state(), before)


if __name__ == "__main__":
    unittest.main()
