from contextlib import closing, ExitStack
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_rollout_intake as intake
import card_agent_store as store
from test_card_agent_global import implementation_job, global_queue


class ProposalContinuationTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.repo = self.root / "repo"
        self.repo.mkdir()
        self.git("init", "--quiet")
        self.git("config", "user.name", "Test")
        self.git("config", "user.email", "test@example.invalid")
        self.write("crates/example/src/lib.rs", "// existing typed owner\n")
        self.write("compliance/cases/sets/2ED/draw.mtg", 'id = "set.2ED.draw";\ncase = "Draw two cards";\n')
        self.write("compliance/cases/sets/2ED/draw.check", "legal;\n")
        self.write("research/manifest.json", '{"snapshot":"unchanged"}\n')
        self.base = self.commit("Base")
        self.database = self.root / "queue.sqlite"
        self.source = self.root / "source.jsonl"
        self.source.write_text("pinned Oracle source\n")
        self.source_digest = store.sha256(self.source)
        self.count = self.epochs = 0
        with closing(store.connect(self.database)) as db, db:
            store.create_schema(db)
            db.execute("INSERT INTO waves VALUES('old','DRK',?,1,?)", (self.base, store.now()))
            db.execute("INSERT INTO sources(kind,name,digest,uri,created_at) VALUES('oracle-snapshot','source',?,?,?)",
                       (self.source_digest, str(self.source), store.now()))
            db.execute("INSERT INTO set_inventory VALUES('DRK',1,NULL,20,0,?)", (store.now(),))
            db.execute("UPDATE planner_policy SET horizon_epochs=2,epoch_candidate_limit=3")
        self.previous = self.base
        self.publish_cards()

    def git(self, *args):
        return subprocess.check_output(("git", *args), cwd=self.repo, stderr=subprocess.PIPE, text=True).strip()

    def write(self, relative, text):
        path = self.repo / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def commit(self, message):
        self.git("add", "--all")
        self.git("commit", "--quiet", "-m", message)
        return self.git("rev-parse", "HEAD")

    def accept(self, message):
        self.target = self.commit(message)
        self.epochs += 1
        stamp, identifier = store.now(), f"epoch-{self.epochs}"
        with closing(store.connect(self.database)) as db, db:
            db.execute("INSERT INTO epochs(id,epoch_number,status,base_commit,source_digests_json,delivery_commit,"
                       "integration_head,workflow_versions_json,created_at,updated_at) VALUES(?,?,'completed',?,?,?,?, '{}',?,?)",
                       (identifier, self.epochs, self.previous, json.dumps({"DRK": self.source_digest}), self.target, self.target, stamp, stamp))
            db.execute("INSERT INTO epoch_builds(id,epoch_id,build_number,status,executor,branch,worktree,frozen_base,"
                       "publication_base,delivery_commit,started_at,updated_at) VALUES(?,?,1,'accepted','test',?,'unused',?,?,?,?,?)",
                       (f"build-{self.epochs}", identifier, identifier, self.previous, self.previous, self.target, stamp, stamp))
        self.previous = self.target

    def publish_cards(self):
        for name in ("flying", "trample", "island"):
            self.write(f"compliance/cases/sets/DRK/{name}.mtg", f'id = "set.DRK.{name}";\ncase = "{name}";\n')
            self.write(f"compliance/cases/sets/DRK/{name}.check", "legal;\n")
            self.write(f"fixtures/card-support/DRK/cards/00/{name}.json", '{"verification_status":"verified"}\n')
        self.write("fixtures/cardpacks/supported-playtest.vzc", "new aggregate pack\n")
        self.write("policy/card-scale-behavior.json", '{"state_hash":"new publication identity"}\n')
        self.write("policy/required-tests.json", '{"tests":["new card witnesses"]}\n')
        self.accept("Publish three cards")

    def propose(self, name="next"):
        self.count += 1
        value = implementation_job("DRK", name, f"00000000-0000-0000-0000-{self.count:012d}", f"compiler.{name}")
        value["base_ref"] = self.base
        value["cards"][0]["source"]["oracle_text"] = "Draw two cards."
        with closing(store.connect(self.database)) as db, db:
            db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                       "VALUES(?,'old','parsed-consumer','A',30,'proposed',?,?,?)",
                       (value["job_id"], store.canonical_json(value), store.now(), store.now()))
            store.record_job_metadata(db, value)
            db.execute("INSERT INTO job_planning VALUES(?,?,?,NULL,NULL)", (value["job_id"], "original-draft-digest", "2000-01-01"))
        return value

    def run_intake(self, max_cards=3, **kwargs):
        return intake.continue_proposals(self.database, self.target, self.repo, max_cards=max_cards, **kwargs)

    def test_card_only_publication_preserves_intent_history_and_planner_age(self):
        job = self.propose()
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET automatic_edit_retries=2,automatic_validation_retries=1 WHERE id=?", (job["job_id"],))
            planning = tuple(db.execute("SELECT * FROM job_planning").fetchone())
        result = self.run_intake()
        self.assertEqual(result["rebound"], [job["job_id"]], result)
        with closing(store.connect(self.database)) as db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (job["job_id"],)).fetchone()
            self.assertEqual(json.loads(row["job_json"]), {**job, "base_ref": self.target})
            self.assertEqual((row["status"], row["automatic_edit_retries"], row["automatic_validation_retries"]), ("proposed", 2, 1))
            self.assertEqual(tuple(db.execute("SELECT * FROM job_planning").fetchone()), planning)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM claims").fetchone()[0], 0)
            event = json.loads(db.execute("SELECT payload_json FROM events WHERE event_type='proposal-base-continued'").fetchone()[0])
            self.assertEqual(event["before"], job)
            self.assertEqual(event["before_digest"], intake.digest(job))
            self.assertEqual(event["after_digest"], intake.digest({**job, "base_ref": self.target}))
        plan = global_queue.plan(self.database, self.root / "new-plan.json", slots=1, base_commit=self.target)
        self.assertEqual([entry["job_id"] for entry in plan["selected"]], [job["job_id"]])
        self.assertEqual(self.run_intake()["rebound"], [])

    def test_engine_or_declared_example_change_requires_fresh_admission(self):
        job = self.propose()
        self.write("crates/example/src/lib.rs", "// changed engine semantics\n")
        self.accept("Change shared owner")
        result = self.run_intake()
        self.assertEqual(result["rebound"], [])
        self.assertIn("source/owner", result["deferred"][0]["reason"])
        with closing(store.connect(self.database)) as db:
            self.assertEqual(json.loads(db.execute("SELECT job_json FROM jobs").fetchone()[0]), job)

    def test_new_highly_relevant_example_may_rerank_without_fresh_admission(self):
        job = self.propose()
        self.write("compliance/cases/sets/DRK/draw.mtg", 'case = "Draw two cards draw cards";\n')
        self.write("compliance/cases/sets/DRK/draw.check", "legal;\n")
        self.accept("Add a closer context example")
        with ExitStack() as stack:
            snapshots = intake.ContextSnapshots(self.repo, stack)
            before = intake.context.build_implementation_context(snapshots.root(self.base), job)
            after = intake.context.build_implementation_context(snapshots.root(self.target), job)
            selected = intake.context.similar_cases(snapshots.root(self.target), job,
                                                    intake.context.context_terms(job), excluded=set())
            self.assertEqual(selected[0].relative_to(snapshots.root(self.target)).as_posix(),
                             "compliance/cases/sets/DRK/draw.mtg")
            self.assertNotEqual(before, after)
        result = self.run_intake()
        self.assertEqual(result["rebound"], [job["job_id"]], result)

    def test_changed_existing_automatically_selected_example_defers(self):
        self.propose()
        self.write("compliance/cases/sets/2ED/draw.check", "changed existing read example;\n")
        self.accept("Change existing context evidence")
        result = self.run_intake()
        self.assertEqual(result["rebound"], [])
        self.assertIn("draw.check", result["deferred"][0]["reason"])

    def test_changed_foundation_read_evidence_defers(self):
        self.propose()
        self.write("compliance/cases/foundation/draw.mtg", 'id = "foundation.draw";\n')
        self.accept("Change foundation evidence")
        result = self.run_intake()
        self.assertEqual(result["rebound"], [])
        self.assertIn("foundation/draw.mtg", result["deferred"][0]["reason"])

    def test_serialized_contract_version_change_is_not_a_publication_exception(self):
        self.propose()
        self.write("crates/vizier-content-magic/src/artifact.rs", "const CATALOG_SECTION_VERSION: u16 = 190;\n")
        self.accept("Change serialized contract version")
        result = self.run_intake()
        self.assertEqual(result["rebound"], [])
        self.assertIn("artifact.rs", result["deferred"][0]["reason"])

    def test_declared_generated_path_is_still_protected(self):
        job = self.propose()
        job["examples"] = ["policy/card-scale-behavior.json"]
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET job_json=?", (store.canonical_json(job),))
        result = self.run_intake()
        self.assertEqual(result["rebound"], [])
        self.assertIn("card-scale-behavior", result["deferred"][0]["reason"])

    def test_source_digest_and_retained_bytes_must_match(self):
        self.propose()
        self.source.write_text("changed source\n")
        self.assertIn("snapshot is missing or changed", self.run_intake()["deferred"][0]["reason"])
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE sources SET digest=?", (store.sha256(self.source),))
        self.assertIn("retained epoch binding", self.run_intake()["deferred"][0]["reason"])

    def test_declared_capability_change_defers_even_if_source_tree_is_unchanged(self):
        job = self.propose()
        requirement = next(key for key, kind in store.job_requirement_rows(job) if kind == "source-domain")
        with closing(store.connect(self.database)) as db, db:
            store.ensure_capability_revision(db, requirement, job)
            db.execute("INSERT INTO epoch_capability_changes VALUES('epoch-1',?,1,2)", (requirement,))
        result = self.run_intake()
        self.assertEqual(result["rebound"], [])
        self.assertIn("capability revision changed", result["deferred"][0]["reason"])

    def test_unintegrated_dependency_and_missing_claim_metadata_defer(self):
        dependent, skewed = self.propose("dependent"), self.propose("skewed")
        dependent["dependencies"] = ["unintegrated-owner"]
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(dependent), dependent["job_id"]))
            db.execute("INSERT INTO dependencies VALUES(?,?)", (dependent["job_id"], "unintegrated-owner"))
            db.execute("DELETE FROM job_requirements WHERE job_id=?", (skewed["job_id"],))
        result = self.run_intake()
        self.assertEqual(result["rebound"], [])
        self.assertEqual(len(result["deferred"]), 2)
        self.assertTrue(result["needs_admission"])

    def test_started_claimed_and_result_bearing_proposals_are_untouched(self):
        claimed, started, result = (self.propose(name) for name in ("claimed", "started", "result"))
        with closing(store.connect(self.database)) as db, db:
            db.execute("INSERT INTO claims VALUES(?,?,'oracle')", ("oracle:claimed", claimed["job_id"]))
            store.record_event(db, "job", started["job_id"], "job-leased", {"worker": "old"})
            db.execute("UPDATE jobs SET result_json='{}' WHERE id=?", (result["job_id"],))
        report = self.run_intake()
        self.assertEqual(report["rebound"], [])
        self.assertEqual(len(report["deferred"]), 3)
        self.assertTrue(report["needs_admission"])

    def test_card_capacity_and_existing_new_base_proposals_bound_each_call(self):
        for name in ("one", "two", "three", "four"):
            self.propose(name)
        first = self.run_intake(max_cards=2)
        self.assertEqual(len(first["rebound"]), 2)
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE planner_policy SET epoch_candidate_limit=1")
        second = self.run_intake(max_cards=2)
        self.assertEqual(second["capacity"], 0)
        self.assertEqual(second["rebound"], [])
        self.assertFalse(second["needs_admission"])

    def test_authority_frozen_or_live_work_prevents_intake(self):
        self.propose()
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE queue_control SET lease_authority='parent'")
        with self.assertRaisesRegex(ValueError, "another lease authority"):
            self.run_intake()
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE epochs SET status='frozen'")
        with self.assertRaisesRegex(ValueError, "no frozen epoch"):
            self.run_intake(authority="parent")

    def test_event_failure_rolls_back_rebinding_and_green_wave_creation(self):
        job = self.propose()
        with mock.patch.object(store, "record_event", side_effect=ValueError("retention failed")):
            with self.assertRaisesRegex(ValueError, "retention failed"):
                self.run_intake()
        with closing(store.connect(self.database)) as db:
            self.assertEqual(json.loads(db.execute("SELECT job_json FROM jobs").fetchone()[0]), job)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM waves").fetchone()[0], 1)


if __name__ == "__main__":
    unittest.main()
