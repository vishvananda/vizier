"""Exact target evidence buys one review, never a changed candidate or acceptance."""
from contextlib import closing
import copy
import json
import unittest
from unittest import mock

import card_agent_epoch_performance as flow
import card_agent_epoch_performance_capture as capture
import card_agent_fleet_resources as fleet
import card_agent_lanes as lanes
import card_agent_reports as reports
import card_agent_review_evidence as evidence
import card_agent_semantic_gate as semantic
import card_agent_store as store
import test_card_agent_lane_owner_evidence as fixtures


class ExecutorPinTests(unittest.TestCase):
    def test_arbitrary_old_commit_cannot_label_current_executor(self):
        with mock.patch.object(capture, "git", return_value="b" * 40), self.assertRaisesRegex(ValueError, "executor HEAD"):
            capture.tooling("a" * 40)

    def test_dirty_tracked_shared_helper_rejects_even_when_producer_matches(self):
        with mock.patch.object(capture, "git", side_effect=["a" * 40, " M scripts/card_agent_process.py"]), \
                self.assertRaisesRegex(ValueError, "shared helpers"):
            capture.tooling("a" * 40)


class PerformanceTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.LaneOwnerEvidenceTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        f = self.fixture
        with closing(store.connect(f.database)) as db, db:
            receipt = json.loads(db.execute("SELECT result_json FROM jobs WHERE id=?", (f.review_id,)).fetchone()[0])
            receipt["result"]["decision"] = "repair"
            receipt["result"]["findings"] = [{"severity": "blocking", "owner": "crates/example/runtime.rs",
                "counterexample": "Retained measurement comes from another tree.", "repair": "Measure the exact target."}]
            path = f.root / "original-performance-review.json"
            path.write_text(store.canonical_json(receipt))
            checksum = store.register_artifact(db, path, "application/json")
            db.execute("UPDATE jobs SET result_json=? WHERE id=?", (store.canonical_json(receipt), f.review_id))
            store.record_event(db, "job", f.review_id, "semantic-review-finished",
                {"artifact_digest": checksum, "receipt_digest": flow.digest(receipt)})
            self.state = flow.boundary(db, f.epoch, f.review_id, f.scope, paused=True)
        self.classification = {"contract": flow.CLASSIFICATION, "scope": f.scope, "epoch_id": f.epoch,
            "review_id": f.review_id, "review_digest": flow.digest(receipt), "target": receipt["commit"], "tree": receipt["tree"],
            "approved_by": "authorized-supervisor", "reason": "Only missing exact-target measurement is classified; reviewer decides.",
            "findings": [{"finding_digest": flow.digest(receipt["result"]["findings"][0]),
                "decision": "evidence-only/runtime-performance", "workloads": ["ptap"]}]}
        self.measurement = {"schema": 1, "source": {"revision": receipt["commit"], "dirty": False},
            "artifact": {"profile": "release", "instrumentation": "runtime-profiling"},
            "measurement_driver_sha256": "b" * 64, "machine": {"rustc": "rustc test"},
            "process_counters": {"schema": 1, "tool": "GNU /usr/bin/time -f", "real_seconds": 1,
                "user_seconds": 1, "system_seconds": 0, "maximum_resident_set_size_bytes": 1024}, "workloads": {"payment_tap": {
                "sources": 32, "selected_sources": 3, "expired_tap_effects": 100, "irrelevant_effects": 100,
                "samples": 20, "checked_production_equivalent": True, "transition": {"samples": 20,
                    "minimum_ns": 1, "p50_ns": 2, "p95_ns": 3, "p99_ns": 4, "maximum_ns": 5,
                    "median_absolute_deviation_ns": 1}, "counters": {
                    "payment_searches": 20, "payment_sources": 640, "payment_limit_exhaustions": 0,
                    "proposal_queries": 60, "proposal_tap_state_queries": 60, "proposal_index_builds": 20,
                    "proposal_index_effects_scanned": 4000, "proposal_index_candidates": 6000,
                    "proposal_full_scan_effects": 0}}}}
        artifacts = {}
        for name in ("executable", "build_log", "measurement_log"):
            path = f.root / name
            path.write_text(name)
            artifacts[name] = reports.describe(path)
        self.measurement["artifact"].update(executable=artifacts["executable"]["path"], executable_sha256=artifacts["executable"]["sha256"])
        report = f.root / "measurement.json"
        report.write_text(store.canonical_json(self.measurement))
        artifacts["report"] = reports.describe(report)
        owner = {"stage": "epoch-performance:" + f.epoch, "attempt": "capture-test", "host": "test", "executor": "a" * 40}
        self.record = {"contract": capture.CONTRACT, "classification": self.classification,
            "boundary_digest": self.state["boundary_digest"], "source": {**self.measurement["source"], "tree": receipt["tree"]},
            "tools": {"runtime_performance.py": "b" * 64}, "inputs": dict.fromkeys(capture.INPUTS, "c" * 64),
            "version_tuple": {"wire": 1}, "fresh_target": True, "build_argv": capture.BUILD,
            "workload": "ptap", "machine": self.measurement["machine"], "artifacts": artifacts,
            "reservation": {"token": "capture-test", "owner": owner}}
        path = f.root / "capture.json"
        path.write_text(store.canonical_json(self.record))
        with closing(store.connect(f.database)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            fleet.reserve(db, "capture-test", owner, {"validator": 1}, authority=f.owner)
            fleet.release(db, "capture-test", owner, {"stopped": True, "evidence": "trusted fixture census"})
            store.record_event(db, "epoch", f.epoch, "epoch-performance-capture-started", {
                "token": "capture-test", "owner": owner, "classification_digest": flow.digest(self.classification),
                "boundary_digest": self.state["boundary_digest"], "output": str(f.root)})
            self.checksum = store.register_artifact(db, path, "application/json")
            store.record_event(db, "epoch", f.epoch, flow.CAPTURE, {"digest": self.checksum,
                "classification_digest": flow.digest(self.classification), "boundary_digest": self.state["boundary_digest"]})

    def authorize(self, classification=None):
        f = self.fixture
        return flow.authorize(f.database, f.epoch, f.review_id, f.repo,
            self.classification if classification is None else classification, self.checksum, **f.scope)

    def test_one_exact_review_preserves_history_and_full_original_evidence(self):
        f = self.fixture
        before = f.history()
        result = self.authorize()
        self.assertEqual(result, self.authorize())
        self.assertEqual(before, f.history())
        with closing(store.connect(f.database)) as db, db:
            value = flow.ticket(db, f.epoch)
            original = json.loads(self.state["review"]["job_json"])
            self.assertEqual(value["next_review"]["evidence"][:-1], original["evidence"])
            payload = json.loads(evidence.decode_attachment(value["evidence"][0])[1])
            self.assertEqual(payload["original_review"], json.loads(self.state["review"]["result_json"]))
            self.assertEqual(payload["measurement"], self.measurement)
            lanes.resume_lane(db, "a", 1, f.owner)
            self.assertTrue(flow.can_resume(db, f.epoch, f.build_id))
        semantic.enqueue(f.database, "drk-wave", value["next_review"], **f.scope)
        semantic.enqueue(f.database, "drk-wave", value["next_review"], **f.scope)
        with closing(store.connect(f.database)) as db:
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (result["review_id"],)).fetchone()[0], "queued")
            with self.assertRaisesRegex(ValueError, "consumed"):
                flow.checked(db, value)
            self.assertEqual(dict(db.execute("SELECT * FROM jobs WHERE id=?", (f.review_id,)).fetchone()), self.state["review"])
        self.assertEqual(before, f.history())

    def test_rejects_unclassified_changed_authority_target_and_workloads(self):
        for field, replacement in (("findings", []), ("scope", {**self.fixture.scope, "authority": "other"}),
                ("review_digest", "f" * 64), ("target", "f" * 40), ("tree", "f" * 40)):
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.authorize({**self.classification, field: replacement})
        for change in ({"decision": "semantic-defect"}, {"workloads": ["p32"]}, {"finding_digest": "d" * 64}):
            value = copy.deepcopy(self.classification)
            value["findings"][0].update(change)
            with self.assertRaises(ValueError):
                self.authorize(value)

    def test_changed_report_or_missing_capture_event_never_authorizes(self):
        f = self.fixture
        with self.assertRaisesRegex(ValueError, "trusted capture completion"):
            flow.authorize(f.database, f.epoch, f.review_id, f.repo, self.classification, "f" * 64, **f.scope)
        path = self.record["artifacts"]["report"]["path"]
        from pathlib import Path
        Path(path).write_text("{}")
        with self.assertRaisesRegex(ValueError, "artifact changed"):
            self.authorize()

    def test_report_rejects_wrong_tree_build_or_incomplete_measurements(self):
        for key, replacement in (("fresh_target", False), ("build_argv", ["cargo", "check"]),
                ("source", {**self.record["source"], "tree": "f" * 40}), ("version_tuple", {}), ("inputs", {})):
            with self.subTest(key=key), self.assertRaises(ValueError):
                capture.verify({**self.record, key: replacement})
        from pathlib import Path
        for change in ({"checked_production_equivalent": False}, {"samples": 0}, {"counters": {}}, {"transition": {"samples": 19}}):
            measured = copy.deepcopy(self.measurement)
            measured["workloads"]["payment_tap"].update(change)
            path = Path(self.record["artifacts"]["report"]["path"])
            path.write_text(store.canonical_json(measured))
            value = {**self.record, "artifacts": {**self.record["artifacts"], "report": reports.describe(path)}}
            with self.assertRaisesRegex(ValueError, "equivalence"):
                capture.verify(value)
        measured = copy.deepcopy(self.measurement)
        measured["artifact"]["instrumentation"] = "none"
        path.write_text(store.canonical_json(measured))
        with self.assertRaisesRegex(ValueError, "freshly built"):
            capture.verify({**self.record, "artifacts": {**self.record["artifacts"], "report": reports.describe(path)}})

    def test_capture_rejects_changed_boundary_before_spending_validator(self):
        f = self.fixture
        slot = f.root / "slot"
        slot.mkdir()
        with closing(store.connect(f.database)) as db:
            before = fleet.records(db)
        with mock.patch.object(capture, "tooling", return_value={}), self.assertRaises(ValueError):
            capture.capture(f.database, f.epoch, f.review_id, f.repo, f.root / "new-capture",
                {**self.classification, "target": "e" * 40}, workflow="a" * 40, slot=slot, **f.scope)
        with closing(store.connect(f.database)) as db:
            self.assertEqual(before, fleet.records(db))

    def test_completed_repair_phase_resumes_same_target_without_repeating_checks(self):
        f = self.fixture
        with closing(store.connect(f.database)) as db, db:
            manifest = f.root / "completed-repair.json"
            manifest.write_text('{}')
            checksum = store.register_artifact(db, manifest, "application/json")
            prior = {"manifest_digest": checksum, "review_id": "old-review", "failed_build_id": "old-build"}
            store.record_event(db, "epoch", f.epoch, "epoch-repair-admitted", prior)
            lanes.resume_lane(db, "a", 1, f.owner)
            lanes.set_phase(db, "a", 1, "repairing", f.owner)
            lanes.pause_lane(db, "a", 1, "exact-target performance evidence", f.owner)
            with self.assertRaisesRegex(ValueError, "quiescent"):
                flow.boundary(db, f.epoch, f.review_id, f.scope, paused=True)
            store.record_event(db, "epoch", f.epoch, "epoch-repair-applied",
                {**prior, "replacements": [{"old": "old-candidate", "new": f.candidate}]})
            store.record_event(db, "epoch", f.epoch, "review-boundary-retained", {"digest": self.state["boundary_digest"]})
        before, stages = f.history(), list(f.stages)
        result = self.authorize()
        with closing(store.connect(f.database)) as db, db:
            lanes.resume_lane(db, "a", 1, f.owner)
            unrelated = {**f.review_job, "job_id": "later-review"}
            self.assertIsNone(flow.review_authorization(db, unrelated))
        self.assertEqual(f.controller.tick()["status"], "build")
        rebuilt = f.build(3)
        self.assertEqual(rebuilt["status"], "waiting-review", rebuilt["reason"])
        self.assertEqual(stages, f.stages)
        f.finish_review(result["review_id"], "approve")
        completed = f.build(4)
        self.assertEqual(completed["status"], "ready", completed["reason"])
        self.assertEqual(completed["production_gate_count"], 1)
        self.assertEqual(before, f.history())

    def test_metered_capture_retains_uncertain_resources_and_cleans_only_success(self):
        from pathlib import Path
        f = self.fixture
        slot = f.root / "slot"
        slot.mkdir()
        original_git = capture.git
        destination = (f.root / "successful-capture").resolve()
        commands = []

        def fake_git(repo, *args):
            if Path(repo) == destination / "source":
                return {("rev-parse", "HEAD"): self.classification["target"],
                        ("rev-parse", "HEAD^{tree}"): self.classification["tree"],
                        ("status", "--porcelain"): ""}[args]
            return original_git(repo, *args)

        def runner(command, **options):
            commands.append(command)
            if command[:3] == ["git", "worktree", "add"]:
                source = Path(command[4])
                source.mkdir()
                for name in capture.INPUTS:
                    path = source / name
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_text('{}')
            elif command == capture.BUILD:
                path = Path(options["env"]["CARGO_TARGET_DIR"]) / "release/runtime_perf"
                path.parent.mkdir()
                path.write_text("trusted fresh binary")
            elif "--source-root" in command:
                binary = Path(command[command.index("--binary") + 1])
                measured = copy.deepcopy(self.measurement)
                measured["artifact"].update(executable=str(binary), executable_sha256=store.sha256(binary))
                Path(command[-1]).write_text(store.canonical_json(measured))
            elif command[:3] == ["git", "worktree", "remove"]:
                capture.shutil.rmtree(command[3])
            else:
                self.fail(command)

        with mock.patch.object(capture, "tooling", return_value=self.record["tools"]), \
                mock.patch.object(capture, "version_tuple", return_value=self.record["version_tuple"]), \
                mock.patch.object(capture, "require_capacity"), mock.patch.object(capture, "git", side_effect=fake_git), \
                mock.patch.object(capture, "bounded_run", side_effect=runner):
            result = capture.capture(f.database, f.epoch, f.review_id, f.repo, destination,
                self.classification, workflow="a" * 40, slot=slot, **f.scope)
        self.assertEqual(result["status"], "captured")
        self.assertFalse((destination / "source").exists())
        self.assertFalse((destination / "build-target").exists())
        self.assertTrue((destination / "runtime_perf").is_file())
        with closing(store.connect(f.database)) as db:
            record = flow.capture_record(db, f.epoch, result["capture_digest"], self.state, self.classification)
            self.assertEqual(record["artifacts"]["executable"]["path"], str(destination / "runtime_perf"))
        with mock.patch.object(capture, "tooling", return_value=self.record["tools"]), \
                mock.patch.object(capture, "require_capacity", side_effect=capture.OperationalFailure("capacity", [], "fixture")), \
                self.assertRaises(capture.OperationalFailure):
            capture.capture(f.database, f.epoch, f.review_id, f.repo, f.root / "uncertain-capture",
                self.classification, workflow="a" * 40, slot=slot, **f.scope)
        with closing(store.connect(f.database)) as db:
            self.assertEqual(len(fleet.active(db)), 1)
            self.assertTrue(db.execute("SELECT 1 FROM events WHERE event_type='epoch-performance-cleanup-pending'").fetchone())


if __name__ == "__main__":
    unittest.main()
