"""A real retired lineage adopts published sources without recycling work."""

from contextlib import closing, contextmanager
import copy
import importlib
import json
from types import SimpleNamespace
import unittest
from unittest import mock

import card_agent_catalog_proof as proof
import card_agent_catalog_publication as catalog
import card_agent_lane_continuation as continuation
import card_agent_lane_generation as generation
import card_agent_lane_packet_admission as packets
import card_agent_lane_publication as publication
import card_agent_lane_retirement_cohort as retired_cohort
import card_agent_lane_settled_admission as admission
import card_agent_lane_source_admission as sources
import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_worksets as worksets
import card_agent_workset_admission as workset_admission
import card_agent_workset_refill as refill
import card_agent_workset_settlement as settlement
from card_agent_semantic_gate import git
from test_card_agent_staging import coordinator
import test_card_agent_epoch_repair as epoch_fixture
import test_card_agent_lane_retirement as retirement_fixture
import test_card_agent_catalog_publication as catalog_fixture
import test_card_agent_publish as publish_fixture
from test_card_agent_lane_source_admission import source_files
from card_agent_fixtures import WORKSETS as workset_fixture

builder = importlib.import_module("card-agent-epoch-build")
deliver = importlib.import_module("card-agent-lane-publish").deliver


class SettledAdmissionTests(unittest.TestCase):
    def setUp(self):
        packed, files = source_files()
        extras = {p: files.pop(p) for p in list(files) if p.startswith(("research/", "fixtures/card-support/OLD/"))}
        extras.update({proof.inventory.POLICY: json.dumps({"schema_version": 1, "canonical_stage": "workspace-tests",
            "required": [], "selected_tests": [], "selected_test_count": 0, "selected_tests_sha256": proof.inventory.digest([])}),
            "compliance/corpus.conf": "suites = []\n", proof.ADAPTER: 'const PRINTING: &[&str] = &[\n    "tcgplayer_id",\n];\n',
            proof.ADAPTER_TESTS: "#[test]\nfn existing_adapter_test() {}\n"})
        create = epoch_fixture.create_repo
        def source_repo(path):
            repo, _ = create(path)
            for name, content in extras.items():
                target = repo / name
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text(content)
            git(repo, "add", "--all")
            git(repo, "commit", "--quiet", "-m", "Fixture initial source and verification owners")
            return repo, git(repo, "rev-parse", "HEAD")
        create_lane = lanes.create_lane
        with mock.patch.object(epoch_fixture, "create_repo", side_effect=source_repo), mock.patch.object(
                lanes, "create_lane", side_effect=lambda *args, **kwargs: create_lane(*args, **kwargs, lane_limit=3)):
            self.retired = retirement_fixture.LaneRetirementTests()
            self.retired.setUp()
        self.addCleanup(self.retired.doCleanups)
        self.db, self.repo, self.root = self.retired.db, self.retired.repo, self.retired.root
        self.owner, self.base = self.retired.owner, self.retired.fixture.base
        self.workflow = git(self.repo, "rev-parse", "HEAD")
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET target_epochs=24,config_json=? WHERE id=?", (store.canonical_json(
                {"workflow_commit": self.workflow, "workers": 6, "validators": 2, "max_cards": 12}), self.owner))
            lanes.create_lane(db, "c", self.owner, self.base, {"FEM": "a" * 64}, lane_limit=3)
        continuation.initialize_budget(self.db, self.owner)
        plan = self.retired.enqueue()
        self.retired.finish(plan)
        self.retirement = self.retired.apply(plan)
        self.source = epoch_fixture.job("FEM", "old-parked", "60000000-0000-4000-8000-000000000001", "cards/old-parked.txt")
        self.source["base_ref"] = self.base
        with closing(store.connect(self.db)) as db, db:
            coordinator.insert_job(db, "fem-wave", self.source)
            card = self.source["cards"][0]
            db.execute("INSERT INTO card_identities(oracle_id,name,implementation_status,created_at,updated_at) "
                       "VALUES(?,?,'unimplemented',?,?)", (card["oracle_id"], card["name"], store.now(), store.now()))
            db.execute("INSERT INTO card_sets(oracle_id,set_code) VALUES(?,'FEM')", (card["oracle_id"],))
            db.execute("UPDATE jobs SET status='needs_review' WHERE id=?", (self.source["job_id"],))
        opened = retired_cohort.open_fresh(self.db, "a", 2, self.owner, self.repo)
        with closing(store.connect(self.db)) as db:
            found = admission.settled.foundation.discover(db, self.base, self.repo, lane_id="a", generation=2)
        self.assertEqual(opened["status"], "next-cohort", found)
        plan = worksets.enqueue(self.db, self.source["job_id"], self.base, repo=self.repo,
                                owner=self.owner, lane_id="a", generation=3)
        with closing(store.connect(self.db)) as db, db:
            store.record_event(db, "lane", "a", "workset-dispatch-started",
                {"epoch_id": None, "base_commit": self.base, "workers": 6, "lane_id": "a", "generation": 3})
        adapter = workset_fixture.WorksetTests()
        adapter.db, adapter.repo, adapter.root, adapter.base = self.db, self.repo, self.root, self.base
        adapter.finish(plan, adapter.result(plan, "park"), authority=self.owner)
        worksets.collect(self.db, self.source["job_id"], self.repo, owner=self.owner, lane_id="a", generation=3)
        self.park_review = plan["job_id"]
        self._settled_editor(adapter)
        self._publish_catalog(packed, files)

    def _settled_editor(self, adapter):
        self.spent = epoch_fixture.job("FEM", "spent", "60000000-0000-4000-8000-000000000002", "compliance/cases/sets/FEM/spent.mtg")
        self.spent["base_ref"] = self.base
        with closing(store.connect(self.db)) as db, db:
            coordinator.insert_job(db, "fem-wave", self.spent)
            card = self.spent["cards"][0]
            db.execute("INSERT INTO card_identities(oracle_id,name,implementation_status,created_at,updated_at) "
                       "VALUES(?,?,'unimplemented',?,?)", (card["oracle_id"], card["name"], store.now(), store.now()))
            db.execute("INSERT INTO card_sets(oracle_id,set_code) VALUES(?,'FEM')", (card["oracle_id"],))
            db.execute("UPDATE jobs SET status='needs_review' WHERE id=?", (self.spent["job_id"],))
        scope = dict(owner=self.owner, lane_id="a", generation=3)
        plan = worksets.enqueue(self.db, self.spent["job_id"], self.base, repo=self.repo, **scope)
        adapter.finish(plan, adapter.result(plan, "admit"), authority=self.owner)
        collected = worksets.collect(self.db, self.spent["job_id"], self.repo, **scope)
        self.assertEqual(collected["status"], "ready", collected)
        outcome = workset_admission.admit(self.db, self.spent["job_id"], self.repo, self.root / "admissions", **scope)
        self.editor_id = outcome["job_id"]
        job = coordinator.claim_job(self.db, "old-editor", None, 3600, authority=self.owner, lane_id="a", generation=3,
                                    job_ids=[self.editor_id], base_commit=self.base)
        self.assertIsNotNone(job)
        store.start_attempt(self.db, self.editor_id, "old-editor", "old-editor-attempt", kind=job["job_kind"], base_commit=self.base)
        result = {"contract": "card-edit-result-v1", "schema_version": 1, "job_id": self.editor_id,
            "decision": "needs_review", "summary": "The necessary invocation owner is outside the exact grant.",
            "reason": "Retain the terminal result for a permanent park.", "commit_message": "", "case_ids": [],
            "test_filters": [], "changed_semantics": [], "changed_serialization": [], "remaining_clauses": ["Card remains unsupported."]}
        path = self.root / "terminal-result.json"
        path.write_text(json.dumps(result))
        coordinator.finish_job(self.db, self.editor_id, "old-editor", path, attempt_id="old-editor-attempt",
            attempt_state={"schema_version": 1, "stage": "needs_review", "result": result, "worktree_retained": False})
        refill.park(self.db, self.spent["job_id"], "Retain terminal candidate-free work", base=self.base, **scope)
        self.settlement = settlement.prepare(self.db, self.spent["job_id"], base=self.base, **scope)
        settlement.apply(self.db, self.settlement)

    def _publish_catalog(self, packed, files):
        """Use actual accepted delivery, catalog review, gate and shared publisher."""
        native = publish_fixture.TrustedPublisherTests()
        native.database, native.repo, native.root = self.db, self.repo, self.root
        native.ledger, native.remote = self.root / "ledger", self.root / "remote.git"
        epoch_fixture.run(("git", "init", "--quiet", "--bare", str(native.remote)), self.root)
        git(self.repo, "remote", "add", "origin", str(native.remote))
        git(self.repo, "push", "--quiet", "origin", self.base + ":refs/heads/main")
        build, target, _ = native.seed_delivery("first", self.base, "FEM", "70000000-0000-4000-8000-000000000001")
        with closing(store.connect(self.db)) as db, db:
            epoch_id = db.execute("SELECT epoch_id FROM epoch_builds WHERE id=?", (build,)).fetchone()[0]
            candidate = db.execute("SELECT c.* FROM candidates c JOIN epoch_candidates e ON e.candidate_id=c.id WHERE e.epoch_id=?",
                                   (epoch_id,)).fetchone()
            job = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (candidate["job_id"],)).fetchone()[0])
            db.execute("UPDATE jobs SET status='verified-candidate' WHERE id=?", (job["job_id"],))
            db.execute("UPDATE candidates SET status='verified' WHERE id=?", (candidate["id"],))
            db.execute("UPDATE epochs SET status='frozen',integration_head=NULL,delivery_commit=NULL,source_digests_json=? WHERE id=?",
                       (store.canonical_json({"FEM": "a" * 64}), epoch_id))
            db.execute("UPDATE epoch_builds SET status='ready' WHERE id=?", (build,))
            for key, kind in store.job_requirement_rows(job):
                db.execute("INSERT INTO claims(claim_key,job_id,claim_kind) VALUES(?,?,?)", (key, job["job_id"], kind))
            lanes.bind_jobs(db, "c", 1, [job["job_id"]], self.owner)
            lanes.attach_epoch(db, "c", 1, epoch_id, self.owner)
            lanes.bind_jobs(db, "c", 1, [native.report()["semantic_reviews"][0]["job_id"]], self.owner, role="review")
        builder.accept_build(self.db, build, self.repo)
        with closing(store.connect(self.db)) as db, db:
            publication.mark_ready(db, "c", 1, build, self.owner)
            lease = publication.acquire_publisher(db, "c", 1, self.owner, "publisher", self.base)
        deliver(self.db, lease["token"], "publisher", self.base, self.repo, native.ledger)
        fixture = catalog_fixture.CatalogPublicationTests()
        fixture.db, fixture.repo, fixture.root, fixture.authority = self.db, self.repo, self.root, self.owner
        fixture.ledger, fixture.base = native.ledger, target
        fixture.lane = SimpleNamespace(build=build)
        fixture.executor = self.root / "executor"
        epoch_fixture.run(("git", "clone", "--quiet", "--no-local", str(self.repo), str(fixture.executor)), self.root)
        git(fixture.executor, "fetch", "--quiet", str(self.repo), self.workflow)
        git(fixture.executor, "checkout", "--quiet", "--detach", self.workflow)
        fixture.snapshot = self.root / "snapshot.gz"
        fixture.snapshot.write_bytes(packed)
        fixture.target = fixture.commit(files)
        fixture.directory = self.root / "catalog"
        prepared = fixture.ready()
        fixture.publish(prepared)
        self.catalog_id, self.snapshot, self.target = prepared["catalog_id"], fixture.snapshot, fixture.target
        approved = {"sets": ["TST"], "job_ids": ["tst-parsed-01"], "max_cards": 4,
                    "approved_by": "fixture-owner", "reason": "Approve exact first four new catalog cards"}
        manifest = sources.plan(self.db, self.repo, self.snapshot, lane_id="c", generation=1,
                                authority=self.owner, approval=approved)
        sources.apply(self.db, manifest)
        self.approval = {"sets": ["TST"], "max_cards": 4, "approved_by": "fixture-owner",
                         "reason": "Approve disjoint fresh cards after permanently settled old work"}

    def plan(self):
        return admission.plan(self.db, self.repo, self.snapshot, lane_id="a", generation=3, authority=self.owner,
                              approval=self.approval, catalog_id=self.catalog_id, donor_lane="c")

    def test_real_retirement_catalog_and_claim_preserve_history(self):
        with closing(store.connect(self.db)) as db:
            peer_id = db.execute("SELECT job_id FROM lane_jobs WHERE lane_id='c' AND generation=2").fetchone()[0]
            old_budget = continuation.budget(db, self.owner)
            old_counts = tuple(db.execute("SELECT COUNT(*),SUM(status='completed') FROM epochs").fetchone())
            self.assertTrue(db.execute("SELECT 1 FROM claims WHERE job_id=? AND claim_kind<>'oracle'", (self.source["job_id"],)).fetchone())
        peer = coordinator.claim_job(self.db, "peer", None, 3600, authority=self.owner, lane_id="c", generation=2,
                                    job_ids=[peer_id], base_commit=self.target)
        self.assertIsNotNone(peer)
        store.start_attempt(self.db, peer_id, "peer", "peer-attempt", kind=peer["job_kind"], base_commit=self.target)
        manifest = self.plan()
        store.renew_lease(self.db, "job", peer_id, "peer", 3600, authority=self.owner, attempt_id="peer-attempt")
        with closing(store.connect(self.db)) as db:
            peer_rows = [dict(db.execute("SELECT * FROM jobs WHERE id=?", (peer_id,)).fetchone()),
                         dict(db.execute("SELECT * FROM attempts WHERE id='peer-attempt'").fetchone()), lanes.lane(db, "c")]
        result = admission.apply(self.db, manifest)
        self.assertEqual((result["status"], result["generation"], result["card_count"]), ("admitted", 4, 4))
        self.assertEqual(admission.apply(self.db, manifest)["status"], "already-admitted")
        with closing(store.connect(self.db)) as db:
            saved = lanes.require_lane(db, "a", 4, self.owner)
            self.assertEqual(saved["base_commit"], self.target)
            self.assertEqual(admission.settled.history(db, "a", 3), manifest["boundary"]["history"])
            self.assertEqual(tuple(db.execute("SELECT COUNT(*),SUM(status='completed') FROM epochs").fetchone()), old_counts)
            self.assertEqual(continuation.budget(db, self.owner)["allocated_epochs"], old_budget["allocated_epochs"] + 1)
            self.assertEqual(peer_rows, [dict(db.execute("SELECT * FROM jobs WHERE id=?", (peer_id,)).fetchone()),
                             dict(db.execute("SELECT * FROM attempts WHERE id='peer-attempt'").fetchone()), lanes.lane(db, "c")])
            self.assertEqual(packets._source_receipts(db, self.db, saved, ["TST"])[0]["manifest_sha256"], sources.digest(manifest))
        job = coordinator.claim_job(self.db, "fresh-editor", None, 3600, authority=self.owner, lane_id="a", generation=4,
            job_ids=result["job_ids"], base_commit=self.target)
        self.assertIsNotNone(job)
        store.start_attempt(self.db, job["job_id"], "fresh-editor", "fresh-attempt", kind=job["job_kind"], base_commit=self.target)
        self.assertEqual(generation.advanced(self.db, self.owner, manifest["boundary"]["lane"])["generation"], 4)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(admission.settled.history(db, "a", 3), manifest["boundary"]["history"])
        with mock.patch.object(admission.settled.foundation, "discover", side_effect=AssertionError("sealed packet must not discover old foundations")):
            refill.refill_lane(self.db, self.target, self.repo, owner=self.owner, lane_id="a", generation=4)

    @contextmanager
    def restored(self):
        checkpoint = self.root / "test-checkpoint.sqlite"
        with closing(store.connect(self.db)) as db, closing(store.connect(checkpoint)) as saved:
            db.backup(saved)
        try:
            yield
        finally:
            with closing(store.connect(checkpoint)) as saved, closing(store.connect(self.db)) as db:
                saved.backup(db)

    def state(self):
        with closing(store.connect(self.db)) as db:
            return {row[0]: [tuple(r) for r in db.execute('SELECT * FROM "' + row[0] + '" ORDER BY rowid')]
                    for row in db.execute("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")}

    def test_changed_settlement_park_lifetime_workflow_and_publication_reject_without_writes(self):
        manifest = self.plan()
        cases = [
            ("UPDATE events SET payload_json=json_set(payload_json,'$.sha256','changed') WHERE event_type=?", (settlement.EVENT,)),
            ("UPDATE jobs SET result_json='{}' WHERE id=?", (self.park_review,)),
            ("UPDATE jobs SET automatic_edit_retries=automatic_edit_retries+1 WHERE id=?", (self.editor_id,)),
            ("UPDATE candidate_lifecycle SET expires_after_epoch=expires_after_epoch+1 WHERE candidate_id=?",
             (self.retired.fixture.first.candidate,)),
            ("UPDATE canary_runs SET config_json=json_set(config_json,'$.workflow_commit',?) WHERE id=?", ("f" * 40, self.owner)),
            ("UPDATE canary_runs SET current_base=? WHERE id=?", ("f" * 40, self.owner)),
            ("UPDATE pipeline_lanes SET source_digests_json='{}' WHERE id='a'", ()),
            ("UPDATE events SET payload_json=json_set(payload_json,'$.delivery_commit','changed') WHERE entity_type=? AND event_type=?",
             (catalog.proof.ENTITY, catalog.proof.PUBLISHED)),
            ("UPDATE attempts SET stage='editing' WHERE job_id=(SELECT id FROM jobs WHERE id LIKE 'catalog-review-%')", ()),
        ]
        for sql, args in cases:
            with self.subTest(sql=sql), self.restored():
                with closing(store.connect(self.db)) as db, db:
                    db.execute(sql, args)
                before = self.state()
                with self.assertRaises((ValueError, KeyError)):
                    admission.apply(self.db, manifest)
                self.assertEqual(self.state(), before)

    def test_writer_cas_rejects_old_enqueue_dependency_candidate_event_and_claim_races(self):
        manifest, prepare = self.plan(), admission.plan
        cases = [
            ("UPDATE jobs SET status='queued' WHERE id=?", (self.park_review,)),
            ("INSERT INTO dependencies(job_id,dependency_id) VALUES(?,?)", (self.source["job_id"], self.editor_id)),
            ("UPDATE candidate_lifecycle SET refresh_generation=refresh_generation+1", ()),
            ("INSERT INTO events(created_at,entity_type,entity_id,event_type,payload_json) VALUES(?,'candidate',?,'changed','{}')",
             (store.now(), self.retired.fixture.first.candidate)),
            ("UPDATE claims SET job_id=? WHERE claim_key=?", (self.editor_id, "path:" + self.source["path_grant"]["exact"][0])),
        ]
        for sql, args in cases:
            with self.subTest(sql=sql), self.restored():
                def race(*a, **kw):
                    value = prepare(*a, **kw)
                    with closing(store.connect(self.db)) as db, db:
                        db.execute(sql, args)
                    return value
                with mock.patch.object(admission, "plan", side_effect=race), self.assertRaises(ValueError):
                    admission.apply(self.db, manifest)
                with closing(store.connect(self.db)) as db:
                    self.assertEqual(lanes.lane(db, "a")["generation"], 3)
                    self.assertFalse(db.execute("SELECT 1 FROM events WHERE event_type=?", (admission.CLOSED,)).fetchone())

    def test_post_apply_history_or_reservation_tampering_fences_parent_and_worker(self):
        manifest = self.plan()
        admission.apply(self.db, manifest)
        cases = [
            ("UPDATE jobs SET status='queued' WHERE id=?", (self.park_review,)),
            ("UPDATE candidate_lifecycle SET expires_after_epoch=expires_after_epoch+1", ()),
            ("UPDATE events SET payload_json=json_set(payload_json,'$.card_count',1) WHERE event_type=?", (admission.EVENT,)),
            ("UPDATE events SET payload_json=json_set(payload_json,'$.discovered_sources',json('[]')) WHERE event_type=? "
             "AND entity_id='a' AND json_extract(payload_json,'$.generation')=4", (continuation.RESERVED,)),
            ("DELETE FROM claims WHERE job_id=?", (self.source["job_id"],)),
        ]
        for sql, args in cases:
            with self.subTest(sql=sql), self.restored():
                with closing(store.connect(self.db)) as db, db:
                    db.execute(sql, args)
                with self.assertRaises(ValueError):
                    generation.advanced(self.db, self.owner, manifest["boundary"]["lane"])
                with closing(store.connect(self.db)) as db, self.assertRaises(ValueError):
                    lanes.require_lane(db, "a", 4, self.owner)

    def test_duplicate_rollback_and_budget_or_ownership_exhaustion(self):
        manifest = self.plan()
        before = self.state()
        with mock.patch.object(packets, "insert_packets", side_effect=ValueError("injected insertion failure")):
            with self.assertRaisesRegex(ValueError, "injected"):
                admission.apply(self.db, manifest)
        self.assertEqual(self.state(), before)
        with self.restored():
            with closing(store.connect(self.db)) as db, db:
                remaining = continuation.budget(db, self.owner)
                for number in range(remaining["remaining_epochs"]):
                    store.record_event(db, "lane", "c", continuation.RESERVED,
                        {"authority": self.owner, "lane_id": "c", "generation": 100 + number,
                         "budget_event_id": remaining["budget_event_id"]})
            with self.assertRaisesRegex(ValueError, "budget is exhausted"):
                admission.apply(self.db, manifest)
        with self.restored():
            with closing(store.connect(self.db)) as db, db:
                key, kind = store.job_requirement_rows(manifest["inputs"]["jobs"][0])[0]
                db.execute("INSERT INTO claims(claim_key,job_id,claim_kind) VALUES(?,?,?)", (key, self.source["job_id"], kind))
            with self.assertRaises(ValueError):
                admission.apply(self.db, manifest)
        admission.apply(self.db, manifest)
        before = self.state()
        self.assertEqual(admission.apply(self.db, manifest)["status"], "already-admitted")
        self.assertEqual(self.state(), before)


if __name__ == "__main__":
    unittest.main()
