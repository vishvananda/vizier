"""SQLite state invariants; these tests neither run models nor publish Git."""

from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import sys
import tempfile
import threading
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_lanes as lanes
import card_agent_lane_publication as publication
import card_agent_store as store

BASE = "a" * 40
DELIVERY = "b" * 40
SOURCES = {"DRK": "1" * 64, "FEM": "2" * 64}
AUTHORITY = "parent"


def seed_database(database):
    db = store.connect(database)
    store.create_schema(db)
    stamp = store.now()
    with db:
        db.execute("INSERT INTO artifacts VALUES('review-proof','application/json',1,'test:review',?)", (stamp,))
        db.execute("INSERT INTO workflow_reviews(id,start_commit,end_commit,review_digest,status,created_at,updated_at) "
                   "VALUES('review',?,?,'review-proof','frozen',?,?)", (BASE, BASE, stamp, stamp))
        db.execute("INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,config_json,started_at,updated_at) "
                   "VALUES(?,'running','review',?,?,4,'{}',?,?)", (AUTHORITY, BASE, BASE, stamp, stamp))
        db.execute("UPDATE queue_control SET lease_authority=?", (AUTHORITY,))
        for index, (set_code, checksum) in enumerate(SOURCES.items(), 1):
            db.execute("INSERT INTO sources(id,kind,name,digest,uri,created_at) VALUES(?,'oracle-snapshot',?,?,?,?)",
                       (index, set_code, checksum, "test:" + set_code, stamp))
            db.execute("INSERT INTO set_inventory(set_code,source_id,total_cards,implemented_cards,updated_at) VALUES(?,?,100,0,?)",
                       (set_code, index, stamp))
            db.execute("INSERT INTO waves VALUES(?,?,?,1,?)", (set_code, set_code, BASE, stamp))
    return db


def seed_job(db, name, *, code="DRK", cards=None, status="queued", dependencies=(), semantic=(), paths=None, base=BASE):
    cards = [name] if cards is None else cards
    job = {"job_id": name, "base_ref": base, "set_code": code, "job_kind": "parsed-consumer",
           "cards": [{"oracle_id": card, "name": card} for card in cards], "dependencies": list(dependencies),
           "claims": {"semantic": list(semantic), "source_domains": [], "serialized_boundaries": []},
           "path_grant": {"exact": ["cards/" + name] if paths is None else paths}}
    stamp = store.now()
    with db:
        db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                   "VALUES(?,?,'parsed-consumer','D',1,?,?,?,?)", (name, code, status, store.canonical_json(job), stamp, stamp))
        db.executemany("INSERT INTO dependencies VALUES(?,?)", [(name, dependency) for dependency in dependencies])
    return job


def seed_epoch(db, name, *, base=BASE, source_digests=None, job_id=None):
    stamp = store.now()
    with db:
        number = db.execute("SELECT COALESCE(MAX(epoch_number),0)+1 FROM epochs").fetchone()[0]
        db.execute("INSERT INTO epochs(id,epoch_number,status,base_commit,source_digests_json,workflow_versions_json,created_at,updated_at) "
                   "VALUES(?,?,'frozen',?,?,'{}',?,?)", (name, number, base, store.canonical_json(source_digests or SOURCES), stamp, stamp))
        if job_id:
            db.execute("INSERT INTO artifacts VALUES(?, 'test/bundle',1,'test:bundle',?)", (name + "-bundle", stamp))
            db.execute("INSERT INTO candidates(id,job_id,generation,base_commit,commit_hash,tree_hash,bundle_digest,status,metadata_json,created_at,updated_at) "
                       "VALUES(?,?,1,?,?,?,?,'verified','{}',?,?)",
                       (name + "-candidate", job_id, base, "c" * 40, "d" * 40, name + "-bundle", stamp, stamp))
            db.execute("INSERT INTO epoch_candidates(epoch_id,candidate_id,position,disposition) VALUES(?,?,0,'selected')",
                       (name, name + "-candidate"))


