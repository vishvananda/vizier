"""Pre-review captures reuse exact reports, not editor attempts or review overrides."""
from contextlib import closing
import copy
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

import card_agent_epoch_performance_initial as initial
import card_agent_epoch_performance_capture as producer
import card_agent_lanes as lanes
import card_agent_review_evidence as evidence
import card_agent_semantic_gate as semantic
import card_agent_store as store
import test_card_agent_epoch_performance as fixtures
from test_card_agent_epoch_build import builder


class InitialCaptureTests(unittest.TestCase):
    def setUp(self):
        self.evidence_fixture = fixtures.PerformanceTests()
        self.evidence_fixture.setUp()
        self.addCleanup(self.evidence_fixture.doCleanups)
        f = self.fixture = self.evidence_fixture.fixture
        self.repo = (f.root / "owned-integration").resolve()
        self.target = self.evidence_fixture.classification["target"]
        subprocess.run(["git", "worktree", "add", "--detach", str(self.repo), self.target], cwd=f.repo,
                       check=True, capture_output=True)
        (self.repo / "target").mkdir()
        with closing(store.connect(f.database)) as db, db:
            lanes.resume_lane(db, "a", 1, f.owner)
            assignment = copy.deepcopy(f.job)
            assignment["evidence"]["performance_workloads"] = ["ptap"]
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(assignment), f.job["job_id"]))
            db.execute("UPDATE epoch_builds SET status='building',worktree=? WHERE id=?", (str(self.repo), f.build_id))
        self.contexts, self.epoch = builder.epoch_context(f.database, f.epoch)
        self.checkpoint = self.evidence_fixture.state["checkpoint"]
        self.base, self.stages = self.checkpoint["publication_base"], self.checkpoint["stages"]
        self.calls = []

    def produce(self, repo, output, binding, **options):
        self.calls.append(binding)
        self.assertEqual(Path(repo), self.repo)
        self.assertTrue((self.repo / "target/.card-agent-check.lock").exists())
        record = copy.deepcopy(self.evidence_fixture.record)
        record.update(classification=binding, boundary_digest=options["boundary_digest"],
                      reservation=options["reservation"], workflow=options["workflow"])
        record["source"] = {"revision": binding["target"], "tree": binding["tree"], "dirty": False}
        output.mkdir(parents=True)
        report = json.loads(Path(record["artifacts"]["report"]["path"]).read_text())
        report["source"] = {"revision": binding["target"], "dirty": False}
        report_path = output / "performance.json"
        report_path.write_text(store.canonical_json(report))
        record["artifacts"]["report"] = producer.reports.describe(report_path)
        path = output / "capture.json"
        path.write_text(store.canonical_json(record))
        return record, path

    def ensure(self):
        return initial.ensure(self.fixture.database, self.epoch, self.contexts, self.repo,
                              self.base, self.target, self.stages)

    def test_same_target_reuses_capture_across_build_resume_with_candidate_history(self):
        f = self.fixture
        before = f.history()
        with mock.patch.object(producer, "tooling", return_value={}), mock.patch.object(producer, "measure", side_effect=self.produce):
            first = self.ensure()
            with closing(store.connect(f.database)) as db, db:
                db.execute("UPDATE epoch_builds SET executor='resumed-executor' WHERE id=?", (f.build_id,))
            self.assertEqual(self.ensure(), first)
            with mock.patch.object(semantic, "require_review", return_value={}) as review, \
                    mock.patch.object(evidence, "epoch_items", return_value=[{"label": "candidate-only-history"}]):
                semantic.review_epoch(f.database, self.epoch, self.contexts, self.repo, self.base, self.stages, timeout=0)
            supplied = review.call_args.kwargs["retained_evidence"]
            self.assertEqual(supplied[0], {"label": "candidate-only-history"})
            self.assertEqual(supplied[1]["label"], initial.LABEL)
            payload = json.loads(evidence.decode_attachment(supplied[1])[1])
            self.assertTrue(payload["measurement"]["workloads"]["payment_tap"]["checked_production_equivalent"])
            self.assertEqual(len(self.calls), 1)
        self.assertEqual(before, f.history())
        with closing(store.connect(f.database)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type=?", (initial.STARTED,)).fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='reserved' AND entity_type='fleet-resource'").fetchone()[0], 1)

    def test_failed_capture_is_operational_and_never_retries_or_creates_editor(self):
        f = self.fixture
        before = f.history()
        with closing(store.connect(f.database)) as db:
            jobs_before = [dict(r) for r in db.execute("SELECT * FROM jobs ORDER BY id")]
        with mock.patch.object(producer, "tooling", return_value={}), \
                mock.patch.object(producer, "measure", side_effect=ValueError("missing exact counters")) as measure:
            for _ in range(2):
                with self.assertRaisesRegex(initial.OperationalFailure, "operational:performance-capture-recovery"):
                    self.ensure()
            self.assertEqual(measure.call_count, 1)
        self.assertEqual(before, f.history())
        with closing(store.connect(f.database)) as db:
            self.assertEqual(jobs_before, [dict(r) for r in db.execute("SELECT * FROM jobs ORDER BY id")])
            self.assertTrue(db.execute("SELECT 1 FROM events WHERE event_type=?", (initial.FAILED,)).fetchone())
            self.assertFalse(db.execute("SELECT 1 FROM events WHERE event_type='epoch-repair-admitted'").fetchone())

    def test_changed_artifact_or_target_cannot_reuse_old_measurement(self):
        f = self.fixture
        with mock.patch.object(producer, "tooling", return_value={}), mock.patch.object(producer, "measure", side_effect=self.produce):
            record = self.ensure()
        with closing(store.connect(f.database)) as db:
            changed = {**record["classification"], "target": "f" * 40}
            self.assertIsNone(initial.retained(db, f.epoch, changed))
        Path(record["artifacts"]["report"]["path"]).write_text("{}")
        with self.assertRaisesRegex(initial.OperationalFailure, "artifact changed"):
            self.ensure()

    def test_new_passed_target_requires_distinct_capture_preserving_old_receipt(self):
        with mock.patch.object(producer, "tooling", return_value={}), mock.patch.object(producer, "measure", side_effect=self.produce):
            first = self.ensure()
            (self.repo / "new-integration.txt").write_text("new integrated target\n")
            subprocess.run(["git", "add", "new-integration.txt"], cwd=self.repo, check=True)
            subprocess.run(["git", "commit", "-qm", "New passed test boundary"], cwd=self.repo, check=True)
            self.target = semantic.git(self.repo, "rev-parse", "HEAD")
            updated = {**self.checkpoint, "target": self.target, "tree": semantic.git(self.repo, "rev-parse", "HEAD^{tree}")}
            path = self.fixture.root / "new-passed-checkpoint.json"
            path.write_text(store.canonical_json(updated))
            with closing(store.connect(self.fixture.database)) as db, db:
                checksum = store.register_artifact(db, path, "application/json")
                store.record_event(db, "epoch", self.fixture.epoch, "review-boundary-retained", {"digest": checksum})
            second = self.ensure()
            self.assertNotEqual(first["source"], second["source"])
            self.assertEqual(len(self.calls), 2)
            self.assertEqual(self.ensure(), second)
        with closing(store.connect(self.fixture.database)) as db:
            self.assertEqual(initial.retained(db, self.fixture.epoch, first["classification"]), first)

    def test_undeclared_workload_and_inactive_or_paused_build_never_capture(self):
        with mock.patch.object(producer, "measure") as measure:
            plain = copy.deepcopy(self.contexts)
            plain[0]["job"]["evidence"]["performance_workloads"] = []
            with self.assertRaisesRegex(initial.OperationalFailure, "omitted"):
                initial.ensure(self.fixture.database, self.epoch, plain, self.repo, self.base, self.target, self.stages)
            with closing(store.connect(self.fixture.database)) as db, db:
                db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(plain[0]["job"]),
                           self.fixture.job["job_id"]))
            self.assertIsNone(initial.ensure(self.fixture.database, self.epoch, plain, self.repo,
                                            self.base, self.target, self.stages))
            with closing(store.connect(self.fixture.database)) as db, db:
                db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(self.contexts[0]["job"]),
                           self.fixture.job["job_id"]))
                lanes.pause_lane(db, "a", 1, "freeze", self.fixture.owner)
            with self.assertRaises(initial.OperationalFailure):
                self.ensure()
            measure.assert_not_called()

    def test_prestart_tooling_and_stale_ticket_fail_operational_without_editor_work(self):
        before = self.fixture.history()
        with mock.patch.object(producer, "tooling", side_effect=ValueError("missing trusted tools")), \
                self.assertRaisesRegex(initial.OperationalFailure, "missing trusted tools"):
            self.ensure()
        import card_agent_epoch_performance as continuation
        stale = {"state": {**self.evidence_fixture.state,
                          "checkpoint": {**self.checkpoint, "target": "e" * 40}}}
        with mock.patch.object(continuation, "ticket", return_value=stale), \
                mock.patch.object(producer, "measure") as measure, \
                self.assertRaisesRegex(initial.OperationalFailure, "stale performance continuation"):
            self.ensure()
        measure.assert_not_called()
        self.assertEqual(before, self.fixture.history())


class InputProvenanceTests(unittest.TestCase):
    def test_versions_are_actual_source_constants_not_policy_baselines(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            source = root / "crates/example/src/lib.rs"
            source.parent.mkdir(parents=True)
            source.write_text("pub const EXAMPLE_SCHEMA_VERSION: u32 = 9;\n")
            policy = root / "policy/compatibility-versions.json"
            policy.parent.mkdir()
            policy.write_text(json.dumps({"boundaries": [{"id": "example", "path": "crates/example/src/lib.rs",
                "constant": "EXAMPLE_SCHEMA_VERSION", "baseline": 1}]}))
            version = producer.version_tuple(root)["example"]
            self.assertEqual(version["value"], 9)
            self.assertEqual(version["source_sha256"], hashlib.sha256(source.read_bytes()).hexdigest())
