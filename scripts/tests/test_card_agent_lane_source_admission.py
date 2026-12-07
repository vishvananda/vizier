"""Additive inventory uses real trusted publication and ordinary worker claims."""

from contextlib import closing
from concurrent.futures import ThreadPoolExecutor
import copy
import gzip
import hashlib
import importlib
import json
from pathlib import Path
import tempfile
import subprocess
import sys
import threading
import unittest
from unittest import mock

from card_agent_fixtures import LANE_PUBLICATION as fixtures
from test_card_agent_staging import coordinator
import card_agent_lane_adoption as adoption
import card_agent_lane_continuation as continuation
import card_agent_lane_source_admission as admission
import card_agent_lanes as lanes
import card_agent_optimistic_capability as capability
import card_agent_store as store
from card_agent_claim_ready import ready
from card_agent_lane_runner import Parent

deliver = importlib.import_module("card-agent-lane-publish").deliver


SNAPSHOT_UPDATED_AT = "2026-08-27T21:05:41.765+00:00"


def reversible_and_digital_source_files():
    """The fixture set plus a reversible printing and a digital-only printing."""
    packed, files = source_files()
    cards = [json.loads(line) for line in gzip.decompress(packed).splitlines()]
    reversible = {key: value for key, value in cards[0].items() if key not in ("oracle_id", "name")}
    reversible.update(id="printing-reversible", collector_number="9", layout="reversible_card",
                      name="Card 1", card_faces=[{"oracle_id": cards[0]["oracle_id"], "name": "Card 1"},
                                                 {"oracle_id": cards[0]["oracle_id"], "name": "Card 1"}])
    digital = {**cards[1], "id": "printing-arena", "collector_number": "A-2", "games": ["arena"]}
    packed = gzip.compress("".join(json.dumps(card) + "\n" for card in cards + [reversible, digital]).encode(),
                           mtime=0)
    checksum = hashlib.sha256(packed).hexdigest()
    manifest = json.loads(files["research/snapshot-manifest.json"])
    manifest["entries"]["default_cards"]["sha256"] = checksum
    files["research/snapshot-manifest.json"] = json.dumps(manifest)
    collection = json.loads(files["fixtures/card-support/TST/collection.json"])
    files["fixtures/card-support/TST/collection.json"] = json.dumps({**collection, "membership_source_sha256": checksum})
    return packed, files


def source_files():
    cards = [{"oracle_id": f"30000000-0000-4000-8000-{index:012d}", "id": f"printing-{index}",
        "name": f"Card {index}", "set": "tst", "lang": "en", "collector_number": str(index),
        "type_line": "Creature — Human", "oracle_text": "", "power": "1", "toughness": "1", "keywords": [],
        # A released paper printing of a legal card, as the set importer selects.
        "layout": "normal", "games": ["paper"], "released_at": "1994-01-01", "legalities": {"vintage": "legal"}}
        for index in range(1, 9)]
    packed = gzip.compress("".join(json.dumps(card) + "\n" for card in cards).encode(), mtime=0)
    audit = {"schema_version": 3, "cards": [{"oracle_id": card["oracle_id"], "name": card["name"],
            "status": "parsed", "blockers": []} for card in cards]}
    return packed, {
        "research/snapshot-manifest.json": json.dumps({"entries": {"default_cards": {"sha256": hashlib.sha256(packed).hexdigest(),
                                                                                  "updated_at": SNAPSHOT_UPDATED_AT},
                                                                "oracle_cards": {"sha256": "a" * 64}}}),
        "fixtures/card-support/TST/collection.json": json.dumps({"set_code": "TST", "oracle_card_count": 8,
            "membership_source_sha256": hashlib.sha256(packed).hexdigest(), "oracle_sha256": "a" * 64}),
        "compliance/corpus.conf": 'suites = ["suites/sets/TST.conf"]\n',
        "compliance/suites/sets/TST.conf": 'set_code = "TST"\n',
        "fixtures/cards/sets/TST/audit.json": json.dumps(audit),
        "fixtures/cards/sets/TST/candidates.jsonl": "".join(json.dumps(card) + "\n" for card in cards),
        "fixtures/card-support/OLD/cards/40/40000000-0000-4000-8000-000000000001.json": json.dumps({
            "oracle_id": "40000000-0000-4000-8000-000000000001", "verification_status": "verified"}),
    }