def seed_build(db, epoch_id, *, delivery=DELIVERY, publication_base=BASE, number=1, completed=True):
    name = epoch_id + ":build-" + str(number)
    stamp = store.now()
    with db:
        base = db.execute("SELECT base_commit FROM epochs WHERE id=?", (epoch_id,)).fetchone()[0]
        db.execute("INSERT INTO artifacts VALUES(?, 'application/json',1,'test:accepted-build',?)", (name + "-proof", stamp))
        db.execute("INSERT INTO epoch_builds(id,epoch_id,build_number,status,executor,branch,worktree,frozen_base,publication_base,"
                   "delivery_commit,delivery_tree,report_digest,started_at,updated_at) "
                   "VALUES(?,?,?,'accepted','trusted',?,'test:worktree',?,?,?,?,?,?,?)",
                   (name, epoch_id, number, name, base, publication_base, delivery, "d" * 40, name + "-proof", stamp, stamp))
        if completed:
            db.execute("UPDATE epochs SET status='completed',delivery_commit=?,integration_head=? WHERE id=?", (delivery, delivery, epoch_id))
    return name


def retain_publication(db, build_id):
    checksum = build_id + "-publication-receipt"
    with db:
        db.execute("INSERT INTO artifacts VALUES(?,'application/json',1,'test:push-receipt',?)", (checksum, store.now()))
        store.record_event(db, "epoch-build", build_id, "publication-completed", {"digest": checksum})
    return checksum


def promote_fixture(db, epoch_id, delivery, _receipt_digest, _repo):
    """Stub only the Git verifier boundary; assert its surrounding transaction."""
    if not db.in_transaction:
        raise AssertionError("promotion must share the publication state transaction")
    db.execute("UPDATE epochs SET status='completed',delivery_commit=?,integration_head=? WHERE id=?", (delivery, delivery, epoch_id))
    for row in db.execute("SELECT c.id,c.job_id FROM candidates c JOIN epoch_candidates ec ON ec.candidate_id=c.id WHERE ec.epoch_id=?", (epoch_id,)):
        db.execute("UPDATE candidates SET status='promoted' WHERE id=?", (row["id"],))
        db.execute("UPDATE jobs SET status='promoted' WHERE id=?", (row["job_id"],))
        db.execute("DELETE FROM claims WHERE job_id=?", (row["job_id"],))


class LaneStateTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.database = Path(self.temporary.name) / "queue.sqlite"
        self.db = seed_database(self.database)
        self.addCleanup(self.db.close)

    def create(self, name="A", *, sources=None, lane_limit=2):
        return lanes.create_lane(self.db, name, AUTHORITY, BASE, SOURCES if sources is None else sources, lane_limit=lane_limit)

    def assign(self, name="job-a", lane_id="A", **kwargs):
        job = seed_job(self.db, name, **kwargs)
        lanes.assign_jobs(self.db, lane_id, 1, [name], AUTHORITY)
        return job

    def ready(self, lane_id="A", *, delivery=DELIVERY):
        epoch_id = "epoch-" + lane_id
        self.assign("publish-" + lane_id, lane_id, status="verified-candidate")
        seed_epoch(self.db, epoch_id, job_id="publish-" + lane_id)
        lanes.attach_epoch(self.db, lane_id, 1, epoch_id, AUTHORITY)
        build_id = seed_build(self.db, epoch_id, delivery=delivery, completed=False)
        publication.mark_ready(self.db, lane_id, 1, build_id, AUTHORITY)
        return build_id

    def snapshot(self, tables):
        return {table: [tuple(row) for row in self.db.execute("SELECT * FROM " + table)] for table in tables}

    def test_schema_migration_is_empty_idempotent_and_transaction_safe(self):
        store.create_schema(self.db)
        store.create_schema(self.db)
        self.assertEqual(lanes.list_lanes(self.db), [])
        self.assertEqual(self.db.execute("PRAGMA foreign_key_check").fetchall(), [])
        self.assertEqual(self.db.execute("SELECT MAX(version) FROM schema_migrations").fetchone()[0], store.SCHEMA_VERSION)
        self.db.execute("BEGIN IMMEDIATE")
        self.db.execute("UPDATE queue_control SET reason='uncommitted'")
        lanes.migrate(self.db)
        self.assertTrue(self.db.in_transaction)
        self.db.rollback()
        self.assertEqual(self.db.execute("SELECT reason FROM queue_control").fetchone()[0], "")

    def test_single_parent_default_two_and_configured_three_cap(self):
        self.create()
        self.create("B")
        with self.assertRaisesRegex(ValueError, "lane limit"):
            self.create("C")
        with self.assertRaisesRegex(ValueError, "budget"):
            self.create("C", lane_limit=3)
        with self.assertRaisesRegex(ValueError, "between one and three"):
            self.create("D", lane_limit=4)
        with self.assertRaisesRegex(ValueError, "parent canary"):
            lanes.require_lane(self.db, "A", 1, "unowned-parent")
        other = Path(self.temporary.name) / "three.sqlite"
        with closing(seed_database(other)) as db:
            for name in ("A", "B", "C"):
                lanes.create_lane(db, name, AUTHORITY, BASE, SOURCES, lane_limit=3)
            self.assertEqual(len(lanes.list_lanes(db)), 3)
            with self.assertRaisesRegex(ValueError, "lane limit"):
                lanes.create_lane(db, "D", AUTHORITY, BASE, SOURCES, lane_limit=3)

    def test_planning_lane_requires_source_pins_before_admission(self):
        self.create(sources={})
        seed_job(self.db, "job")
        with self.assertRaisesRegex(ValueError, "source"):
            lanes.assign_jobs(self.db, "A", 1, ["job"], AUTHORITY)
        self.assertIsNone(lanes.job_membership(self.db, "job"))
        with self.assertRaisesRegex(ValueError, "source"):
            lanes.pin_sources(self.db, "A", 1, {"MISSING": SOURCES["DRK"]}, AUTHORITY)
        lanes.pin_sources(self.db, "A", 1, {"DRK": SOURCES["DRK"]}, AUTHORITY)
        lanes.assign_jobs(self.db, "A", 1, ["job"], AUTHORITY)
        with self.assertRaisesRegex(ValueError, "immutable"):
            lanes.pin_sources(self.db, "A", 1, SOURCES, AUTHORITY)

    def test_unaccepted_base_or_non_green_wave_cannot_admit(self):
        with self.assertRaisesRegex(ValueError, "accepted base"):
            lanes.create_lane(self.db, "A", AUTHORITY, "c" * 40, SOURCES)
        self.create()
        seed_job(self.db, "wrong-base", base="c" * 40)
        with self.assertRaisesRegex(ValueError, "baseline"):
            lanes.assign_jobs(self.db, "A", 1, ["wrong-base"], AUTHORITY)
        seed_job(self.db, "red")
        with self.db:
            self.db.execute("UPDATE waves SET green_base=0 WHERE id='DRK'")
        with self.assertRaisesRegex(ValueError, "green wave"):
            lanes.assign_jobs(self.db, "A", 1, ["red"], AUTHORITY)
        self.assertEqual(self.db.execute("SELECT COUNT(*) FROM lane_jobs").fetchone()[0], 0)

    def test_sources_stay_pinned_when_inventory_advances(self):
        self.create()
        with self.db:
            self.db.execute("INSERT INTO sources VALUES(3,'oracle-snapshot','new',?,'test:new',?)", ("3" * 64, store.now()))
            self.db.execute("UPDATE set_inventory SET source_id=3 WHERE set_code='DRK'")
        self.assign()
        self.assertEqual(lanes.lane(self.db, "A")["source_digests"], SOURCES)

    def test_pause_and_restart_preserve_both_lanes_execution_and_receipts(self):
        self.create()
        self.create("B")
        self.assign()
        self.assign("job-b", "B", code="FEM")
        with self.db:
            for job_id in ("job-a", "job-b"):
                self.db.execute("UPDATE jobs SET status='leased',worker=?,lease_expires_at=?,result_json='retained receipt' WHERE id=?",
                                (job_id + "-worker", "2099-01-01T00:00:00+00:00", job_id))
                self.db.execute("INSERT INTO attempts VALUES(?,?,1,'edit','editing',?,?,'{\"charged\":1}',?,?,NULL)",
                                (job_id + "-attempt", job_id, job_id + "-worker", BASE, store.now(), store.now()))
        lanes.set_phase(self.db, "A", 1, "repairing", AUTHORITY)
        before = self.snapshot(("jobs", "attempts", "claims", "queue_control"))
        b = lanes.lane(self.db, "B")
        lanes.pause_lane(self.db, "A", 1, "foundation needs review", AUTHORITY)
        with self.assertRaisesRegex(ValueError, "paused"):
            lanes.require_job_lane(self.db, "job-a", "A", 1, AUTHORITY)
        lanes.require_job_lane(self.db, "job-a", "A", 1, AUTHORITY, include_paused=True)
        lanes.require_job_lane(self.db, "job-b", "B", 1, AUTHORITY)
        with self.assertRaisesRegex(ValueError, "drained"):
            lanes.fence_lane(self.db, "A", 1, "stop", AUTHORITY)
        lanes.resume_lane(self.db, "A", 1, AUTHORITY)
        lanes.create_lane(self.db, "A", AUTHORITY, BASE, SOURCES)
        lanes.bind_jobs(self.db, "A", 1, ["job-a"], AUTHORITY)
        self.assertEqual(lanes.lane(self.db, "A")["phase"], "repairing")
        self.assertEqual(before, self.snapshot(before))
        self.assertEqual(b, lanes.lane(self.db, "B"))

    def test_wrong_lane_stale_generation_and_source_role_never_lease(self):
        self.create()
        self.create("B")
        self.assign()
        seed_job(self.db, "source", status="failed", base="c" * 40)
        lanes.bind_jobs(self.db, "A", 1, ["source"], AUTHORITY, role="source")
        lanes.require_job_membership(self.db, "source", "A", 1, AUTHORITY)
        for job_id, lane_id, generation in (("job-a", "B", 1), ("job-a", "A", 2), ("source", "A", 1)):
            with self.subTest(job=job_id, lane=lane_id, generation=generation), self.assertRaises(ValueError):
                lanes.require_job_lane(self.db, job_id, lane_id, generation, AUTHORITY)
        with self.assertRaisesRegex(ValueError, "another lane"):
            lanes.bind_jobs(self.db, "B", 1, ["job-a"], AUTHORITY)
        lanes.pause_lane(self.db, "A", 1, "stop", AUTHORITY)
        lanes.fence_lane(self.db, "A", 1, "park exhausted cohort", AUTHORITY)
        lanes.resume_lane(self.db, "A", 2, AUTHORITY)
        for generation in (1, 2):
            with self.assertRaisesRegex(ValueError, "generation"):
                lanes.require_job_lane(self.db, "job-a", "A", generation, AUTHORITY)
        self.assertEqual(lanes.job_membership(self.db, "job-a")["generation"], 1)

    def test_binding_does_not_adopt_live_orphan_attempt(self):
        self.create()
        seed_job(self.db, "orphan")
        with self.db:
            self.db.execute("INSERT INTO attempts VALUES('attempt','orphan',1,'edit','editing','worker',?,'{}',?,?,NULL)",
                            (BASE, store.now(), store.now()))
        with self.assertRaisesRegex(ValueError, "live execution"):
            lanes.bind_jobs(self.db, "A", 1, ["orphan"], AUTHORITY)
        self.assertIsNone(lanes.job_membership(self.db, "orphan"))

    def test_binding_rejects_orphan_validation_and_refresh_leases(self):
        self.create()
        for job_id in ("validator", "refresh"):
            seed_job(self.db, job_id)
            seed_epoch(self.db, job_id + "-epoch", job_id=job_id)
        stamp = store.now()
        with self.db:
            self.db.execute("INSERT INTO validations(id,candidate_id,validation_number,worker,status,created_at,updated_at) "
                            "VALUES('validation','validator-epoch-candidate',1,'validator','leased',?,?)", (stamp, stamp))
            self.db.execute("INSERT INTO refresh_requests(id,epoch_id,candidate_id,job_id,new_base,classification,context_json,status,created_at,updated_at) "
                            "VALUES('refresh','refresh-epoch','refresh-epoch-candidate','refresh',?,'replay','{}','leased',?,?)", (BASE, stamp, stamp))
        before = self.snapshot(("jobs", "validations", "refresh_requests"))
        for job_id in ("validator", "refresh"):
            with self.subTest(job=job_id), self.assertRaisesRegex(ValueError, "live execution"):
                lanes.bind_jobs(self.db, "A", 1, [job_id], AUTHORITY)
        self.assertEqual(before, self.snapshot(before))

    def test_global_pause_blocks_both_new_claims(self):
        self.create()
        self.create("B")
        with self.db:
            self.db.execute("UPDATE queue_control SET leasing_paused=1")
        for lane_id in ("A", "B"):
            with self.assertRaisesRegex(ValueError, "global emergency"):
                lanes.require_lane(self.db, lane_id, 1, AUTHORITY)

    def test_global_claim_conflicts_rollback_whole_cohort_without_stealing(self):
        self.create()
        self.create("B")
        self.assign(semantic=("shared-rule",), paths=["shared/path"])
        with self.db:
            self.db.execute("UPDATE jobs SET status='leased',worker='running-owner' WHERE id='job-a'")
        for name, kwargs in (("oracle", {"cards": ["job-a"]}), ("semantic", {"semantic": ["shared-rule"]}),
                             ("path", {"paths": ["shared/path"]})):
            with self.subTest(claim=name):
                seed_job(self.db, name, **kwargs)
                seed_job(self.db, name + "-free")
                before = self.snapshot(("claims", "lane_jobs", "events"))
                with self.assertRaisesRegex(ValueError, "global ownership"):
                    lanes.assign_jobs(self.db, "B", 1, [name + "-free", name], AUTHORITY)
                self.assertEqual(before, self.snapshot(before))
        self.assertEqual(self.db.execute("SELECT worker FROM jobs WHERE id='job-a'").fetchone()[0], "running-owner")

    def test_disjoint_admission_does_not_wait_for_other_lane_or_validator(self):
        self.create()
        self.create("B")
        self.assign()
        with self.db:
            self.db.execute("UPDATE jobs SET status='validating',validation_worker='validator-a',validation_lease_expires_at=? WHERE id='job-a'",
                            ("2099-01-01T00:00:00+00:00",))
        lanes.pause_lane(self.db, "A", 1, "failed foundation validation", AUTHORITY)
        self.assign("job-b", "B", code="FEM")
        lanes.require_job_lane(self.db, "job-b", "B", 1, AUTHORITY)
        self.assertEqual(self.db.execute("SELECT validation_worker FROM jobs WHERE id='job-a'").fetchone()[0], "validator-a")

    def test_shared_horizon_counts_all_lanes_and_existing_legacy_executions(self):
        self.create()
        self.create("B")
        self.assign(cards=[str(i) for i in range(12)])
        self.assign("job-b", "B", cards=[str(i) for i in range(12, 24)])
        seed_job(self.db, "over")
        with self.assertRaisesRegex(ValueError, "24-card"):
            lanes.assign_jobs(self.db, "B", 1, ["over"], AUTHORITY)
        with self.db:
            self.db.execute("UPDATE jobs SET status='promoted' WHERE id='job-a'")
        seed_job(self.db, "legacy", status="leased", cards=[str(i) for i in range(12)])
        with self.assertRaisesRegex(ValueError, "24-card"):
            lanes.assign_jobs(self.db, "B", 1, ["over"], AUTHORITY)
        self.assertIsNone(lanes.job_membership(self.db, "over"))

    def test_dependencies_allow_own_cohort_but_reject_unpublished_other_lane(self):
        self.create()
        self.create("B")
        seed_job(self.db, "foundation")
        seed_job(self.db, "consumer", dependencies=["foundation"])
        lanes.assign_jobs(self.db, "A", 1, ["consumer", "foundation"], AUTHORITY)
        seed_job(self.db, "foreign", dependencies=["foundation"])
        with self.assertRaisesRegex(ValueError, "unpublished cross-lane"):
            lanes.assign_jobs(self.db, "B", 1, ["foreign"], AUTHORITY)
        with self.db:
            self.db.execute("UPDATE jobs SET status='promoted' WHERE id='foundation'")
        with self.assertRaisesRegex(ValueError, "absent from the pinned"):
            lanes.assign_jobs(self.db, "B", 1, ["foreign"], AUTHORITY)

    def test_published_dependency_requires_accepted_ancestry_of_lane_pin(self):
        self.create()
        seed_job(self.db, "foundation", status="promoted")
        seed_epoch(self.db, "delivery", job_id="foundation")
        seed_build(self.db, "delivery")
        seed_job(self.db, "old-consumer", dependencies=["foundation"])
        with self.assertRaisesRegex(ValueError, "absent from the pinned"):
            lanes.assign_jobs(self.db, "A", 1, ["old-consumer"], AUTHORITY)
        lanes.create_lane(self.db, "B", AUTHORITY, DELIVERY, SOURCES)
        with self.db:
            self.db.execute("UPDATE waves SET base_commit=? WHERE id='FEM'", (DELIVERY,))
        seed_job(self.db, "new-consumer", code="FEM", base=DELIVERY, dependencies=["foundation"])
        lanes.assign_jobs(self.db, "B", 1, ["new-consumer"], AUTHORITY)
        self.assertEqual(lanes.job_membership(self.db, "new-consumer")["lane_id"], "B")

    def test_investigated_dependency_requires_an_actual_investigation(self):
        self.create()
        seed_job(self.db, "source", status="investigated")
        seed_job(self.db, "consumer", dependencies=["source"])
        with self.assertRaisesRegex(ValueError, "only an investigation"):
            lanes.assign_jobs(self.db, "A", 1, ["consumer"], AUTHORITY)
        with self.db:
            self.db.execute("UPDATE jobs SET kind='investigation' WHERE id='source'")
        lanes.assign_jobs(self.db, "A", 1, ["consumer"], AUTHORITY)

    def test_lane_promoted_status_without_publication_receipt_cannot_escape(self):
        self.create()
        self.create("B")
        self.assign("foundation", status="verified-candidate")
        seed_epoch(self.db, "pending-main", job_id="foundation")
        lanes.attach_epoch(self.db, "A", 1, "pending-main", AUTHORITY)
        seed_build(self.db, "pending-main")
        with self.db:
            self.db.execute("UPDATE jobs SET status='promoted' WHERE id='foundation'")
        seed_job(self.db, "foreign", dependencies=["foundation"])
        with self.assertRaisesRegex(ValueError, "absent from the pinned"):
            lanes.assign_jobs(self.db, "B", 1, ["foreign"], AUTHORITY)
        with self.assertRaisesRegex(ValueError, "published lane receipts"):
            lanes.require_published_descendant(self.db, BASE, DELIVERY)

    def test_legacy_adoption_preserves_exact_receipts_and_is_idempotent(self):
        self.create()
        seed_job(self.db, "old", status="promoted")
        seed_epoch(self.db, "old-epoch", job_id="old")
        build = seed_build(self.db, "old-epoch")
        receipt = retain_publication(self.db, build)
        with self.db:
            self.db.execute("UPDATE jobs SET result_json='opaque old receipt',verification_json='immutable proof' WHERE id='old'")
            self.db.execute("INSERT INTO attempts VALUES('old-attempt','old',1,'edit','candidate','old-worker',?,? ,?,?,?)",
                            (BASE, '{"charge":12,"compatibility":"retain"}', store.now(), store.now(), store.now()))
            self.db.execute("UPDATE queue_control SET leasing_paused=1")
        before = self.snapshot(("jobs", "attempts", "candidates", "epochs", "epoch_builds", "artifacts"))
        lanes.adopt_legacy(self.db, "A", 1, ["old"], ["old-epoch"], AUTHORITY)
        count = self.db.execute("SELECT COUNT(*) FROM events").fetchone()[0]
        lanes.adopt_legacy(self.db, "A", 1, ["old"], ["old-epoch"], AUTHORITY)
        self.assertEqual(count, self.db.execute("SELECT COUNT(*) FROM events").fetchone()[0])
        self.assertEqual(before, self.snapshot(before))
        self.assertEqual(self.db.execute("SELECT receipt_digest FROM lane_publications WHERE build_id=?", (build,)).fetchone()[0], receipt)
        lanes.require_published_descendant(self.db, BASE, DELIVERY)
        lanes.require_job_membership(self.db, "old", "A", 1, AUTHORITY, include_paused=True)
        with self.assertRaisesRegex(ValueError, "executable"):
            lanes.require_job_lane(self.db, "old", "A", 1, AUTHORITY, include_paused=True)

    def test_legacy_adoption_rejects_live_executions_even_with_global_pause(self):
        self.create()
        seed_job(self.db, "live", status="leased")
        with self.db:
            self.db.execute("UPDATE queue_control SET leasing_paused=1")
        with self.assertRaisesRegex(ValueError, "quiescent"):
            lanes.adopt_legacy(self.db, "A", 1, ["live"], [], AUTHORITY)
        self.assertIsNone(lanes.job_membership(self.db, "live"))

    def test_epoch_membership_is_unique_and_requires_scoped_sources(self):
        self.create()
        self.create("B")
        seed_epoch(self.db, "epoch")
        lanes.attach_epoch(self.db, "A", 1, "epoch", AUTHORITY)
        with self.assertRaisesRegex(ValueError, "another lane"):
            lanes.attach_epoch(self.db, "B", 1, "epoch", AUTHORITY)
        seed_epoch(self.db, "wrong-source", source_digests={"DRK": "wrong"})
        with self.assertRaisesRegex(ValueError, "source digests"):
            lanes.attach_epoch(self.db, "B", 1, "wrong-source", AUTHORITY)
        with self.assertRaisesRegex(ValueError, "active lane"):
            lanes.require_lane(self.db, "B", 1, AUTHORITY, epoch_id="epoch")

    def test_running_integration_build_blocks_only_its_own_generation_fence(self):
        self.create()
        self.create("B")
        seed_epoch(self.db, "epoch")
        lanes.attach_epoch(self.db, "A", 1, "epoch", AUTHORITY)
        build = seed_build(self.db, "epoch", completed=False)
        with self.db:
            self.db.execute("UPDATE epoch_builds SET status='building' WHERE id=?", (build,))
        for lane_id in ("A", "B"):
            lanes.pause_lane(self.db, lane_id, 1, "operator drain", AUTHORITY)
        with self.assertRaisesRegex(ValueError, "drained"):
            lanes.fence_lane(self.db, "A", 1, "still validating", AUTHORITY)
        lanes.fence_lane(self.db, "B", 1, "disjoint stopped cohort", AUTHORITY)
        self.assertEqual(self.db.execute("SELECT status FROM epoch_builds WHERE id=?", (build,)).fetchone()[0], "building")

    def test_publication_race_has_one_durable_owner_and_cas_expectation(self):
        self.create()
        self.create("B")
        self.ready()
        self.ready("B", delivery="c" * 40)
        barrier = threading.Barrier(2)
        def acquire(lane_id):
            with closing(store.connect(self.database)) as db:
                barrier.wait(timeout=5)
                try:
                    return publication.acquire_publisher(db, lane_id, 1, AUTHORITY, lane_id + "-owner", BASE)
                except ValueError as error:
                    return str(error)
        with ThreadPoolExecutor(max_workers=2) as executor:
            results = list(executor.map(acquire, ("A", "B")))
        winners = [result for result in results if isinstance(result, dict)]
        self.assertEqual(len(winners), 1, results)
        winner = winners[0]
        loser = "B" if winner["lane_id"] == "A" else "A"
        self.assertEqual(lanes.lane(self.db, loser)["phase"], "ready")
        with closing(store.connect(self.database)) as restarted:
            same = publication.acquire_publisher(restarted, winner["lane_id"], 1, AUTHORITY, winner["owner"], BASE)
            self.assertEqual(same, winner)
        with self.assertRaisesRegex(ValueError, "compare-and-swap"):
            publication.require_publisher(self.db, winner["token"], winner["owner"], "f" * 40)
        publication.release_publisher(self.db, winner["token"], winner["owner"], BASE, "remote main advanced")
        self.assertEqual(lanes.lane(self.db, winner["lane_id"])["phase"], "ready")
        self.assertEqual(self.db.execute("SELECT leasing_paused FROM queue_control").fetchone()[0], 0)

    def test_expired_publisher_is_fenced_without_pausing_another_lane(self):
        self.create()
        self.create("B")
        self.ready()
        self.ready("B", delivery="c" * 40)
        old = publication.acquire_publisher(self.db, "A", 1, AUTHORITY, "old", BASE, at="2026-01-01T00:00:00+00:00")
        new = publication.acquire_publisher(self.db, "B", 1, AUTHORITY, "new", BASE, at="2026-01-01T00:06:00+00:00")
        with self.assertRaisesRegex(ValueError, "stale publisher"):
            publication.require_publisher(self.db, old["token"], "old", BASE, at="2026-01-01T00:06:01+00:00")
        publication.require_publisher(self.db, new["token"], "new", BASE, at="2026-01-01T00:06:01+00:00")
        self.assertEqual(lanes.lane(self.db, "A")["phase"], "ready")

    def test_ready_proof_cannot_change_before_acquire_or_while_owned(self):
        self.create()
        build = self.ready()
        with self.db:
            self.db.execute("UPDATE epoch_builds SET delivery_tree=? WHERE id=?", ("e" * 40, build))
        with self.assertRaisesRegex(ValueError, "proof changed"):
            publication.acquire_publisher(self.db, "A", 1, AUTHORITY, "publisher", BASE)
        publication.mark_ready(self.db, "A", 1, build, AUTHORITY)
        owner = publication.acquire_publisher(self.db, "A", 1, AUTHORITY, "publisher", BASE)
        with self.db:
            self.db.execute("UPDATE epoch_builds SET status='failed' WHERE id=?", (build,))
        with self.assertRaisesRegex(ValueError, "accepted build"):
            publication.require_publisher(self.db, owner["token"], "publisher", BASE)

    def test_only_published_lane_advances_base_and_keeps_old_job_receipts(self):
        self.create()
        self.create("B")
        self.assign()
        with self.db:
            self.db.execute("UPDATE jobs SET status='leased',worker='still-editing' WHERE id='job-a'")
        before = lanes.lane(self.db, "A")
        job_before = dict(self.db.execute("SELECT * FROM jobs WHERE id='job-a'").fetchone())
        build = self.ready("B")
        owner = publication.acquire_publisher(self.db, "B", 1, AUTHORITY, "publisher", BASE)
        with self.assertRaisesRegex(ValueError, "exact delivered main"):
            publication.finish_publication(self.db, owner["token"], "publisher", BASE, "f" * 40, build + "-proof", repo=self.temporary.name)
        receipt = retain_publication(self.db, build)
        with mock.patch.object(publication, "_complete_epoch", side_effect=promote_fixture):
            publication.finish_publication(self.db, owner["token"], "publisher", BASE, DELIVERY, receipt, repo=self.temporary.name)
        with mock.patch.object(publication, "_complete_epoch", side_effect=AssertionError("must not promote twice")):
            publication.finish_publication(self.db, owner["token"], "publisher", BASE, DELIVERY, receipt, repo=self.temporary.name)
        publication.advance_base(self.db, "B", 1, DELIVERY, SOURCES, AUTHORITY)
        self.assertEqual(lanes.lane(self.db, "B")["generation"], 2)
        self.assertEqual(lanes.lane(self.db, "B")["base_commit"], DELIVERY)
        self.assertEqual(lanes.lane(self.db, "A"), before)
        self.assertEqual(job_before, dict(self.db.execute("SELECT * FROM jobs WHERE id='job-a'").fetchone()))
        lanes.require_job_lane(self.db, "job-a", "A", 1, AUTHORITY)
        with self.db:
            self.db.execute("UPDATE waves SET base_commit=? WHERE id='FEM'", (DELIVERY,))
        seed_job(self.db, "next-consumer", code="FEM", base=DELIVERY, dependencies=["publish-B"])
        lanes.assign_jobs(self.db, "B", 2, ["next-consumer"], AUTHORITY)

    def test_publication_retains_claims_until_receipt_and_rolls_back_failed_promotion(self):
        self.create()
        build = self.ready()
        owner = publication.acquire_publisher(self.db, "A", 1, AUTHORITY, "publisher", BASE)
        before = self.snapshot(("jobs", "candidates", "epochs", "claims", "lane_publications", "pipeline_lanes"))
        with self.assertRaisesRegex(ValueError, "registered receipt"):
            publication.finish_publication(self.db, owner["token"], "publisher", BASE, DELIVERY, build + "-proof", repo=self.temporary.name)
        receipt = retain_publication(self.db, build)
        def fail_after_promotion(*args):
            promote_fixture(*args)
            raise ValueError("promotion bookkeeping failed")
        with mock.patch.object(publication, "_complete_epoch", side_effect=fail_after_promotion), self.assertRaisesRegex(ValueError, "bookkeeping"):
            publication.finish_publication(self.db, owner["token"], "publisher", BASE, DELIVERY, receipt, repo=self.temporary.name)
        self.assertEqual(before, self.snapshot(before))
        self.assertGreater(self.db.execute("SELECT COUNT(*) FROM claims WHERE job_id='publish-A'").fetchone()[0], 0)

    def test_reconciliation_once_per_cohort_retains_original_pins_and_proof(self):
        self.create()
        self.create("B")
        build = self.ready()
        before = lanes.lane(self.db, "A")
        other = lanes.lane(self.db, "B")
        retained = publication.begin_reconciliation(self.db, "A", 1, "e" * 40, AUTHORITY)
        again = publication.begin_reconciliation(self.db, "A", 1, "e" * 40, AUTHORITY)
        self.assertEqual(retained, again)
        after = lanes.lane(self.db, "A")
        self.assertEqual(after["phase"], "validating")
        for key in ("base_commit", "source_digests", "generation", "ready_proof_json", "ready_build_id"):
            self.assertEqual(after[key], before[key])
        self.assertEqual(lanes.lane(self.db, "B"), other)
        with self.assertRaisesRegex(ValueError, "recorded expected main"):
            publication.mark_ready(self.db, "A", 1, build, AUTHORITY)
        with self.assertRaisesRegex(ValueError, "allowance exhausted"):
            publication.begin_reconciliation(self.db, "A", 1, "f" * 40, AUTHORITY)


if __name__ == "__main__":
    unittest.main()
