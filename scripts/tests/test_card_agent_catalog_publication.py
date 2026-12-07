"""Catalogs use real disposable publication and ordinary shared review claims."""

from contextlib import closing, redirect_stdout
import copy
import importlib
import io
import json
from pathlib import Path
import sys
from types import SimpleNamespace
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from card_agent_fixtures import LANE_PUBLICATION as fixtures
from test_card_agent_lane_source_admission import source_files
from test_card_agent_staging import coordinator
import card_agent_catalog_proof as proof
import card_agent_catalog_publication as catalog
import card_agent_lane_claims as claims
import card_agent_lane_continuation as continuation
import card_agent_lane_source_admission as sources
import card_agent_lanes as lanes
import card_agent_publish as publisher
import card_agent_review as review
import card_agent_store as store
from card_agent_profiles import invocation, lane_receipt

deliver = importlib.import_module("card-agent-lane-publish").deliver
helpers = fixtures.publication.helpers


class CatalogPublicationTests(unittest.TestCase):
    def setUp(self):
        packed, self.files = source_files()
        policy = {"schema_version": 1, "canonical_stage": "workspace-tests", "required": [],
                  "selected_tests": [], "selected_test_count": 0, "selected_tests_sha256": proof.inventory.digest([])}
        extras = {path: self.files.pop(path) for path in list(self.files)
                  if path.startswith(("research/", "fixtures/card-support/OLD/"))}
        extras.update({proof.inventory.POLICY: json.dumps(policy), "compliance/corpus.conf": "suites = []\n",
                       proof.ADAPTER: 'const PRINTING: &[&str] = &[\n    "tcgplayer_id",\n];\n',
                       proof.ADAPTER_TESTS: "#[test]\nfn existing_adapter_test() {}\n"})
        original = helpers.create_repo
        with mock.patch.object(helpers, "create_repo", side_effect=lambda path: original(path, extra=extras)):
            self.lane = fixtures.LanePublicationTests()
            self.lane.setUp()
        self.addCleanup(self.lane.doCleanups)
        self.db, self.repo, self.root, self.authority = self.lane.db, self.lane.repo, self.lane.root, self.lane.owner
        self.ledger = self.lane.fixture.ledger
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET target_epochs=24,config_json=? WHERE id=?",
                       (json.dumps({"workers": 6, "validators": 2, "max_cards": 12}), self.authority))
        continuation.initialize_budget(self.db, self.authority)
        lease = self.lane.prepare()
        deliver(self.db, lease["token"], "publisher", self.lane.base, self.repo, self.ledger)
        self.base = self.lane.target
        self.executor = self.root / "executor"
        helpers.run(("git", "clone", "--quiet", "--no-local", str(self.repo), str(self.executor)), self.root)
        with closing(store.connect(self.db)) as db, db:
            config = json.loads(lanes._parent(db, self.authority)["config_json"])
            config["workflow_commit"] = self.base
            db.execute("UPDATE canary_runs SET config_json=? WHERE id=?", (store.canonical_json(config), self.authority))
        self.snapshot = self.root / "snapshot.gz"
        self.snapshot.write_bytes(packed)
        self.target = self.commit(self.files)
        self.directory = self.root / "catalog"

    def commit(self, files):
        for name, content in files.items():
            path = self.repo / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content)
        helpers.run(("git", "add", "--all"), self.repo)
        helpers.run(("git", "commit", "--quiet", "-m", "Fixture exact catalog"), self.repo)
        return publisher.git(self.repo, "rev-parse", "HEAD")

    def prepare(self, prerequisite=None, characterization=None):
        return catalog.prepare(self.db, self.repo, self.target, ["TST"], self.snapshot, self.lane.build,
                               self.authority, self.directory, approved_by="fixture-owner", reason="Approve exact additive source catalog",
                               executor_repo=self.executor, prerequisite=prerequisite, characterization=characterization)

    def native_proof_transport(self):
        """Mock only the native proof boundary; exercise actual registry/review/publication."""
        self.target = self.commit({"policy/card-scale-behavior.json": '{"fixture": "native proof target"}\n'})
        path = self.root / "native-execution.json"
        path.write_text('{"fixture": "retained native execution"}\n')
        descriptor = catalog.reports.describe(path)
        stable = {"contract": "fixture-native-proof", "key": {"base": self.base, "target": self.target},
                  "artifacts": {"execution": {key: value for key, value in descriptor.items() if key != "path"}}}
        record = {"binding": stable, "path": str(path)}
        def checked(repo, base, target, value):
            self.assertEqual((Path(repo), base, target), (self.repo, self.base, self.target))
            description = catalog.reports.describe(Path(value["path"]))
            if {key: item for key, item in description.items() if key != "path"} != value["binding"]["artifacts"]["execution"]:
                raise ValueError("native proof execution changed")
            return {"binding": value["binding"], "artifacts": [description]}
        def restored(db, binding):
            return {"binding": binding, "path": str(catalog.artifact(db, binding["artifacts"]["execution"]["sha256"]))}
        def items(binding):
            content = review.canonical_bytes({"binding": binding}).decode()
            return [{"label": "catalog-characterization-proof", "content": content,
                     "sha256": review.digest({"binding": binding})}]
        module = SimpleNamespace(check=checked, restore=restored, review_items=items,
                                 identity=lambda binding: review.digest(binding["key"]))
        patcher = mock.patch.dict(sys.modules, {"card_agent_catalog_characterization": module})
        patcher.start()
        self.addCleanup(patcher.stop)
        return record

    def test_native_proof_transport_registers_execution_and_rechecks_on_publication(self):
        record = self.native_proof_transport()
        with self.assertRaisesRegex(ValueError, "noncatalog owner"):
            proof.patch(self.repo, self.base, self.target, ["TST"])
        prepared = self.prepare(characterization=record)
        self.assertEqual(prepared["subject"]["patch"]["characterization"], record["binding"])
        self.assertEqual(sum(item["label"] == "catalog-characterization-proof" for item in prepared["job"]["evidence"]), 1)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(catalog.artifact(db, record["binding"]["artifacts"]["execution"]["sha256"]).read_bytes(),
                             Path(record["path"]).read_bytes())
        self.approve(prepared)
        self.accept(prepared)
        self.assertEqual(self.publish(prepared)["observed_main"], self.target)

    def test_native_proof_transport_rejects_tampered_registered_execution(self):
        record = self.native_proof_transport()
        prepared = self.prepare(characterization=record)
        self.approve(prepared)
        Path(record["path"]).write_text('{"fixture": "changed native execution"}\n')
        with self.assertRaises(ValueError):
            self.accept(prepared)
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(catalog._event(db, prepared["catalog_id"], proof.ACCEPTED))

    def test_native_proof_execution_variability_cannot_renew_catalog_review(self):
        record = self.native_proof_transport()
        prepared = self.prepare(characterization=record)
        other = copy.deepcopy(record)
        other["path"] = str(self.root / "another-native-execution.json")
        Path(other["path"]).write_text('{"fixture": "different execution timing"}\n')
        other["binding"]["artifacts"]["execution"] = {key: value for key, value in
            catalog.reports.describe(Path(other["path"])).items() if key != "path"}
        self.assertEqual(self.prepare(characterization=other), prepared)
        catalog.settle(self.db, prepared["catalog_id"], self.repo, self.ledger,
                       authority=self.authority, reason="Fixture native proof boundary settled")
        with self.assertRaisesRegex(ValueError, "settled"):
            self.prepare(characterization=other)

    def presentation(self):
        test = "vizier-content-magic-compiler::rules_text_tests::counter_payment::typed_roundtrip"
        files = {"crates/vizier-content-magic/src/rules_text/decode_counter_payment.rs": "// Fixture typed decoder\n",
                 "crates/vizier-content-magic-compiler/src/rules_text_counter_payment_tests.rs":
                     "#[test]\nfn typed_roundtrip() {}\n"}
        previous = json.loads(proof.blob(self.repo, self.base, proof.inventory.POLICY))
        self.target = self.commit({**files, proof.inventory.POLICY: json.dumps(proof.expected_inventory(previous, [test]))})
        before, after = proof.tree(self.repo, self.base), proof.tree(self.repo, self.target)
        return {"contract": proof.prerequisite.CONTRACT, "kind": "rules-text-decoder", "base": self.base,
                "approved_by": "fixture-owner", "reason": "Render existing typed counter payment operands",
                "files": {path: {"before": before.get(path), "after": after[path]} for path in files},
                "required_tests": [test]}

    def test_explicit_presentation_prerequisite_uses_real_review_gate_and_publication(self):
        approval = self.presentation()
        with self.assertRaisesRegex(ValueError, "noncatalog owner"):
            proof.patch(self.repo, self.base, self.target, ["TST"])
        with mock.patch.object(catalog.evidence, "check_exact_rust_tests") as check:
            prepared = self.prepare(approval)
        self.assertEqual(check.call_args.args[:2], (self.repo, approval["required_tests"]))
        self.assertEqual(prepared["subject"]["patch"]["prerequisite"], approval)
        self.approve(prepared)
        self.accept(prepared)
        self.assertEqual(self.publish(prepared)["observed_main"], self.target)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(len(catalog.published_edges(db)), 1)

    def test_presentation_prerequisite_rejects_changed_blobs_runtime_scope_and_unrelated_tests(self):
        approval = self.presentation()
        before, after = proof.tree(self.repo, self.base), proof.tree(self.repo, self.target)
        for mutation, message in (("blob", "before/after"), ("base", "approval"), ("test", "rules-text owners"),
                                  ("runtime", "runtime, IR"), ("unbounded", "one to eight")):
            with self.subTest(mutation=mutation):
                value = copy.deepcopy(approval)
                if mutation == "blob":
                    next(iter(value["files"].values()))["after"]["blob"] = "0" * 40
                elif mutation == "base":
                    value["base"] = "0" * 40
                elif mutation == "test":
                    value["required_tests"] = ["vizier-magic::runtime_tests::unrelated"]
                elif mutation == "runtime":
                    value["files"] = {"crates/vizier-magic/src/game.rs": {}}
                else:
                    value["files"] = {}
                with self.assertRaisesRegex(ValueError, message):
                    proof.prerequisite.check(value, self.base, before, after)
        changed = self.commit({next(iter(approval["files"])): "// Changed after approval\n"})
        with self.assertRaisesRegex(ValueError, "before/after"):
            proof.patch(self.repo, self.base, changed, ["TST"], extra=approval)

    def test_presentation_gate_failure_does_not_accept_and_inventory_preserves_all_old_tests(self):
        approval = self.presentation()
        with mock.patch.object(catalog.evidence, "check_exact_rust_tests"):
            prepared = self.prepare(approval)
        self.approve(prepared)
        with mock.patch.object(catalog.baseline, "gate_proof", side_effect=ValueError("failed exact gate")):
            with self.assertRaisesRegex(ValueError, "failed exact gate"):
                self.accept(prepared)
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(catalog._event(db, prepared["catalog_id"], proof.ACCEPTED))
        previous = json.loads(proof.blob(self.repo, self.base, proof.inventory.POLICY))
        changed = self.commit({proof.inventory.POLICY: json.dumps(previous)})
        with self.assertRaisesRegex(ValueError, "preserve predecessor"):
            proof.patch(self.repo, self.base, changed, ["TST"], extra=approval)

    def test_inventory_cli_handles_partial_sixteen_test_inventory_and_repeated_noop(self):
        approval = self.presentation()
        approval["required_tests"] = sorted(approval["required_tests"] + [
            f"vizier-content-magic-compiler::rules_text_tests::counter_payment::operand_{index}" for index in range(15)])
        path = self.root / "prerequisite.json"
        path.write_text(json.dumps(approval))
        cli = importlib.import_module("card-agent-catalog-publish")
        arguments = ["inventory", "--repo", str(self.repo), "--predecessor", self.base, "--prerequisite", str(path)]
        for count in (15, 0):
            with mock.patch.object(catalog.evidence, "check_exact_rust_tests") as check, redirect_stdout(io.StringIO()) as output:
                self.assertEqual(cli.main(arguments), 0)
            self.assertEqual(check.call_args.args[1], approval["required_tests"])
            self.assertEqual(len(json.loads(output.getvalue())["added"]), count)
        previous = json.loads(proof.blob(self.repo, self.base, proof.inventory.POLICY))
        self.assertEqual(json.loads((self.repo / proof.inventory.POLICY).read_text()),
                         proof.expected_inventory(previous, approval["required_tests"]))

    def test_inventory_cli_without_prerequisites_and_legacy_review_questions_are_unchanged(self):
        cli = importlib.import_module("card-agent-catalog-publish")
        with mock.patch.object(catalog.evidence, "check_exact_rust_tests"), redirect_stdout(io.StringIO()) as output:
            self.assertEqual(cli.main(["inventory", "--repo", str(self.repo), "--predecessor", self.base]), 0)
        self.assertEqual(json.loads(output.getvalue())["added"], [])
        prepared = self.prepare()
        self.assertEqual(len(prepared["job"]["questions"]), 2)
        self.assertEqual(prepared["job"]["questions"][1],
            "Check the complete file inventory and any printing-only prerequisite against the accepted predecessor. Refuse unsupported authority, source drift or missing executable evidence.")

    def approve(self, prepared):
        job = prepared["job"]
        claimed = coordinator.claim_job(self.db, "catalog-worker", None, 3600, authority=self.authority,
            job_ids=[job["job_id"]], execution_profile="astra-review")
        self.assertEqual(claimed, job)
        attempt = job["job_id"] + "-attempt"
        store.start_attempt(self.db, job["job_id"], "catalog-worker", attempt, kind="semantic-review", base_commit=self.target)
        receipt = {"policy": review.POLICY, "job_digest": review.digest(job), "commit": self.target,
            "tree": publisher.exact_commit(self.repo, self.target), "execution": lane_receipt("astra-review"),
            "result": {"decision": "approve", "summary": "Fixture exact catalog approved", "findings": [],
                       "evidence": [item["label"] for item in job["evidence"]]}}
        path = self.root / "catalog-review.json"
        path.write_text(json.dumps(receipt))
        with closing(store.connect(self.db)) as db, db:
            store.update_attempt_in_transaction(db, attempt, "investigated", invocation("astra-review"))
            db.execute("UPDATE jobs SET status='reviewed',worker=NULL,lease_expires_at=NULL,result_json=? WHERE id=?",
                       (store.canonical_json(receipt), job["job_id"]))
            digest = store.register_artifact(db, path, "application/json")
            store.record_event(db, "job", job["job_id"], "semantic-review-finished", {"artifact_digest": digest})
        return receipt

    def accept(self, prepared):
        gate = self.root / "catalog-gate.json"
        value = json.loads((self.root / "first-native-gate.json").read_text())
        value["git"]["commit"] = self.target
        gate.write_text(json.dumps(value))
        bundle = self.root / "catalog.bundle"
        helpers.run(("git", "bundle", "create", str(bundle), "HEAD", "^" + self.base), self.repo)
        return catalog.accept(self.db, prepared["catalog_id"], self.repo, gate, bundle, self.directory)

    def ready(self):
        prepared = self.prepare()
        self.approve(prepared)
        self.accept(prepared)
        return prepared

    def publish(self, prepared):
        return catalog.publish(self.db, prepared["catalog_id"], self.repo, self.ledger)

    def test_real_publication_preserves_lanes_and_enables_later_safe_source_admission(self):
        with closing(store.connect(self.db)) as db:
            before = lanes.list_lanes(db)
            old_epochs = db.execute("SELECT COUNT(*) FROM epochs").fetchone()[0]
            budget = continuation.budget(db, self.authority)
        prepared = self.ready()
        with closing(store.connect(self.db)) as db:
            with self.assertRaises(ValueError):
                lanes._accepted_base(db, lanes._parent(db, self.authority), self.target)
        receipt = self.publish(prepared)
        self.assertEqual(receipt["observed_main"], self.target)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.list_lanes(db), before)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM epochs").fetchone()[0], old_epochs)
            self.assertEqual(continuation.budget(db, self.authority), budget)
            self.assertEqual(lanes._parent(db, self.authority)["current_base"], self.target)
            lanes.require_published_descendant(db, self.lane.base, self.target)
            from card_agent_workset_base import require_review_base
            require_review_base(db, self.lane.base, self.target, self.repo)
            lanes._accepted_base(db, lanes._parent(db, self.authority), self.target)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM owner_reservations WHERE owner=?", (prepared["job"]["job_id"],)).fetchone()[0], 0)
        manifest = sources.plan(self.db, self.repo, self.snapshot, lane_id="a", generation=1, authority=self.authority,
            approval={"sets": ["TST"], "max_cards": 8, "job_ids": ["tst-parsed-01", "tst-parsed-02"],
                      "approved_by": "fixture-owner", "reason": "Consume published catalog at next cohort"})
        self.assertEqual(manifest["publication"]["delivery_commit"], self.base)
        sources.apply(self.db, manifest)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "a")["generation"], 2)
            self.assertEqual(lanes.lane(db, "a")["base_commit"], self.target)
            self.assertEqual(lanes.lane(db, "b"), before[1])

    def test_repeat_prepare_and_publication_do_not_repeat_review_or_push(self):
        prepared = self.prepare()
        self.assertEqual(publisher.git(self.executor, "rev-parse", "HEAD"), self.base)
        self.assertEqual(publisher.git(self.executor, "rev-parse", "refs/card-agent/reviews/" + prepared["job"]["job_id"]), self.target)
        self.assertEqual(publisher.git(self.executor, "status", "--porcelain", "--untracked-files=no"), "")
        self.assertEqual(self.prepare(), prepared)
        self.approve(prepared)
        self.accept(prepared)
        result = self.publish(prepared)
        with mock.patch.object(publisher, "push", side_effect=AssertionError("duplicate push")):
            self.assertEqual(self.publish(prepared), result)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE job_id=?", (prepared["job"]["job_id"],)).fetchone()[0], 1)

    def test_actual_prerequisite_output_is_retained_and_reused_in_review(self):
        approval = self.presentation()
        output = "test rules_text_tests::counter_payment::typed_roundtrip ... ok\n1 passed; 0 failed\n"
        with mock.patch.object(catalog.evidence, "check_exact_rust_tests", side_effect=lambda *args: print(output, end="")) as run:
            prepared = self.prepare(approval)
        self.assertEqual(run.call_count, 1)
        entry = next(item for item in prepared["job"]["evidence"] if item["label"] == "catalog-prerequisite-execution")
        value = json.loads(entry["content"])
        self.assertEqual(value["output"], output)
        self.assertEqual(value["commit"], self.target)
        self.assertEqual(value["tests"], approval["required_tests"])
        with mock.patch.object(catalog.evidence, "check_exact_rust_tests", side_effect=AssertionError("must reuse exact proof")):
            self.assertEqual(self.prepare(approval), prepared)
        path = next((self.directory / "checks").glob("*.checks.json"))
        data = json.loads(path.read_text())
        data["output"] = "forged test result"
        path.write_text(json.dumps(data))
        with mock.patch.object(catalog.evidence, "check_exact_rust_tests", side_effect=AssertionError("registered proof wins")):
            self.assertEqual(self.prepare(approval), prepared)

    def test_unregistered_prerequisite_cache_tampering_fails_before_enqueue(self):
        approval = self.presentation()
        with mock.patch.object(catalog.evidence, "check_exact_rust_tests"), self.assertRaisesRegex(ValueError, "clean pinned workflow"):
            catalog.prepare(self.db, self.repo, self.target, ["TST"], self.snapshot, self.lane.build,
                self.authority, self.directory, approved_by="fixture-owner", reason="Approve exact additive source catalog",
                executor_repo=self.repo, prerequisite=approval)
        path = next((self.directory / "checks").glob("*.checks.json"))
        data = json.loads(path.read_text())
        data["output"] = "forged test result"
        path.write_text(json.dumps(data))
        with self.assertRaisesRegex(ValueError, "binding or output"):
            self.prepare(approval)

    def test_failed_prerequisite_never_retains_pass_or_queues_review(self):
        approval = self.presentation()
        with mock.patch.object(catalog.evidence, "check_exact_rust_tests", side_effect=ValueError("exact prerequisite failed")):
            with self.assertRaisesRegex(ValueError, "exact prerequisite failed"):
                self.prepare(approval)
        self.assertEqual(list((self.directory / "checks").glob("*.checks.json")), [])
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(db.execute("SELECT 1 FROM events WHERE event_type=?", (proof.ENQUEUED,)).fetchone())
            self.assertEqual(db.execute("SELECT COUNT(*) FROM owner_reservations").fetchone()[0], 0)

    def test_receipt_replay_after_later_card_publication_does_not_move_parent_backward(self):
        prepared = self.ready()
        receipt = self.publish(prepared)
        build, later, _ = self.lane.fixture.seed_delivery("later", self.target, "FEM", helpers.ORACLES[1])
        publisher.publish(self.db, build, self.repo, self.ledger, expected_main=self.target)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET current_base=? WHERE id=?", (later, self.authority))
        self.assertEqual(self.publish(prepared), receipt)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes._parent(db, self.authority)["current_base"], later)

    def test_push_before_receipt_crash_recovers_without_second_push(self):
        prepared = self.ready()
        real = publisher.retain
        def crash(path, data, *args):
            if path.name.endswith(".receipt.json"):
                raise OSError("post-push crash")
            return real(path, data, *args)
        with mock.patch.object(publisher, "retain", side_effect=crash), self.assertRaisesRegex(OSError, "post-push"):
            self.publish(prepared)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(catalog.published_edges(db), [])
            from card_agent_lane_observation import _unfinished_publication
            with self.assertRaisesRegex(ValueError, "catalog publication intent"):
                _unfinished_publication(db)
        with mock.patch.object(publisher, "push", side_effect=AssertionError("duplicate push")):
            self.assertEqual(self.publish(prepared)["outcome"], "recovered")

    def test_completion_transaction_rolls_back_and_replays_retained_receipt(self):
        prepared = self.ready()
        real = store.record_event
        def crash(db, entity, identity, kind, payload):
            if kind == proof.PUBLISHED:
                raise OSError("edge transaction crash")
            return real(db, entity, identity, kind, payload)
        with mock.patch.object(store, "record_event", side_effect=crash), self.assertRaisesRegex(OSError, "edge transaction"):
            self.publish(prepared)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes._parent(db, self.authority)["current_base"], self.base)
            self.assertEqual(catalog.published_edges(db), [])
            self.assertTrue(db.execute("SELECT 1 FROM owner_reservations WHERE owner=?", (prepared["job"]["job_id"],)).fetchone())
        with mock.patch.object(publisher, "push", side_effect=AssertionError("duplicate push")):
            self.publish(prepared)

    def test_remote_cas_race_and_foreign_authority_fail_closed(self):
        prepared = self.ready()
        real = publisher.push
        def race(*args):
            other = helpers.commit_change(self.repo, self.base, "README.md", "Other trusted owner\n")
            helpers.run(("git", "push", "--quiet", "origin", other + ":refs/heads/main"), self.repo)
            return real(*args)
        with mock.patch.object(publisher, "push", side_effect=race), self.assertRaisesRegex(ValueError, "normal publication push failed"):
            self.publish(prepared)
        with closing(store.connect(self.db)) as db, db:
            self.assertEqual(catalog.published_edges(db), [])
            db.execute("UPDATE queue_control SET lease_authority='foreign'")
        with self.assertRaisesRegex(ValueError, "lease authority"):
            self.publish(prepared)

    def test_failed_unreviewed_and_tampered_gates_cannot_publish(self):
        prepared = self.prepare()
        with self.assertRaisesRegex(ValueError, "completed exact-tree"):
            self.accept(prepared)
        self.approve(prepared)
        # Remove the unused bundle made by the rejected fixture acceptance.
        (self.root / "catalog.bundle").unlink()
        self.accept(prepared)
        gate = self.root / "catalog-gate.json"
        value = json.loads(gate.read_text())
        value["failures"] = ["fixture failure"]
        gate.write_text(json.dumps(value))
        with self.assertRaises(ValueError):
            self.publish(prepared)

    def test_dispatch_exception_is_exact_paused_fenced_and_preserves_late_attempt_context(self):
        prepared = self.prepare()
        job = prepared["job"]
        with closing(store.connect(self.db)) as db, db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (job["job_id"],)).fetchone()
            self.assertTrue(claims.ready(db, row, self.authority))
            self.assertFalse(claims.ready(db, row, self.authority, lane_id="a", generation=1))
            context = claims.context(db, row["id"])
            db.execute("UPDATE queue_control SET leasing_paused=1")
            self.assertFalse(claims.ready(db, row, self.authority))
            self.assertEqual(claims.context(db, row["id"], include_paused=True), context)
            db.execute("UPDATE queue_control SET leasing_paused=0")
            forged = dict(row)
            forged["id"] = "catalog-review-forged"
            self.assertFalse(claims.ready(db, forged, self.authority))
            db.execute("UPDATE canary_runs SET current_base=? WHERE id=?", (self.lane.base, self.authority))
            self.assertFalse(claims.ready(db, row, self.authority))
            self.assertEqual(claims.context(db, row["id"], include_paused=True), context)

    def test_711_exact_paths_fit_existing_evidence_contract_without_omissions(self):
        subject = self.prepare()["subject"]
        subject["patch"]["files"] = {f"fixtures/card-support/TST/cards/{i:02x}/{i:036x}.json":
            {"before": None, "after": {"mode": "100644", "kind": "blob", "blob": f"{i:040x}"}} for i in range(711)}
        job = proof.review_job(subject)
        retained = {}
        for item in job["evidence"]:
            self.assertLessEqual(len(item["content"]), 32000)
            if item["label"].startswith("catalog-files-"):
                retained.update(json.loads(item["content"]))
        self.assertEqual(retained, subject["patch"]["files"])
        execution = [item for item in job["evidence"] if item["label"] == "catalog-prerequisite-execution"]
        self.assertEqual(len(execution), 1)
        self.assertEqual(json.loads(execution[0]["content"]), subject["checks"])
        self.assertLessEqual(len(job["evidence"]), 16)

    def test_scope_rejects_production_change_and_verified_source_claim(self):
        target = self.commit({"README.md": "unrelated owner\n"})
        with self.assertRaisesRegex(ValueError, "noncatalog owner"):
            proof.patch(self.repo, self.base, target, ["TST"])
        helpers.run(("git", "checkout", "--quiet", self.target), self.repo)
        path = "fixtures/card-support/TST/cards/30/30000000-0000-4000-8000-000000000001.json"
        target = self.commit({path: json.dumps({"verification_status": "verified"})})
        with self.assertRaisesRegex(ValueError, "manufacture verified"):
            proof.patch(self.repo, self.base, target, ["TST"])

    def test_exact_metadata_prerequisite_declares_only_its_test_from_predecessor_inventory(self):
        previous = json.loads(proof.blob(self.repo, self.base, proof.inventory.POLICY))
        updated = proof.expected_inventory(previous, [proof.METADATA_TEST])
        self.target = self.commit({proof.ADAPTER: proof.blob(self.repo, self.base, proof.ADAPTER).decode().replace(
            '    "tcgplayer_id",', '    "tcgplayer_etched_id",\n    "tcgplayer_id",'),
            proof.ADAPTER_TESTS: proof.blob(self.repo, self.base, proof.ADAPTER_TESTS).decode() +
                "#[test]\nfn etched_marketplace_id_does_not_change_compiled_semantics() {}\n",
            proof.inventory.POLICY: json.dumps(updated)})
        with mock.patch.object(catalog.evidence, "check_exact_rust_tests") as check:
            subject = self.prepare()["subject"]
            self.assertEqual(check.call_args.args[:2], (self.repo, [proof.METADATA_TEST]))
        self.assertEqual(subject["patch"]["required_tests"], [proof.METADATA_TEST])
        bad = {**updated, "required": ["new unrelated required policy"]}
        target = self.commit({proof.inventory.POLICY: json.dumps(bad)})
        with self.assertRaisesRegex(ValueError, "preserve predecessor"):
            proof.patch(self.repo, self.base, target, ["TST"])

    def test_parent_review_survives_lane_advance_without_retargeting_its_next_cohort(self):
        prepared = self.prepare()
        from card_agent_lane_publication import advance_base
        with closing(store.connect(self.db)) as db, db:
            saved = lanes.lane(db, "a")
            advance_base(db, "a", 1, self.base, saved["source_digests"], self.authority)
            next_cohort = lanes.lane(db, "a")
        self.approve(prepared)
        self.accept(prepared)
        self.publish(prepared)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "a"), next_cohort)
        with self.assertRaisesRegex(ValueError, "published"):
            sources.plan(self.db, self.repo, self.snapshot, lane_id="a", generation=2, authority=self.authority,
                approval={"sets": ["TST"], "max_cards": 4, "job_ids": ["tst-parsed-01"],
                          "approved_by": "fixture-owner", "reason": "Cannot retarget active next cohort"})

    def test_catalog_shares_background_astra_limit_and_reserves_final_review_slot(self):
        prepared = self.prepare()
        with closing(store.connect(self.db)) as db, db:
            for i in range(2):
                job = {**prepared["job"], "job_id": f"catalog-review-busy-{i}"}
                db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                    "VALUES(?,'drk-wave','semantic-review','D',5,'leased',?,'old','old')", (job["job_id"], json.dumps(job)))
            row = db.execute("SELECT * FROM jobs WHERE id=?", (prepared["job"]["job_id"],)).fetchone()
            self.assertFalse(claims.ready(db, row, self.authority))
            db.execute("DELETE FROM jobs WHERE id='catalog-review-busy-0'")
            self.assertTrue(claims.ready(db, row, self.authority))

    def test_expired_foreign_reservation_is_replaced_atomically_before_review_visibility(self):
        key = "path:compliance/corpus.conf"
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO owner_reservations VALUES(?, 'expired-owner','old reason',0,'old','old')", (key,))
        prepared = self.prepare()
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT owner,expires_epoch FROM owner_reservations WHERE claim_key=?", (key,)).fetchone()[:],
                             (prepared["job"]["job_id"], None))
            event = catalog._event(db, prepared["catalog_id"], "catalog-expired-reservation-replaced")
            self.assertEqual(event["previous"]["owner"], "expired-owner")
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (prepared["job"]["job_id"],)).fetchone()[0], "queued")

    def test_wrong_workflow_executor_fails_before_spending_review(self):
        with self.assertRaisesRegex(ValueError, "clean pinned workflow executor"):
            catalog.prepare(self.db, self.repo, self.target, ["TST"], self.snapshot, self.lane.build, self.authority,
                self.directory, approved_by="fixture-owner", reason="Wrong transport clone", executor_repo=self.repo)
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(db.execute("SELECT 1 FROM events WHERE event_type=?", (proof.ENQUEUED,)).fetchone())
            self.assertEqual(db.execute("SELECT COUNT(*) FROM owner_reservations").fetchone()[0], 0)

    def test_unstarted_stale_proposal_settles_exact_owner_and_never_requeues(self):
        prepared = self.prepare()
        job_id = prepared["job"]["job_id"]
        key = "path:" + next(iter(prepared["subject"]["patch"]["files"]))
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE owner_reservations SET owner='foreign-owner' WHERE claim_key=?", (key,))
            db.execute("UPDATE canary_runs SET current_base=? WHERE id=?", (self.target, self.authority))
        result = catalog.settle(self.db, prepared["catalog_id"], self.repo, self.ledger,
                                authority=self.authority, reason="Accepted predecessor advanced")
        self.assertEqual(result["status"], "settled")
        self.assertEqual(result["owner_changed"], [{"claim_key": key, "owner": "foreign-owner"}])
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (job_id,)).fetchone()[0], "refused")
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE job_id=?", (job_id,)).fetchone()[0], 0)
            with self.assertRaisesRegex(ValueError, "settled"):
                catalog.retained(db, prepared["catalog_id"])
        again = catalog.settle(self.db, prepared["catalog_id"], self.repo, self.ledger,
                               authority=self.authority, reason="Same retained disposition")
        self.assertEqual(again["status"], "already-settled")

    def test_terminal_settlement_preserves_accepted_review_and_attempt_but_blocks_push(self):
        prepared = self.ready()
        with closing(store.connect(self.db)) as db:
            before = [dict(row) for row in db.execute("SELECT * FROM attempts WHERE job_id=?", (prepared["job"]["job_id"],))]
            job_before = dict(db.execute("SELECT * FROM jobs WHERE id=?", (prepared["job"]["job_id"],)).fetchone())
        catalog.settle(self.db, prepared["catalog_id"], self.repo, self.ledger, authority=self.authority, reason="Stale approved catalog")
        with closing(store.connect(self.db)) as db:
            self.assertEqual([dict(row) for row in db.execute("SELECT * FROM attempts WHERE job_id=?", (prepared["job"]["job_id"],))], before)
            self.assertEqual(dict(db.execute("SELECT * FROM jobs WHERE id=?", (prepared["job"]["job_id"],)).fetchone()), job_before)
            self.assertIsNotNone(catalog._event(db, prepared["catalog_id"], proof.ACCEPTED))
        with self.assertRaisesRegex(ValueError, "settled"):
            self.publish(prepared)

    def test_settlement_refuses_live_review_and_unresolved_intent(self):
        prepared = self.prepare()
        job_id = prepared["job"]["job_id"]
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='leased' WHERE id=?", (job_id,))
        with self.assertRaisesRegex(ValueError, "live or ambiguous"):
            catalog.settle(self.db, prepared["catalog_id"], self.repo, self.ledger, authority=self.authority, reason="Unsafe live settle")
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='queued' WHERE id=?", (job_id,))
        self.approve(prepared)
        self.accept(prepared)
        with mock.patch.object(publisher, "push", side_effect=OSError("interrupted push")), self.assertRaises(OSError):
            self.publish(prepared)
        with self.assertRaisesRegex(ValueError, "unresolved"):
            catalog.settle(self.db, prepared["catalog_id"], self.repo, self.ledger, authority=self.authority, reason="Unsafe intent settle")


    def test_registered_checks_survive_another_directory_and_missing_cache(self):
        approval = self.presentation()
        with mock.patch.object(catalog.evidence, "check_exact_rust_tests", side_effect=lambda *args: print("exact run A")):
            prepared = self.prepare(approval)
        original_directory = self.directory
        cache = next((original_directory / "checks").glob("*.checks.json"))
        cache.rename(cache.with_suffix(".retained-fixture"))
        with mock.patch.object(catalog.evidence, "check_exact_rust_tests", side_effect=AssertionError("registered proof must win")):
            self.directory = self.root / "another-catalog-directory"
            self.assertEqual(self.prepare(approval), prepared)
            self.directory = original_directory
            self.assertEqual(self.prepare(approval), prepared)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type=?", (proof.ENQUEUED,)).fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE id=?", (prepared["job"]["job_id"],)).fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE job_id=?", (prepared["job"]["job_id"],)).fetchone()[0], 0)

    def test_settled_boundary_cannot_renew_review_with_different_output_or_directory(self):
        approval = self.presentation()
        with mock.patch.object(catalog.evidence, "check_exact_rust_tests", side_effect=lambda *args: print("exact run A")):
            prepared = self.prepare(approval)
        catalog.settle(self.db, prepared["catalog_id"], self.repo, self.ledger,
                       authority=self.authority, reason="Retain terminal unstarted catalog disposition")
        self.directory = self.root / "different-after-settlement"
        with mock.patch.object(catalog.evidence, "check_exact_rust_tests", side_effect=lambda *args: print("exact run B")) as run:
            with self.assertRaisesRegex(ValueError, "settled"):
                self.prepare(approval)
        run.assert_not_called()
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type=?", (proof.ENQUEUED,)).fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (prepared["job"]["job_id"],)).fetchone()[0], "refused")
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE job_id=?", (prepared["job"]["job_id"],)).fetchone()[0], 0)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM owner_reservations").fetchone()[0], 0)

    def test_concurrent_different_execution_output_cannot_create_second_review(self):
        approval = self.presentation()
        retain, winner = catalog._retain, []
        def race(directory, value):
            if not winner and value.get("checks"):
                winner.append(None)  # Bound the nested caller to one competing preparation.
                original_directory = self.directory
                self.directory = self.root / "concurrent-catalog-directory"
                try:
                    with mock.patch.object(catalog.evidence, "check_exact_rust_tests", side_effect=lambda *args: print("exact run B")):
                        winner[0] = self.prepare(approval)
                finally:
                    self.directory = original_directory
            return retain(directory, value)
        result = None
        with mock.patch.object(catalog.evidence, "check_exact_rust_tests", side_effect=lambda *args: print("exact run A")), \
                mock.patch.object(catalog, "_retain", side_effect=race):
            try:
                result = self.prepare(approval)
            except ValueError:
                pass  # Refusal or exact winner reuse are both safe for a raced caller.
        self.assertEqual(len(winner), 1)
        self.assertIsNotNone(winner[0])
        if result is not None:
            self.assertEqual(result, winner[0])
        with closing(store.connect(self.db)) as db:
            events = db.execute("SELECT entity_id FROM events WHERE event_type=?", (proof.ENQUEUED,)).fetchall()
            self.assertEqual([row[0] for row in events], [winner[0]["catalog_id"]])
            owners = db.execute("SELECT DISTINCT owner FROM owner_reservations").fetchall()
            self.assertEqual([row[0] for row in owners], [winner[0]["job"]["job_id"]])


if __name__ == "__main__":
    unittest.main()
