"""Third-lane bootstrap uses real source publication and ordinary shared leases."""

from contextlib import closing
from concurrent.futures import ThreadPoolExecutor
import copy
import gzip
import hashlib
import json
from types import SimpleNamespace
from pathlib import Path
import tempfile
import threading
import unittest
from unittest import mock

import test_card_agent_catalog_publication as fixtures
import test_card_agent_lane_source_admission as source_tests
import test_card_agent_lane_packet_admission as packet_tests
import card_agent_lane_expansion as expansion
from card_agent_lane_expansion import sources, packets, lanes, store, continuation
from test_card_agent_staging import coordinator


def twelve_card_sources():
    packed, files = source_tests.source_files()
    cards = [json.loads(line) for line in gzip.decompress(packed).splitlines()]
    cards += [{**cards[0], "oracle_id": f"30000000-0000-4000-8000-{index:012d}", "id": f"printing-{index}",
               "name": f"Card {index}", "collector_number": str(index)} for index in range(9, 13)]
    packed = gzip.compress("".join(json.dumps(card) + "\n" for card in cards).encode(), mtime=0)
    checksum = hashlib.sha256(packed).hexdigest()
    files["research/snapshot-manifest.json"] = json.dumps({"entries": {
        "default_cards": {"sha256": checksum, "updated_at": source_tests.SNAPSHOT_UPDATED_AT}, "oracle_cards": {"sha256": "a" * 64}}})
    path = "fixtures/card-support/TST/collection.json"
    files[path] = json.dumps({**json.loads(files[path]), "oracle_card_count": 12, "membership_source_sha256": checksum})
    files["fixtures/cards/sets/TST/candidates.jsonl"] = "".join(json.dumps(card) + "\n" for card in cards)
    files["fixtures/cards/sets/TST/audit.json"] = json.dumps({"schema_version": 3, "cards": [
        {"oracle_id": card["oracle_id"], "name": card["name"], "status": "parsed", "blockers": []} for card in cards]})
    return packed, files


class LaneExpansionTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.CatalogPublicationTests()
        with mock.patch.object(fixtures, "source_files", side_effect=twelve_card_sources):
            self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        fixture = self.fixture
        self.db, self.repo, self.root, self.owner = fixture.db, fixture.repo, fixture.root, fixture.authority
        self.snapshot = fixture.snapshot
        prepared = fixture.ready()
        fixture.publish(prepared)
        self.catalog_id = prepared["catalog_id"]
        approved = {"sets": ["TST"], "job_ids": ["tst-parsed-01"], "max_cards": 4,
                    "approved_by": "fixture-owner", "reason": "Admit the first exact source packet"}
        sources.apply(self.db, sources.plan(self.db, self.repo, self.snapshot,
            lane_id="a", generation=1, authority=self.owner, approval=approved))
        self.approval = {"sets": ["TST"], "max_cards": 4, "approved_by": "fixture-owner",
                         "reason": "Approve expansion from two to three lanes with four disjoint cards"}
        # Real source publication/authority is retained. Only the preexisting
        # executor-upgrade chain is a fixture boundary, independently tested by
        # LaneUpgradeTests; the exact real checkout checks remain active here.
        root = mock.patch.object(expansion, "ROOT", fixture.executor)
        root.start()
        self.addCleanup(root.stop)
        chain = mock.patch.object(expansion.upgrade, "receipt_chain", return_value={"manifest_sha256": "f" * 64})
        self.chain = chain.start()
        self.addCleanup(chain.stop)

    def plan(self, **kwargs):
        return expansion.plan(self.db, self.repo, self.snapshot, lane_id=kwargs.get("lane_id", "c"),
            authority=self.owner, approval=kwargs.get("approval", self.approval), catalog_id=self.catalog_id, donor_lane="a")

    def state(self):
        with closing(store.connect(self.db)) as db:
            return sources.adoption.snapshot(db)

    def peer(self, count=1):
        adapter = source_tests.SourceAdmissionTests()
        adapter.db, adapter.repo, adapter.root, adapter.owner = self.db, self.repo, self.root, self.owner
        adapter.fixture = self.fixture.lane
        return adapter.peer(count)

    def old_rows(self):
        with closing(store.connect(self.db)) as db:
            return {table: [dict(row) for row in db.execute("SELECT * FROM " + table + " ORDER BY rowid")] for table in
                    ("canary_runs", "sources", "set_inventory", "card_identities", "card_sets", "jobs", "claims",
                     "attempts", "candidates", "validations", "planner_policy", "events")}, lanes.list_lanes(db)

    def test_third_lane_claim_start_and_validation_preserve_held_and_live_peers(self):
        self.peer()
        with closing(store.connect(self.db)) as db, db:
            lanes.pause_lane(db, "a", 2, "Hold existing cohort", self.owner)
        before, peer_lanes = self.old_rows()
        original = self.state()
        manifest = self.plan()
        self.assertEqual(self.state(), original)
        self.chain.assert_called()
        with closing(store.connect(self.db)) as db:
            allocated = continuation.budget(db, self.owner)["allocated_epochs"]
        result = expansion.apply(self.db, manifest)
        after, actual_lanes = self.old_rows()
        for table, rows in before.items():
            self.assertEqual(rows, after[table][:len(rows)], table)
        self.assertEqual(actual_lanes[:2], peer_lanes)
        self.assertEqual((result["generation"], result["card_count"], result["publication_credit"]), (1, 4, False))
        identity = result["job_ids"][0]
        from card_agent_lane_runner import Parent
        commands = []
        parent = Parent(self.db, self.owner, self.repo, self.root / "state", self.root / "slots",
                        self.fixture.ledger, lambda command: commands.append(command))
        self.assertEqual([lane["id"] for lane in parent.saved()], ["a", "b", "c"])
        parent.launch_editors()
        self.assertEqual(set(parent.editors), set(result["job_ids"]))
        job = coordinator.claim_job(self.db, "third-worker", None, 3600, authority=self.owner,
            lane_id="c", generation=1, job_ids=[identity], base_commit=self.fixture.target)
        self.assertIsNotNone(job)
        store.start_attempt(self.db, identity, "third-worker", "third-attempt", kind=job["job_kind"], base_commit=job["base_ref"])
        with closing(store.connect(self.db)) as db, db:
            # Seed only the model's candidate output; lease/fencing paths below
            # are the actual coordinator, not a fixture authority replacement.
            bundle = self.root / "third.bundle"
            fixtures.helpers.run(("git", "bundle", "create", str(bundle), "HEAD"), self.repo)
            candidate = {"base_commit": job["base_ref"], "commit": self.fixture.target,
                "tree": fixtures.publisher.git(self.repo, "rev-parse", self.fixture.target + "^{tree}"),
                "bundle_sha256": store.sha256(bundle), "bundle": str(bundle)}
            store.record_candidate(db, identity, "third-attempt", candidate)
            db.execute("UPDATE attempts SET stage='candidate',finished_at=? WHERE id='third-attempt'", (store.now(),))
            db.execute("UPDATE jobs SET status='candidate-unverified',candidate_json=?,worker=NULL,lease_expires_at=NULL WHERE id=?",
                       (store.canonical_json(candidate), identity))
        leased = coordinator.claim_validation(self.db, "third-validator", 600, authority=self.owner, lane_id="c", generation=1)
        self.assertEqual(leased["job"]["job_id"], identity)
        self.assertIsNotNone(leased["validation_id"])
        with closing(store.connect(self.db)) as db:
            self.assertEqual(continuation.budget(db, self.owner)["allocated_epochs"], allocated + 1)
            self.assertEqual(db.execute("SELECT lane_limit FROM pipeline_lane_policy").fetchone()[0], 3)
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id='peer-active'").fetchone()[0], "leased")
            self.assertEqual(packets._source_receipts(db, self.db, lanes.lane(db, "c"), ["TST"])[0]["manifest_sha256"], result["manifest_sha256"])
            self.assertFalse(db.execute("SELECT 1 FROM lane_publications WHERE lane_id='c'").fetchone())
        saved = self.state()
        self.assertEqual(expansion.apply(self.db, manifest)["status"], "already-admitted")
        self.assertEqual(self.state(), saved)

    def test_cap_identity_approval_and_executor_boundaries(self):
        before = self.state()
        for lane in ("a", "../c", ""):
            with self.subTest(lane=lane), self.assertRaises(ValueError):
                self.plan(lane_id=lane)
        with self.assertRaisesRegex(ValueError, "eight"):
            self.plan(approval={**self.approval, "max_cards": 12})
        self.chain.side_effect = ValueError("changed executor chain")
        with self.assertRaisesRegex(ValueError, "chain"):
            self.plan()
        self.chain.side_effect = None
        with mock.patch.object(expansion, "ROOT", self.repo), self.assertRaisesRegex(ValueError, "exact executing"):
            self.plan()
        (self.fixture.executor / "untracked").write_text("not clean")
        with self.assertRaisesRegex(ValueError, "clean exact"):
            self.plan()
        self.assertEqual(before, self.state())

    def test_writer_rechecks_db_authority_without_git_scan(self):
        manifest = self.plan()
        original, calls = expansion.workflow, []
        def checked(db, parent, *, check_checkout=True):
            calls.append(check_checkout)
            if not check_checkout:
                self.assertTrue(db.in_transaction)
                with mock.patch.object(expansion, "git", side_effect=AssertionError("Git inside writer")):
                    return original(db, parent, check_checkout=False)
            return original(db, parent)
        with mock.patch.object(expansion, "workflow", side_effect=checked):
            expansion.apply(self.db, manifest)
        self.assertEqual(calls, [True, False])

    def publish_packet(self, manifest):
        helpers, publisher = fixtures.helpers, self.fixture.lane.fixture
        job, base = manifest["inputs"]["jobs"][0], manifest["boundary"]["parent"]["current_base"]
        candidate = helpers.make_git_candidate(self.root, self.repo, base, job["path_grant"]["exact"][0], "Fixture reviewed output\n")
        with closing(store.connect(self.db)) as db, db:
            candidate_id = store.record_candidate(db, job["job_id"], None, candidate)
            db.execute("UPDATE candidates SET status='verified' WHERE id=?", (candidate_id,))
            db.execute("UPDATE jobs SET status='verified-candidate' WHERE id=?", (job["job_id"],))
            db.execute("INSERT INTO waves VALUES('tst-wave','TST',?,1,?)", (base, store.now()))
        freeze = helpers.epoch.freeze_epoch
        with mock.patch.object(helpers, "parsed_job", return_value=job), \
             mock.patch.object(helpers, "seed_candidate", return_value=candidate_id), \
             mock.patch.object(helpers.epoch, "freeze_epoch", side_effect=lambda *args, **kwargs:
                 freeze(*args, **kwargs, lane_id="c", generation=1, authority=self.owner)):
            build, target, _ = publisher.seed_delivery("third", base, "TST", job["cards"][0]["oracle_id"])
        with closing(store.connect(self.db)) as db, db:
            epoch = db.execute("SELECT epoch_id FROM epoch_builds WHERE id=?", (build,)).fetchone()[0]
            db.execute("UPDATE candidates SET status='verified' WHERE id=?", (candidate_id,))
            db.execute("UPDATE jobs SET status='verified-candidate' WHERE id=?", (job["job_id"],))
            db.execute("UPDATE epochs SET status='frozen',integration_head=NULL,delivery_commit=NULL WHERE id=?", (epoch,))
            db.execute("UPDATE epoch_builds SET status='ready' WHERE id=?", (build,))
            report = json.loads((self.root / "third-build.json").read_text())
            lanes.bind_jobs(db, "c", 1, [report["semantic_reviews"][0]["job_id"]], self.owner, role="review")
        fixtures.fixtures.builder.accept_build(self.db, build, self.repo)
        publication = fixtures.fixtures.lane_publication
        with closing(store.connect(self.db)) as db, db:
            publication.mark_ready(db, "c", 1, build, self.owner)
            lease = publication.acquire_publisher(db, "c", 1, self.owner, "publisher-third", base)
        fixtures.deliver(self.db, lease["token"], "publisher-third", base, self.repo, self.fixture.ledger)
        return target

    def test_own_standing_policy_refills_after_genuine_c_publication(self):
        import card_agent_lane_packet_policy as policy
        self.peer()
        manifest = self.plan()
        expansion.apply(self.db, manifest)
        scope = {"lane_id": "c", "generation": 1, "authority": self.owner}
        activated = policy.activate(self.db, self.repo, self.snapshot, **scope,
            approval={**self.approval, "max_additional_cohorts": 1})
        self.assertEqual(activated["manifest"]["lane_id"], "c")
        self.assertEqual(activated["manifest"]["source_receipts"][0]["manifest_sha256"], sources.digest(manifest))
        target = self.publish_packet(manifest)
        result = policy.tick(self.db, **scope)
        self.assertEqual((result["status"], result["generation"], result["card_count"]), ("admitted", 2, 4))
        with closing(store.connect(self.db)) as db:
            self.assertEqual(policy.spends(db, activated), [2])
            self.assertIsNone(policy.active(db, self.db, "a", self.owner))
            self.assertIsNone(policy.active(db, self.db, "b", self.owner))
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id='peer-active'").fetchone()[0], "leased")
            self.assertEqual(packets._source_receipts(db, self.db, lanes.lane(db, "c"), ["TST"]),
                             activated["manifest"]["source_receipts"])
        claimed = coordinator.claim_job(self.db, "third-next", None, 3600, authority=self.owner, lane_id="c",
            generation=2, job_ids=result["job_ids"], base_commit=target)
        # Ordinary planning sorts names lexically: the donor's first packet
        # includes Card 1/10/11/12, followed by C1's Card 2/3/4/5.
        self.assertEqual([card["name"] for card in claimed["cards"]], ["Card 6", "Card 7", "Card 8", "Card 9"])
        self.assertEqual(expansion.apply(self.db, manifest)["status"], "already-admitted")

    def test_atomic_rollback_duplicate_apply_and_history_tamper(self):
        manifest = self.plan()
        before = self.state()
        record = store.record_event
        def fail(db, entity, identity, kind, payload):
            if kind == expansion.EVENT:
                raise ValueError("injected expansion receipt failure")
            return record(db, entity, identity, kind, payload)
        with mock.patch.object(store, "record_event", side_effect=fail), self.assertRaisesRegex(ValueError, "injected"):
            expansion.apply(self.db, manifest)
        self.assertEqual(before, self.state())
        expansion.apply(self.db, manifest)
        self.assertEqual(expansion.apply(self.db, manifest)["status"], "already-admitted")
        with self.assertRaisesRegex(ValueError, "two existing lanes"):
            self.plan(lane_id="d")
        changed = copy.deepcopy(manifest)
        changed["approval"]["reason"] += " Changed"
        with self.assertRaisesRegex(ValueError, "different bootstrap"):
            expansion.apply(self.db, changed)
        for kind in (sources.EVENT, fixtures.proof.PUBLISHED):
            with closing(store.connect(self.db)) as db, db:
                row = db.execute("SELECT id,payload_json FROM events WHERE event_type=? ORDER BY id LIMIT 1", (kind,)).fetchone()
                db.execute("UPDATE events SET payload_json=json_set(payload_json,'$.changed',1) WHERE id=?", (row["id"],))
            before = self.state()
            with self.subTest(kind=kind), self.assertRaisesRegex(ValueError, "source approval history changed"):
                expansion.apply(self.db, manifest)
            self.assertEqual(before, self.state())
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE events SET payload_json=? WHERE id=?", (row["payload_json"], row["id"]))
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE events SET payload_json=json_set(payload_json,'$.generation',2) WHERE event_type=?", (expansion.EVENT,))
        with self.assertRaisesRegex(ValueError, "receipt changed"):
            expansion.apply(self.db, manifest)

    def test_peer_ownership_horizon_and_budget_races_do_not_spend(self):
        manifest = self.plan()
        original = expansion.plan
        queries = [
            ("INSERT INTO owner_reservations VALUES(?, 'peer', 'held', NULL, 'now', 'now')",
             (next(iter(store.job_requirement_rows(manifest["inputs"]["jobs"][0])))[0],)),
            ("UPDATE planner_policy SET epoch_candidate_limit=1", ()),
        ]
        for sql, args in queries:
            def race(*args_, **kwargs):
                value = original(*args_, **kwargs)
                with closing(store.connect(self.db)) as db, db:
                    db.execute(sql, args)
                return value
            with mock.patch.object(expansion, "plan", side_effect=race), self.assertRaises((packets.Held, ValueError)):
                expansion.apply(self.db, manifest)
            with closing(store.connect(self.db)) as db, db:
                self.assertFalse(db.execute("SELECT 1 FROM pipeline_lanes WHERE id='c'").fetchone())
                self.assertEqual(db.execute("SELECT lane_limit FROM pipeline_lane_policy").fetchone()[0], 2)
                db.execute("DELETE FROM owner_reservations WHERE owner='peer'")
                db.execute("UPDATE planner_policy SET epoch_candidate_limit=12")
        with closing(store.connect(self.db)) as db, db:
            event = db.execute("SELECT payload_json FROM events WHERE event_type=?", (continuation.BUDGET,)).fetchone()
            value = json.loads(event[0])
            value["generations"] = [{"lane_id": "reserved-" + str(i), "generation": 1} for i in range(23)]
            db.execute("UPDATE events SET payload_json=? WHERE event_type=?", (store.canonical_json(value), continuation.BUDGET))
        with self.assertRaisesRegex(packets.Held, "allowance"):
            expansion.apply(self.db, manifest)

    def test_simultaneous_replay_charges_one_first_cohort(self):
        manifest = self.plan()
        barrier, original = threading.Barrier(2), expansion.plan
        def checked(*args, **kwargs):
            value = original(*args, **kwargs)
            barrier.wait(timeout=30)
            return value
        with mock.patch.object(expansion, "plan", side_effect=checked), ThreadPoolExecutor(max_workers=2) as pool:
            result = list(pool.map(lambda _: expansion.apply(self.db, manifest), range(2)))
        self.assertEqual(sorted(value["status"] for value in result), ["admitted", "already-admitted"])
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM pipeline_lanes").fetchone()[0], 3)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type=?", (expansion.EVENT,)).fetchone()[0], 1)

    def test_actual_peer_horizon_consumption_is_held_without_bootstrap(self):
        manifest, original = self.plan(), expansion.plan
        def race(*args, **kwargs):
            value = original(*args, **kwargs)
            self.peer(17)
            return value
        with mock.patch.object(expansion, "plan", side_effect=race), self.assertRaisesRegex(packets.Held, "horizon"):
            expansion.apply(self.db, manifest)
        with closing(store.connect(self.db)) as db:
            self.assertFalse(db.execute("SELECT 1 FROM pipeline_lanes WHERE id='c'").fetchone())
            self.assertEqual(db.execute("SELECT lane_limit FROM pipeline_lane_policy").fetchone()[0], 2)

    def test_actual_peer_publication_makes_stale_plan_a_hold(self):
        manifest = self.plan()
        with closing(store.connect(self.db)) as db, db:
            # End the fixture's original packet without giving it card credit;
            # the publication below uses a separate real reviewed candidate.
            db.execute("UPDATE jobs SET status='needs_review' WHERE id='tst-parsed-01'")
        fixture = packet_tests.FreshPacketTests()
        fixture.db, fixture.repo, fixture.root, fixture.owner = self.db, self.repo, self.root, self.owner
        fixture.fixture = SimpleNamespace(fixture=self.fixture.lane)
        self.fixture.lane.target = self.fixture.target
        fixture.publish_generation()
        before = self.state()
        with self.assertRaisesRegex(packets.Held, "peer published"):
            expansion.apply(self.db, manifest)
        self.assertEqual(self.state(), before)
        fresh = self.plan()
        self.assertNotEqual(fresh["boundary"]["parent"]["current_base"], manifest["boundary"]["parent"]["current_base"])
        self.assertEqual(expansion.apply(self.db, fresh)["status"], "admitted")
