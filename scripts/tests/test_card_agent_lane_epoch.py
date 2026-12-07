"""The lane poller advances durable phases without owning execution processes."""

from contextlib import closing
import json
import unittest
from unittest import mock

from card_agent_fixtures import LANE_PUBLICATION as fixtures
import card_agent_lane_epoch as progression
import card_agent_lanes as lanes
import card_agent_store as store


class LaneEpochTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.LaneFreezeTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo = self.fixture.db, self.fixture.fixture.repo
        self.root, self.base, self.owner = self.fixture.root, self.fixture.base, self.fixture.owner
        self.controller = progression.LaneEpoch(self.db, "a", 1, self.owner, self.repo,
            self.root / "controller", {"workflow": "test"}, 4)

    def test_repeated_poll_requests_same_build_and_never_refreezes(self):
        first = self.controller.tick()
        self.assertEqual(first["status"], "build", first)
        self.assertEqual(first["build"]["current_main"], self.base)
        self.assertEqual(first["build"]["review_timeout"], 0)
        self.assertEqual(self.controller.tick(), first)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM epochs").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts").fetchone()[0], 0)

    def test_owned_editor_drains_before_freeze_without_waiting_for_peer(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='leased',worker='active' WHERE id=?", (self.fixture.job_id,))
        self.assertEqual(self.controller.tick()["status"], "waiting-cohort")
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='verified-candidate',worker=NULL WHERE id=?", (self.fixture.job_id,))
            lanes.pause_lane(db, "b", 1, "peer foundation needs owner", self.owner)
        self.assertEqual(self.controller.tick()["status"], "build")

    def test_pending_semantic_review_does_not_request_another_builder_or_attempt(self):
        first = self.controller.tick()
        with mock.patch.object(progression.builder, "materialize_snapshots"):
            report = progression.builder.build_epoch(self.db, first["epoch_id"], self.root / "integration",
                "card-agent/epoch-lane-poll", self.root / "build.json", repo=self.repo, current_main=self.base,
                review_timeout=0, stage_runner=lambda command, cwd, log, stage: {"stage": stage, "status": "passed"})
        self.assertEqual(report["status"], "waiting-review", report["reason"])
        state = self.controller.tick()
        self.assertEqual(state["status"], "waiting-review", state)
        with closing(store.connect(self.db)) as db, db:
            retained = db.execute("SELECT * FROM jobs WHERE id=?", (state["job_id"],)).fetchone()
            previous = json.loads(retained["job_json"])
            previous.update(job_id="zz-other-review-boundary", base_ref=self.base)
            db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                "VALUES(?,?,'semantic-review','D',5,'reviewed',?,?,?)",
                (previous["job_id"], retained["wave_id"], store.canonical_json(previous), retained["created_at"], store.now()))
            lanes.bind_jobs(db, "a", 1, [previous["job_id"]], self.owner, role="review")
        self.assertEqual(self.controller.tick(), state)
        restarted = progression.LaneEpoch(self.db, "a", 1, self.owner, self.repo,
            self.root / "controller", {"workflow": "test"}, 4)
        self.assertEqual(restarted.tick(), state)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM epoch_builds").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE kind='semantic-review'").fetchone()[0], 2)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts").fetchone()[0], 0)

    def test_unknown_build_failure_pauses_only_its_lane(self):
        first = self.controller.tick()
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO epoch_builds(id,epoch_id,build_number,status,executor,branch,worktree,frozen_base,"
                "failure_reason,started_at,updated_at) VALUES('failure',?,1,'failed','test','test','test',?,'exact gate failed',?,?)",
                (first["epoch_id"], self.base, store.now(), store.now()))
        state = self.controller.tick()
        self.assertEqual(state["status"], "paused", state)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "a")["pause_reason"], "exact gate failed")
            self.assertEqual(lanes.lane(db, "b")["pause_reason"], "")
            self.assertEqual(db.execute("SELECT leasing_paused FROM queue_control").fetchone()[0], 0)

    def test_stale_controller_does_not_change_new_generation(self):
        with closing(store.connect(self.db)) as db, db:
            lanes.pause_lane(db, "a", 1, "explicit stop", self.owner)
            lanes.fence_lane(db, "a", 1, "stopped while drained", self.owner)
            before = lanes.lane(db, "a")
        self.assertEqual(self.controller.tick()["status"], "stale")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "a"), before)

    def test_minimum_cohort_is_explicit_and_never_mints_budget(self):
        controller = progression.LaneEpoch(self.db, "a", 1, self.owner, self.repo,
            self.root / "controller", {"workflow": "test"}, 4, ready_min_cards=2)
        result = controller.tick()
        self.assertEqual(result["status"], "waiting-cohort")
        self.assertEqual((result["ready_cards"], result["target_cards"]), (1, 2))
        with self.assertRaises(ValueError):
            progression.LaneEpoch(self.db, "a", 1, self.owner, self.repo, self.root, {"workflow": "test"}, 4, ready_min_cards=5)

    def test_exhausted_nonempty_cohort_freezes_below_preferred_target(self):
        with closing(store.connect(self.db)) as db, db:
            store.record_event(db, "lane", "a", "lane-admission-closed", {"generation": 1, "reason": "no remaining source"})
        controller = progression.LaneEpoch(self.db, "a", 1, self.owner, self.repo,
            self.root / "controller", {"workflow": "test"}, 4, ready_min_cards=2)
        self.assertEqual(controller.tick()["status"], "build")

    def test_collected_review_must_admit_before_atomic_freeze(self):
        fixture = self.fixture.fixture
        plan = fixture.plan(fixture.second, "a")
        fixture.finish(plan)
        self.assertEqual(self.controller.tick()["status"], "waiting-cohort")
        with self.assertRaisesRegex(ValueError, "retained work or intake"):
            self.fixture.freeze()
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM epochs").fetchone()[0], 0)

    def test_review_arriving_after_readiness_check_defers_freeze_without_pausing(self):
        fixture = self.fixture.fixture
        original = progression.epoch_api.freeze_epoch
        def arrival(*args, **kwargs):
            fixture.plan(fixture.second, "a")
            return original(*args, **kwargs)
        with mock.patch.object(progression.epoch_api, "freeze_epoch", side_effect=arrival):
            result = self.controller.tick()
        self.assertEqual(result["status"], "waiting-cohort", result)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM epochs").fetchone()[0], 0)
            self.assertEqual(lanes.lane(db, "a")["pause_reason"], "")


class LaneEpochReadyTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.LanePublicationTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo, self.root = self.fixture.db, self.fixture.repo, self.fixture.root
        self.owner, self.base = self.fixture.owner, self.fixture.base
        self.controller = progression.LaneEpoch(self.db, "a", 1, self.owner, self.repo,
            self.root / "controller", {"workflow": "trusted-fixture"}, 4)

    def test_ready_build_drains_before_readiness_then_holds_published_generation(self):
        with closing(store.connect(self.db)) as db, db:
            review_id = self.fixture.fixture.report()["semantic_reviews"][0]["job_id"]
            plan = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (review_id,)).fetchone()[0])
            plan["job_id"] = "speculative-review"
            db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                       "VALUES(?,'drk-wave','semantic-review','D',5,'queued',?,?,?)",
                       (plan["job_id"], store.canonical_json(plan), store.now(), store.now()))
            lanes.bind_jobs(db, "a", 1, [plan["job_id"]], self.owner, role="review")
            db.execute("UPDATE jobs SET status='leased',worker='still-reviewing' WHERE id=?", (plan["job_id"],))
        self.assertEqual(self.controller.tick()["status"], "draining")
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='reviewed',worker=NULL WHERE id='speculative-review'")
        self.assertEqual(self.controller.tick()["status"], "ready-publication")
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE pipeline_lanes SET phase='published' WHERE id='a'")
            before = [tuple(row) for row in db.execute("SELECT * FROM lane_jobs ORDER BY job_id")]
        self.assertEqual(self.controller.tick()["status"], "published")
        with closing(store.connect(self.db)) as db:
            self.assertEqual([tuple(row) for row in db.execute("SELECT * FROM lane_jobs ORDER BY job_id")], before)
            self.assertEqual(lanes.lane(db, "a")["generation"], 1)

    def test_reconciliation_build_uses_recorded_main_and_retains_lane_pin(self):
        from card_agent_lane_publication import begin_reconciliation
        self.assertEqual(self.controller.tick()["status"], "ready-publication")
        with closing(store.connect(self.db)) as db:
            begin_reconciliation(db, "a", 1, "f" * 40, self.owner)
        result = self.controller.tick()
        self.assertEqual(result["status"], "build", result)
        self.assertEqual(result["build"]["current_main"], "f" * 40)
        self.assertEqual(self.controller.tick(), result)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "a")["base_commit"], self.base)
            self.assertEqual(db.execute("SELECT status FROM epochs WHERE id=?", (self.fixture.epoch_id,)).fetchone()[0], "frozen")


class LaneEpochRepairTests(unittest.TestCase):
    def test_checked_supervisor_admits_while_peer_retains_blocked_repair(self):
        from test_card_agent_lane_repair import LaneRepairTests
        fixture = LaneRepairTests()
        fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        with closing(store.connect(fixture.db)) as db:
            before = [tuple(row) for row in db.execute("SELECT a.* FROM attempts a JOIN lane_jobs m ON m.job_id=a.job_id "
                                                     "WHERE m.lane_id='a' ORDER BY a.id")]
        controller = progression.LaneEpoch(fixture.db, "b", 1, fixture.owner, fixture.repo,
            fixture.root / "b-controller", {"prompt": "test"}, 4)
        # This inherited disposable fixture uses cards/*.txt rather than the
        # production card tree; retain its existing path-grammar-only seam.
        with mock.patch("card_agent_supervisor_contract.allowed_path", return_value=True):
            result = controller.tick()
        self.assertEqual(result["status"], "waiting-repair", result)
        self.assertIn(result["repair"]["status"], {"admitted", "already-admitted"})
        again = controller.tick()
        self.assertEqual(again["status"], "waiting-repair", again)
        with closing(store.connect(fixture.db)) as db:
            self.assertEqual([tuple(row) for row in db.execute("SELECT a.* FROM attempts a JOIN lane_jobs m ON m.job_id=a.job_id "
                                                             "WHERE m.lane_id='a' ORDER BY a.id")], before)
            self.assertEqual(lanes.lane(db, "a")["pause_reason"], "")