def restamped_source_files(**printings):
    """The fixture set with Scryfall fields added to its printings, by collector number ("all": every one)."""
    packed, files = source_files()
    cards = [json.loads(line) for line in gzip.decompress(packed).splitlines()]
    for card in cards:
        card["set_type"] = "expansion"
        card.update(printings.get("all", {}), **printings.get(card["collector_number"], {}))
    packed = gzip.compress("".join(json.dumps(card) + "\n" for card in cards).encode(), mtime=0)
    checksum = hashlib.sha256(packed).hexdigest()
    manifest = json.loads(files["research/snapshot-manifest.json"])
    manifest["entries"]["default_cards"]["sha256"] = checksum
    files["research/snapshot-manifest.json"] = json.dumps(manifest)
    collection = json.loads(files["fixtures/card-support/TST/collection.json"])
    files["fixtures/card-support/TST/collection.json"] = json.dumps({**collection, "membership_source_sha256": checksum})
    return packed, files


def source_checkout(directory, packed, files):
    """A committed checkout of `files` with its snapshot where the dashboard reads it; (repo, base, snapshot)."""
    repo = Path(directory) / "repo"
    for name, content in files.items():
        (repo / name).parent.mkdir(parents=True, exist_ok=True)
        (repo / name).write_text(content)
    (repo / ".gitignore").write_text("research/snapshots/\n")
    for command in (("init", "--quiet"), ("add", "--all"),
                    ("-c", "user.name=t", "-c", "user.email=t@t", "commit", "--quiet", "-m", "fixture")):
        subprocess.run(("git", *command), cwd=repo, check=True)
    base = subprocess.run(("git", "rev-parse", "HEAD"), cwd=repo, check=True,
                          capture_output=True, text=True).stdout.strip()
    snapshot = repo / "research/snapshots/default-cards.jsonl.gz"
    snapshot.parent.mkdir(parents=True, exist_ok=True)
    snapshot.write_bytes(packed)
    return repo, base, snapshot


class SnapshotMembershipTests(unittest.TestCase):
    def read(self, packed, files):
        with tempfile.TemporaryDirectory() as directory:
            return admission.catalog_sources(*source_checkout(directory, packed, files), ["TST"])

    def test_members_are_the_importers_playable_paper_printings(self):
        """A reversible card's identity is on its faces; a digital-only printing is no set member."""
        inputs, frames, _, _ = self.read(*reversible_and_digital_source_files())
        printings = sorted(card["printing_id"] for card in inputs["catalogs"]["TST"]["cards"])
        self.assertIn("printing-reversible", printings)
        self.assertNotIn("printing-arena", printings)
        self.assertEqual(len(frames["TST"]["sources"]), 8)

    def test_un_set_and_acorn_members_stay_in_the_catalog_but_out_of_planning(self):
        """The pipeline defers an acorn card in any set and every card of a funny set; a black-border card of a
        normal set stays. The catalog, its pins and its statuses keep every member."""
        plain, _, _, _ = self.read(*source_files())
        inputs, frames, _, _ = self.read(*restamped_source_files(**{"2": {"security_stamp": "acorn"},
                                                                  "3": {"border_color": "black"}}))
        acorn = "30000000-0000-4000-8000-000000000002"
        self.assertEqual(frames["TST"]["excluded"], [acorn])
        self.assertEqual(len(frames["TST"]["sources"]), 8)
        self.assertEqual(plain["catalogs"]["TST"]["cards"], inputs["catalogs"]["TST"]["cards"])
        _, frames, _, _ = self.read(*restamped_source_files(all={"set_type": "funny", "border_color": "black"}))
        self.assertEqual(frames["TST"]["excluded"], sorted(frames["TST"]["sources"]))
        self.assertEqual(capability.canonical_pool(frames), [])


