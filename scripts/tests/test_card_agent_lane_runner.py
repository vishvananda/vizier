"""Run the parent against real retained proofs and a disposable Git remote."""

from contextlib import closing
import importlib
import json
import subprocess
import unittest

from card_agent_fixtures import LANE_PUBLICATION as publication_tests
import card_agent_lanes as lanes
import card_agent_store as store
from card_agent_lane_runner import Parent
from card_agent_lane_epoch import LaneEpoch


class IdlePump:
    def __init__(self, *args, **kwargs):
        self.closed = False

    def tick(self):
        pass

    def close_claims(self):
        self.closed = True


class LaneRunnerTests(unittest.TestCase):
    def setUp(self):
        self.fixture = publication_tests.LanePublicationTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.children = []
        self.addCleanup(self.cleanup)
        self.db, self.root = self.fixture.db, self.fixture.root
        with closing(store.connect(self.db)) as db, db:
            workflows = json.loads(db.execute("SELECT workflow_versions_json FROM epochs WHERE id=?",
                                             (self.fixture.epoch_id,)).fetchone()[0])
            db.execute("UPDATE canary_runs SET config_json=? WHERE id=?",
                       (json.dumps({"workers": 6, "validators": 2, "max_cards": 12,
                                    "workflow_versions": workflows}), self.fixture.owner))

    def cleanup(self):
        for process in self.children:
            if process.poll() is None:
                process.terminate()
            process.communicate(timeout=10)

    def start(self, command):
        process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        self.children.append(process)
        return process

    def parent(self, **kwargs):
        return Parent(self.db, self.fixture.owner, self.fixture.repo, self.root / "lane-state",
                      self.root / "slots", self.fixture.fixture.ledger, self.start,
                      dispatcher_factory=IdlePump, **kwargs)

    def test_blocked_peer_does_not_prevent_actual_subprocess_publication(self):
        class BrokenEpoch:
            def tick(self):
                raise ValueError("foundation allowance exhausted")

        def epoch(*args, **kwargs):
            return BrokenEpoch() if args[1] == "b" else LaneEpoch(*args, **kwargs)

        parent = self.parent(publish=True, epoch_factory=epoch)
        initial = parent.tick()
        self.assertEqual(initial["lanes"]["b"]["status"], "paused")
        self.assertEqual(len(parent.tasks), 1)
        with closing(store.connect(self.db)) as db:
            self.assertFalse(store.leasing_paused(db))
            self.assertIn(lanes.lane(db, "a")["phase"], {"ready", "publishing", "published"})
        self.assertIn("--prepare", self.children[0].args)
        for child in self.children:
            output, _ = child.communicate(timeout=20)
            self.assertEqual(child.returncode, 0, output)
        parent.tick()
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "a")["phase"], "published")
            self.assertEqual(lanes.lane(db, "b")["base_commit"], self.fixture.base)
            self.assertEqual(lanes.lane(db, "b")["generation"], 1)
            self.assertEqual(lanes.lane(db, "b")["pause_reason"], "foundation allowance exhausted")
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.fixture.job_id,)).fetchone()[0],
                             "promoted")
            self.assertEqual(db.execute("SELECT current_base FROM canary_runs WHERE id=?", (self.fixture.owner,)).fetchone()[0],
                             self.fixture.target)
        self.assertEqual(self.fixture.fixture.tip(), self.fixture.target)

    def test_build_processes_share_one_slot_and_survive_peer_pause(self):
        class BuildEpoch:
            def __init__(self, lane_id):
                self.lane_id = lane_id

            def tick(self):
                return {"status": "build", "build": {"epoch_id": "fixture-epoch", "current_main": "a" * 40,
                        "review_timeout": 0, "request_key": self.lane_id}}

        parent = self.parent(epoch_factory=lambda *args, **kwargs: BuildEpoch(args[1]))
        commands = []
        def held(command):
            commands.append(command)
            return self.start(("sleep", "20"))
        parent.start = held
        parent.tick()
        self.assertEqual(len(parent.tasks), 1)
        self.assertEqual(len(commands), 1)
        parser = importlib.import_module("card-agent-epoch-build").argument_parser()
        args = parser.parse_args(commands[0][2:])
        self.assertEqual(args.command, "build")
        self.assertEqual(args.review_timeout, 0)
        with closing(store.connect(self.db)) as db, db:
            lanes.pause_lane(db, "b", 1, "retained failure", self.fixture.owner)
        parent.tick()
        self.assertEqual(len(commands), 1)
        self.assertIsNone(self.children[0].poll())

    def test_publication_is_opt_in_and_accepted_cohort_keeps_claims(self):
        parent = self.parent()
        parent.tick()
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "a")["phase"], "ready")
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.fixture.job_id,)).fetchone()[0],
                             "verified-candidate")
            self.assertGreater(db.execute("SELECT COUNT(*) FROM claims WHERE job_id=?", (self.fixture.job_id,)).fetchone()[0], 0)
        self.assertEqual(self.children, [])

    def test_shared_launcher_keeps_two_editors_alive_when_one_lane_pauses(self):
        from test_card_agent_lane_dispatch import LaneDispatchTests
        fixture = LaneDispatchTests()
        fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        commands = []
        def held(command):
            commands.append(command)
            return self.start(("sleep", "20"))
        parent = Parent(fixture.db, fixture.owner, fixture.fixture.repo, self.root / "edit-state",
                        self.root / "slots", self.fixture.fixture.ledger, held)
        parent.launch_editors()
        self.assertEqual(set(parent.editors), set(fixture.jobs.values()))
        self.assertEqual(len(commands), 2)
        self.assertEqual({command[command.index("--lane-id") + 1] for command in commands}, {"a", "b"})
        with closing(store.connect(fixture.db)) as db, db:
            lanes.pause_lane(db, "a", 1, "retained semantic failure", fixture.owner)
        parent.poll_children()
        parent.launch_editors()
        self.assertEqual(len(commands), 2)
        self.assertTrue(all(child.poll() is None for child in self.children))


if __name__ == "__main__":
    unittest.main()
