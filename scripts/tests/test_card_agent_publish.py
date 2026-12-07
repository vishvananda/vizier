from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import copy
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_baseline as baseline
import card_agent_publish as publisher
import card_agent_reports as reports
import card_agent_review as review
import card_agent_semantic_gate as semantic
import card_agent_store as store
from card_agent_profiles import lane_receipt
import test_card_agent_epoch as helpers


class TrustedPublisherTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.repo, self.base = helpers.create_repo(self.root / "repo")
        self.database = self.root / "queue.sqlite"
        self.ledger = self.root / "publication-ledger"
        self.remote = self.root / "remote.git"
        helpers.run(("git", "init", "--quiet", "--bare", str(self.remote)), self.root)
        helpers.run(("git", "remote", "add", "origin", str(self.remote)), self.repo)
        helpers.run(("git", "push", "--quiet", "origin", f"{self.base}:refs/heads/main"), self.repo)
        self.build, self.target, self.middle = self.seed_delivery("first", self.base, "DRK", helpers.ORACLES[0])

    def seed_delivery(self, suffix, base, set_code, oracle):
        job = helpers.parsed_job(suffix, oracle, shared_path=f"cards/{suffix}.txt", set_code=set_code)
        candidate_id = helpers.seed_candidate(self.database, self.repo, base, job, f"cards/{suffix}.txt")
        middle = helpers.output(("git", "rev-parse", "HEAD"), self.repo)
        target = helpers.commit_change(self.repo, middle, f"cards/{suffix}-published.txt", "derived publication\n")
        tree = helpers.output(("git", "rev-parse", "HEAD^{tree}"), self.repo)
        epoch = helpers.epoch.freeze_epoch(self.database, base, {"workflow": "trusted-fixture"},
                                           self.root / f"{suffix}-epoch.json", candidate_ids=[candidate_id], max_cards=4)
        build_id = epoch["epoch_id"] + ":build-1"
        bundle = self.root / f"{suffix}-delivery.bundle"
        helpers.run(("git", "bundle", "create", str(bundle), "HEAD", f"^{base}"), self.repo)
        gate = self.root / f"{suffix}-native-gate.json"
        gate.write_text(json.dumps({
            "schema_version": 1, "lane": "required", "verification_lane": "production-integration",
            "failures": [], "failed_stage": None, "worktree_changed": False, "budgets_enforced": True,
            "budget_failures": ["advisory local group overrun"], "reference_budgets_enforced": False,
            "git": {"commit": target}, "stages": [{"name": name, "result_code": 0} for name in sorted(baseline.STAGES)],
        }))
        review_job = semantic.review_job(self.repo, base, target, "Accepted fixture delivery",
                                          f"epoch-{epoch['epoch_id']}", {"focused": "passed"})
        receipt = {"policy": review.POLICY, "job_digest": review.digest(review_job), "commit": target, "tree": tree,
                   "result": {"decision": "approve", "summary": "Fixture exact tree approved.", "findings": [],
                              "evidence": [e["label"] for e in review_job["evidence"]]},
                   "execution": lane_receipt("astra-review")}
        report = {"contract": "card-agent-epoch-build-report-v1", "schema_version": 1, "build_id": build_id,
                  "epoch_id": epoch["epoch_id"], "status": "ready", "reason": "", "frozen_base": base,
                  "publication_base": base, "delivery_commit": target, "delivery_tree": tree,
                  "candidate_ids": [candidate_id], "delivery_bundle": reports.describe(bundle),
                  "semantic_reviews": [{"commit": target, "tree": tree, "job_id": review_job["job_id"],
                                        "receipt_digest": review.digest(receipt)}],
                  "stages": [{"stage": "production-gate", "status": "passed", "gate_report": reports.describe(gate)}]}
        report_path = self.root / f"{suffix}-build.json"
        report_path.write_text(json.dumps(report))
        with closing(store.connect(self.database)) as db, db:
            report_digest = store.register_artifact(db, report_path, "application/json")
            reports.register(db, [reports.describe(bundle), reports.describe(gate)])
            db.execute("UPDATE candidates SET status='promoted' WHERE id=?", (candidate_id,))
            db.execute("UPDATE jobs SET status='promoted' WHERE id=?", (job["job_id"],))
            db.execute("UPDATE epochs SET status='completed',integration_head=?,delivery_commit=? WHERE id=?",
                       (target, target, epoch["epoch_id"]))
            db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,result_json,created_at,updated_at) "
                       "VALUES(?,?,'semantic-review','A',1,'reviewed',?,?,'old','old')",
                       (review_job["job_id"], f"{set_code.lower()}-wave", json.dumps(review_job), json.dumps(receipt)))
            db.execute("INSERT INTO epoch_builds(id,epoch_id,build_number,status,executor,branch,worktree,frozen_base,"
                       "publication_base,delivery_commit,delivery_tree,report_digest,started_at,updated_at) "
                       "VALUES(?,?,1,'accepted','trusted',?,?,?,?,?,?,?,'old','old')",
                       (build_id, epoch["epoch_id"], f"card-agent/{suffix}", str(self.repo), base, base, target, tree, report_digest))
        return build_id, target, middle

    def publish(self, **kwargs):
        return publisher.publish(self.database, self.build, self.repo, self.ledger,
                                 expected_main=kwargs.pop("expected_main", self.base), **kwargs)

    def tip(self):
        return publisher.remote_head(self.repo)

    def report(self):
        return json.loads((self.root / "first-build.json").read_text())

    def replace_report(self, report):
        path = self.root / "replacement-build.json"
        path.write_text(json.dumps(report))
        with closing(store.connect(self.database)) as db, db:
            report_digest = store.register_artifact(db, path, "application/json")
            db.execute("UPDATE epoch_builds SET report_digest=? WHERE id=?", (report_digest, self.build))

    def test_normal_ff_retains_receipt_and_ignores_untrusted_hooks(self):
        marker = self.root / "untrusted-hook-ran"
        hook = self.repo / ".git/hooks/pre-push"
        hook.write_text(f"#!/bin/sh\ntouch '{marker}'\nexit 1\n")
        hook.chmod(0o700)
        before = helpers.output(("git", "rev-parse", "HEAD"), self.repo)
        result = self.publish()
        self.assertEqual(result["outcome"], "published")
        self.assertEqual(self.tip(), self.target)
        self.assertFalse(marker.exists())
        self.assertEqual(helpers.output(("git", "rev-parse", "HEAD"), self.repo), before)
        self.assertEqual(self.publish(), result)
        self.assertEqual(len(list(self.ledger.glob("*.push-*.log"))), 1)
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='publication-completed'").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT status FROM epoch_builds WHERE id=?", (self.build,)).fetchone()[0], "accepted")
            self.assertEqual(db.execute("PRAGMA foreign_key_check").fetchall(), [])

    def test_stale_remote_stops_before_intent_or_push(self):
        other = helpers.commit_change(self.repo, self.base, "README.md", "other owner\n")
        helpers.run(("git", "push", "--quiet", "origin", f"{other}:refs/heads/main"), self.repo)
        with self.assertRaisesRegex(ValueError, "moved unexpectedly"):
            self.publish()
        self.assertEqual(self.tip(), other)
        self.assertEqual(list(self.ledger.glob("*.intent.json")), [])

    def test_remote_moves_between_preflight_and_push_even_if_ff_possible(self):
        real_push = publisher.push
        def race(*args):
            helpers.run(("git", "push", "--quiet", "origin", f"{self.middle}:refs/heads/main"), self.repo)
            return real_push(*args)
        with mock.patch.object(publisher, "push", side_effect=race):
            with self.assertRaisesRegex(ValueError, "normal publication push failed"):
                self.publish()
        self.assertEqual(self.tip(), self.middle)
        self.assertEqual(len(list(self.ledger.glob("*.intent.json"))), 1)
        self.assertEqual(list(self.ledger.glob("*.receipt.json")), [])
        with self.assertRaisesRegex(ValueError, "moved unexpectedly"):
            self.publish()

    def test_push_before_receipt_crash_recovers_without_second_push(self):
        real_retain = publisher.retain
        def crash(path, data, *args):
            if path.name.endswith(".receipt.json"):
                raise OSError("simulated post-push crash")
            return real_retain(path, data, *args)
        with mock.patch.object(publisher, "retain", side_effect=crash):
            with self.assertRaisesRegex(OSError, "post-push crash"):
                self.publish()
        self.assertEqual(self.tip(), self.target)
        with mock.patch.object(publisher, "push", side_effect=AssertionError("duplicate push")):
            result = self.publish()
        self.assertEqual(result["outcome"], "recovered")
        self.assertEqual(self.publish(), result)

    def test_receipt_before_event_crash_repairs_only_mirror(self):
        real_record = publisher.record
        def crash(database, build, path, kind):
            if kind == "publication-completed":
                raise OSError("simulated event crash")
            return real_record(database, build, path, kind)
        with mock.patch.object(publisher, "record", side_effect=crash):
            with self.assertRaisesRegex(OSError, "event crash"):
                self.publish()
        self.assertIsNone(publisher.verify_receipt(self.database, self.build, self.repo, self.ledger, expected_main=self.base))
        with mock.patch.object(publisher, "push", side_effect=AssertionError("duplicate push")):
            result = self.publish()
        self.assertEqual(publisher.verify_receipt(self.database, self.build, self.repo, self.ledger,
                                                 expected_main=self.base), result)

    def test_already_remote_without_durable_intent_is_not_claimed(self):
        helpers.run(("git", "push", "--quiet", "origin", f"{self.target}:refs/heads/main"), self.repo)
        with self.assertRaisesRegex(ValueError, "moved unexpectedly"):
            self.publish()
        self.assertEqual(list(self.ledger.glob("*.receipt.json")), [])

    def test_historical_receipt_verifies_after_own_later_publication(self):
        first = self.publish()
        second_build, second_target, _ = self.seed_delivery("second", self.target, "FEM", helpers.ORACLES[1])
        publisher.publish(self.database, second_build, self.repo, self.ledger, expected_main=self.target)
        self.assertEqual(self.tip(), second_target)
        with mock.patch.object(publisher, "remote_main", side_effect=AssertionError("historical receipt queried remote")):
            self.assertEqual(publisher.verify_receipt(self.database, self.build, self.repo, self.ledger,
                                                     expected_main=self.base), first)
            self.assertEqual(self.publish(), first)

    def test_real_rollout_publishes_and_replays_receipt_chain(self):
        from card_agent_rollout import CONTRACT, Rollout
        config = {"contract": CONTRACT, "expected_main": self.base, "remote": "origin",
                  "branch": "refs/heads/main", "ledger_dir": str(self.ledger)}
        rollout = Rollout(self.database, self.repo, config, self.base)
        rollout.require_remote_head()
        first_build = self.report()
        rollout.accept(first_build)
        self.assertEqual(rollout.head, self.target)
        second_build, second_target, _ = self.seed_delivery("second", self.target, "FEM", helpers.ORACLES[1])
        second_report = json.loads((self.root / "second-build.json").read_text())
        self.assertEqual(second_report["build_id"], second_build)
        rollout.accept(second_report)
        self.assertEqual(rollout.head, second_target)
        self.assertEqual(rollout.summary()["published_epochs"], 2)
        restored = Rollout(self.database, self.repo, config, self.base)
        with mock.patch.object(publisher, "push", side_effect=AssertionError("historical replay pushed")):
            restored.accept(first_build, recovered=True)
            restored.accept(second_report, recovered=True)
        restored.require_remote_head()
        self.assertEqual(restored.summary(), rollout.summary())

    def test_wrong_tree_or_nonaccepted_build_never_publishes(self):
        for query in ("UPDATE epoch_builds SET status='ready'", "UPDATE epoch_builds SET delivery_tree='wrong'",
                      "UPDATE epochs SET status='retired'", "UPDATE candidates SET status='verified'"):
            with self.subTest(query=query), closing(store.connect(self.database)) as db:
                db.execute("SAVEPOINT corrupt")
                db.execute(query)
                db.commit()
                with self.assertRaises(ValueError):
                    self.publish()
                if "epoch_builds SET status" in query:
                    db.execute("UPDATE epoch_builds SET status='accepted'")
                elif "delivery_tree" in query:
                    db.execute("UPDATE epoch_builds SET delivery_tree=?", (self.report()["delivery_tree"],))
                elif "epochs SET" in query:
                    db.execute("UPDATE epochs SET status='completed'")
                else:
                    db.execute("UPDATE candidates SET status='promoted'")
                db.commit()
        self.assertEqual(self.tip(), self.base)

    def test_native_gate_failures_fast_lane_and_wrong_commit_rejected(self):
        original = json.loads((self.root / "first-native-gate.json").read_text())
        for change in (lambda v: v.update(failures=["required gate failed"]),
                       lambda v: v.update(verification_lane="fast-correctness"),
                       lambda v: v["git"].update(commit=self.middle), lambda v: v["stages"].pop()):
            with self.subTest(change=change):
                value = copy.deepcopy(original)
                change(value)
                gate_path = self.root / (publisher.digest(value) + ".json")
                gate_path.write_text(json.dumps(value))
                report = self.report()
                report["stages"][0]["gate_report"] = reports.describe(gate_path)
                with closing(store.connect(self.database)) as db, db:
                    reports.register(db, [reports.describe(gate_path)])
                self.replace_report(report)
                with self.assertRaises(ValueError):
                    self.publish()
        self.assertEqual(self.tip(), self.base)

    def test_wrong_review_tree_or_profile_rejected_after_digest_rebinding(self):
        report = self.report()
        review_id = report["semantic_reviews"][0]["job_id"]
        with closing(store.connect(self.database)) as db:
            original = json.loads(db.execute("SELECT result_json FROM jobs WHERE id=?", (review_id,)).fetchone()[0])
        for change in (lambda v: v.update(tree="f" * 40),
                       lambda v: v["execution"].update(profile="luna-edit")):
            with self.subTest(change=change):
                receipt = copy.deepcopy(original)
                change(receipt)
                with closing(store.connect(self.database)) as db, db:
                    db.execute("UPDATE jobs SET result_json=? WHERE id=?", (json.dumps(receipt), review_id))
                report["semantic_reviews"][0]["receipt_digest"] = review.digest(receipt)
                self.replace_report(report)
                with self.assertRaises(ValueError):
                    self.publish()
        self.assertEqual(self.tip(), self.base)

    def test_corrupt_bundle_or_gate_is_not_trusted(self):
        for path in (self.root / "first-delivery.bundle", self.root / "first-native-gate.json"):
            with self.subTest(path=path):
                original = path.read_bytes()
                path.write_bytes(b"corrupted evidence")
                with self.assertRaises(ValueError):
                    self.publish()
                path.write_bytes(original)
        self.assertEqual(self.tip(), self.base)

    def test_unsafe_branch_remote_and_wrong_expected_base_rejected(self):
        for kwargs in ({"branch": "+refs/heads/main"}, {"branch": "refs/heads/other"}, {"remote": "--all"},
                       {"expected_main": self.middle}, {"expected_main": "HEAD"}):
            with self.subTest(kwargs=kwargs), self.assertRaises(ValueError):
                self.publish(**kwargs)
        self.assertEqual(self.tip(), self.base)

    def test_concurrent_publishers_share_the_ledger_lock(self):
        entered, release = threading.Event(), threading.Event()
        real_push = publisher.push
        def slow_push(*args):
            entered.set()
            self.assertTrue(release.wait(10))
            return real_push(*args)
        with mock.patch.object(publisher, "push", side_effect=slow_push), ThreadPoolExecutor(max_workers=2) as pool:
            first = pool.submit(self.publish)
            try:
                self.assertTrue(entered.wait(10))
                with self.assertRaisesRegex(ValueError, "publication lock"):
                    self.publish()
                with self.assertRaisesRegex(ValueError, "publication lock"):
                    publisher.publish(self.database, self.build, self.repo, self.root / "other-ledger",
                                      expected_main=self.base)
            finally:
                release.set()
            self.assertEqual(first.result()["outcome"], "published")
        self.assertEqual(self.tip(), self.target)

    def test_unresolved_prior_intent_blocks_new_publication(self):
        with mock.patch.object(publisher, "push", side_effect=ValueError("network unavailable")):
            with self.assertRaisesRegex(ValueError, "network unavailable"):
                self.publish()
        second_build, _, _ = self.seed_delivery("second", self.target, "FEM", helpers.ORACLES[1])
        with self.assertRaisesRegex(ValueError, "intent is unresolved"):
            publisher.publish(self.database, second_build, self.repo, self.ledger, expected_main=self.target)
        self.assertEqual(self.tip(), self.base)

    def test_clean_publisher_clone_imports_only_retained_delivery_objects(self):
        clone = self.root / "publisher-clone"
        helpers.run(("git", "clone", "--quiet", "--branch", "main", str(self.remote), str(clone)), self.root)
        before = helpers.output(("git", "rev-parse", "HEAD"), clone)
        result = publisher.publish(self.database, self.build, clone, self.ledger, expected_main=self.base)
        self.assertEqual(result["observed_main"], self.target)
        self.assertEqual(helpers.output(("git", "rev-parse", "HEAD"), clone), before)
        self.assertEqual(helpers.output(("git", "status", "--porcelain"), clone), "")

    def test_tampered_receipt_and_symlink_ledger_rejected(self):
        self.publish()
        receipt = next(self.ledger.glob("*.receipt.json"))
        receipt.write_text(receipt.read_text() + "\n")
        with self.assertRaisesRegex(ValueError, "durable event"):
            publisher.verify_receipt(self.database, self.build, self.repo, self.ledger, expected_main=self.base)
        symlink = self.root / "untrusted-ledger"
        symlink.symlink_to(self.ledger, target_is_directory=True)
        with self.assertRaisesRegex(ValueError, "operator-owned"):
            publisher.publish(self.database, self.build, self.repo, symlink, expected_main=self.base)


if __name__ == "__main__":
    unittest.main()