class SourceAdmissionTests(unittest.TestCase):
    def setUp(self):
        packed, extra = source_files()
        original = fixtures.publication.helpers.create_repo
        with mock.patch.object(fixtures.publication.helpers, "create_repo", side_effect=lambda path: original(path, extra=extra)):
            self.fixture = fixtures.LanePublicationTests()
            self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo, self.root, self.owner = self.fixture.db, self.fixture.repo, self.fixture.root, self.fixture.owner
        self.snapshot = self.root / "default-cards.jsonl.gz"
        self.snapshot.write_bytes(packed)
        self.approval = {"sets": ["TST"], "job_ids": ["tst-parsed-01", "tst-parsed-02"], "max_cards": 8,
                         "approved_by": "fixture-owner", "reason": "Approve eight exact fresh parsed consumers."}
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET target_epochs=24,config_json=? WHERE id=?",
                       (json.dumps({"workers": 6, "validators": 2, "max_cards": 12}), self.owner))
        continuation.initialize_budget(self.db, self.owner)
        lease = self.fixture.prepare()
        deliver(self.db, lease["token"], "publisher", self.fixture.base, self.repo, self.fixture.fixture.ledger)

    def plan(self, **kwargs):
        return admission.plan(self.db, self.repo, self.snapshot, lane_id="a", generation=1,
                              authority=self.owner, approval=kwargs.get("approval", self.approval))

    def state(self):
        with closing(adoption._open(self.db, readonly=True)) as db:
            return adoption.snapshot(db)

    def peer(self, count=1):
        job = copy.deepcopy(self.fixture.job)
        job["job_id"], job["base_ref"] = "peer-active", self.fixture.base
        job["cards"] = [{**job["cards"][0], "oracle_id": f"50000000-0000-4000-8000-{i:012d}"} for i in range(count)]
        job["path_grant"] = {"exact": ["peer.txt"], "required": ["peer.txt"], "max_changed_files": 1}
        job["claims"] = {"semantic": [], "serialized_boundaries": [], "source_domains": []}
        with closing(store.connect(self.db)) as db, db:
            coordinator.insert_job(db, "drk-wave", job)
            lanes.assign_jobs(db, "b", 1, [job["job_id"]], self.owner)
        if count == 1:
            claimed = coordinator.claim_job(self.db, "peer-worker", None, 3600, authority=self.owner,
                                            lane_id="b", generation=1, job_ids=[job["job_id"]], base_commit=self.fixture.base)
            self.assertIsNotNone(claimed)
            store.start_attempt(self.db, job["job_id"], "peer-worker", "peer-attempt", kind=job["job_kind"], base_commit=self.fixture.base)
        return job

    def test_plan_is_read_only_apply_reserves_once_and_actual_jobs_lease_with_peer_live(self):
        peer = self.peer()
        before = self.state()
        manifest = self.plan()
        self.assertEqual(self.state(), before)
        # A disjoint heartbeat between plan/apply must not invalidate this scope.
        store.renew_lease(self.db, "job", peer["job_id"], "peer-worker", 3600, authority=self.owner, attempt_id="peer-attempt")
        with closing(store.connect(self.db)) as db:
            peer_lane = lanes.lane(db, "b")
            peer_rows = [dict(row) for row in db.execute("SELECT * FROM attempts WHERE job_id=?", (peer["job_id"],))]
            original = dict(db.execute("SELECT * FROM jobs WHERE id=?", (self.fixture.job_id,)).fetchone())
        result = admission.apply(self.db, manifest)
        self.assertEqual((result["status"], result["generation"], result["card_count"]), ("admitted", 2, 8))
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "b"), peer_lane)
            self.assertEqual([dict(row) for row in db.execute("SELECT * FROM attempts WHERE job_id=?", (peer["job_id"],))], peer_rows)
            self.assertEqual(dict(db.execute("SELECT * FROM jobs WHERE id=?", (self.fixture.job_id,)).fetchone()), original)
            self.assertEqual(lanes.lane(db, "a")["source_digests"], {"DRK": "b" * 64, "TST": store.sha256(self.snapshot)})
            self.assertEqual(continuation.budget(db, self.owner)["allocated_epochs"], 3)
            for job_id in result["job_ids"]:
                row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
                self.assertTrue(ready(db, row, self.owner, lane_id="a", generation=2, scoped_base=self.fixture.target))
        before_duplicate = self.state()
        self.assertEqual(admission.apply(self.db, manifest)["status"], "already-admitted")
        self.assertEqual(self.state(), before_duplicate)
        started = []
        parent = Parent(self.db, self.owner, self.repo, self.root / "state", self.root / "slots",
                        self.fixture.fixture.ledger, lambda command: started.append(command))
        parent.launch_editors()
        self.assertEqual(set(parent.editors), set(result["job_ids"]))
        self.assertTrue(all(command[command.index("--lane-id") + 1] == "a" for command in started))
        for index, job_id in enumerate(result["job_ids"]):
            claimed = coordinator.claim_job(self.db, f"new-worker-{index}", None, 3600, authority=self.owner,
                lane_id="a", generation=2, job_ids=[job_id], base_commit=self.fixture.target)
            self.assertEqual(claimed["job_id"], job_id)
            store.start_attempt(self.db, job_id, f"new-worker-{index}", f"new-attempt-{index}",
                                kind=claimed["job_kind"], base_commit=self.fixture.target)

    def test_changed_publication_main_pins_catalog_and_source_reject(self):
        manifest = self.plan()
        for sql, args in (
            ("UPDATE canary_runs SET current_base=? WHERE id=?", (self.fixture.base, self.owner)),
            ("UPDATE pipeline_lanes SET source_digests_json='{}' WHERE id='a'", ()),
            ("UPDATE lane_publications SET receipt_digest=NULL WHERE lane_id='a'", ()),
        ):
            with self.subTest(sql=sql), closing(store.connect(self.db)) as db:
                # Reuse the manifest against a committed disposable DB copy.
                scratch = self.root / "changed.sqlite"
                with closing(store.connect(scratch)) as copy_db:
                    db.backup(copy_db)
                with closing(store.connect(scratch)) as copy_db, copy_db:
                    copy_db.execute(sql, args)
                with mock.patch.object(admission.adoption, "_open", side_effect=lambda path, **kw: store.connect(scratch)):
                    with self.assertRaises(ValueError):
                        admission.apply(self.db, manifest)
                scratch.unlink()
        changed = copy.deepcopy(manifest)
        changed["inputs"]["catalogs"]["TST"]["files"]["fixtures/cards/sets/TST/audit.json"] = "f" * 64
        with self.assertRaisesRegex(ValueError, "plan changed"):
            admission.apply(self.db, changed)
        self.snapshot.write_bytes(b"different snapshot")
        with self.assertRaisesRegex(ValueError, "snapshot differs"):
            admission.apply(self.db, manifest)

    def test_late_boundary_or_claim_race_rolls_back_every_row(self):
        manifest = self.plan()
        original = admission.plan
        for change in ("UPDATE canary_runs SET current_base='" + self.fixture.base + "' WHERE id='" + self.owner + "'",
                       "INSERT INTO owner_reservations VALUES('oracle:30000000-0000-4000-8000-000000000001','peer','held',NULL,'now','now')"):
            def race(*args, **kwargs):
                checked = original(*args, **kwargs)
                with closing(store.connect(self.db)) as db, db:
                    db.execute(change)
                return checked
            with mock.patch.object(admission, "plan", side_effect=race), self.assertRaises(ValueError):
                admission.apply(self.db, manifest)
            with closing(store.connect(self.db)) as db, db:
                self.assertEqual(lanes.lane(db, "a")["generation"], 1)
                self.assertFalse(db.execute("SELECT 1 FROM set_inventory WHERE set_code='TST'").fetchone())
                db.execute("UPDATE canary_runs SET current_base=? WHERE id=?", (self.fixture.target, self.owner))
                db.execute("DELETE FROM owner_reservations WHERE owner='peer'")

    def test_injected_final_event_failure_rolls_back_inventory_claims_and_reservation(self):
        manifest, before = self.plan(), self.state()
        original = store.record_event
        def fail(db, entity, identity, event, value):
            if event == admission.EVENT:
                raise ValueError("injected final event failure")
            return original(db, entity, identity, event, value)
        with mock.patch.object(store, "record_event", side_effect=fail), self.assertRaisesRegex(ValueError, "injected"):
            admission.apply(self.db, manifest)
        self.assertEqual(self.state(), before)
        self.assertEqual(admission.apply(self.db, manifest)["status"], "admitted")

    def test_racing_duplicate_apply_spends_only_one_cohort(self):
        manifest = self.plan()
        barrier, original = threading.Barrier(2), admission.plan
        def checked(*args, **kwargs):
            value = original(*args, **kwargs)
            barrier.wait(timeout=30)
            return value
        with mock.patch.object(admission, "plan", side_effect=checked), ThreadPoolExecutor(max_workers=2) as pool:
            results = list(pool.map(lambda _: admission.apply(self.db, manifest), range(2)))
        self.assertEqual(sorted(result["status"] for result in results), ["admitted", "already-admitted"])
        with closing(store.connect(self.db)) as db:
            self.assertEqual(continuation.budget(db, self.owner)["allocated_epochs"], 3)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type=?", (admission.EVENT,)).fetchone()[0], 1)

    def test_corrupt_real_publication_receipt_rejects_without_mutation(self):
        manifest = self.plan()
        with closing(store.connect(self.db)) as db:
            path = continuation.artifact(db, manifest["publication"]["receipt_digest"])
        path.write_text("{}")
        before = self.state()
        with self.assertRaisesRegex(ValueError, "corrupt"):
            admission.apply(self.db, manifest)
        self.assertEqual(self.state(), before)

    def test_global_horizon_and_parent_reservations_do_not_expand(self):
        manifest = self.plan()
        self.peer(17)
        before = self.state()
        with self.assertRaisesRegex(ValueError, "horizon"):
            admission.apply(self.db, manifest)
        self.assertEqual(self.state(), before)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET target_epochs=2 WHERE id=?", (self.owner,))
            db.execute("UPDATE events SET payload_json=json_set(payload_json,'$.target_epochs',2) WHERE event_type=?", (continuation.BUDGET,))
        with self.assertRaisesRegex(ValueError, "budget is exhausted"):
            self.plan()

    def test_old_attempted_or_implemented_card_and_nonexact_packet_refuse(self):
        altered = copy.deepcopy(self.approval)
        altered["job_ids"] = ["tst-parsed-03"]
        with self.assertRaisesRegex(ValueError, "exact deterministic"):
            self.plan(approval=altered)
        altered = copy.deepcopy(self.approval)
        altered["max_cards"] = 7
        with self.assertRaisesRegex(ValueError, "explicit approval"):
            self.plan(approval=altered)
        job = self.plan()["inputs"]["jobs"][0]
        with closing(store.connect(self.db)) as db, db:
            old = copy.deepcopy(job)
            old["job_id"] = "old-terminal-source"
            coordinator.insert_job(db, "drk-wave", old)
            db.execute("UPDATE jobs SET status='needs_review' WHERE id=?", (old["job_id"],))
            db.execute("DELETE FROM claims WHERE job_id=?", (old["job_id"],))
        with self.assertRaisesRegex(ValueError, "previously attempted inventory|prior job history"):
            self.plan()

    def test_global_implemented_catalog_missing_suite_and_unaccepted_base_refuse(self):
        helpers = fixtures.publication.helpers
        target = helpers.commit_change(self.repo, self.fixture.target,
            "fixtures/card-support/OLD/cards/30/30000000-0000-4000-8000-000000000001.json",
            json.dumps({"oracle_id": "30000000-0000-4000-8000-000000000001", "verification_status": "verified"}))
        with self.assertRaisesRegex(ValueError, "already implemented"):
            admission._catalogs(self.repo, target, self.snapshot, self.approval)
        target = helpers.commit_change(self.repo, self.fixture.target, "compliance/corpus.conf", "suites = []\n")
        with self.assertRaisesRegex(ValueError, "compliance registration"):
            admission._catalogs(self.repo, target, self.snapshot, self.approval)
        # A real Git commit or green-wave row is not a trusted published edge.
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET current_base=? WHERE id=?", (target, self.owner))
            db.execute("INSERT INTO waves(id,set_code,base_commit,green_base,created_at) VALUES('fake-green','TST',?,1,'now')", (target,))
        with self.assertRaisesRegex(ValueError, "exact current accepted delivery"):
            self.plan()

    def test_unsettled_lane_and_exact_lane_card_budget_refuse(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='queued' WHERE id=?", (self.fixture.job_id,))
        with self.assertRaisesRegex(ValueError, "unsettled"):
            self.plan()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='promoted' WHERE id=?", (self.fixture.job_id,))
            db.execute("UPDATE canary_runs SET config_json=json_set(config_json,'$.max_cards',4) WHERE id=?", (self.owner,))
        with self.assertRaisesRegex(ValueError, "lane card budget"):
            self.plan()


if __name__ == "__main__":
    unittest.main()
