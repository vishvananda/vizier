from contextlib import closing
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_semantic_gate as semantic
import card_agent_store as store
from card_agent_review import POLICY, digest
from card_agent_profiles import lane_receipt
from test_card_agent_store import seed_job
from test_card_agent_epoch_build import create_repo


class SemanticGateTests(unittest.TestCase):
    def source(self, root):
        repo, base = create_repo(root / "repo")
        (repo / "owner.txt").write_text("review this change\n")
        semantic.git(repo, "add", "owner.txt")
        semantic.git(repo, "commit", "-m", "Add owner")
        return repo, base, semantic.git(repo, "rev-parse", "HEAD")

    def test_pending_is_retained_and_rerunning_does_not_duplicate(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base, target = self.source(root)
            database = root / "queue.sqlite"
            seed_job(database)
            for _ in range(2):
                with self.assertRaisesRegex(ValueError, "remains pending"):
                    semantic.require_review(
                        database,
                        "wave-1",
                        repo,
                        base,
                        target,
                        "Foundation owner",
                        "foundation-owner",
                        {},
                        timeout=0,
                    )
            with closing(store.connect(database)) as db:
                self.assertEqual(
                    db.execute(
                        "SELECT count(*) FROM jobs WHERE kind='semantic-review'"
                    ).fetchone()[0],
                    1,
                )
                self.assertEqual(
                    db.execute(
                        "SELECT status FROM jobs WHERE kind='semantic-review'"
                    ).fetchone()[0],
                    "queued",
                )

    def test_receipt_must_approve_the_exact_tree(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base, target = self.source(root)
            database = root / "queue.sqlite"
            seed_job(database)
            job = semantic.review_job(
                repo, base, target, "Foundation owner", "foundation-owner", {}
            )
            semantic.enqueue(database, "wave-1", job)
            receipt = {
                "policy": POLICY,
                "job_digest": digest(job),
                "commit": target,
                "tree": semantic.git(repo, "rev-parse", "HEAD^{tree}"),
                "execution": lane_receipt("astra-review"),
                "result": {
                    "decision": "approve",
                    "summary": "Checked",
                    "findings": [],
                    "evidence": ["integration-boundary"],
                },
            }
            with closing(store.connect(database)) as db, db:
                db.execute(
                    "UPDATE jobs SET status='reviewed',result_json=? WHERE id=?",
                    (json.dumps(receipt), job["job_id"]),
                )
            result = semantic.require_review(
                database,
                "wave-1",
                repo,
                base,
                target,
                "Foundation owner",
                "foundation-owner",
                {},
                timeout=0,
            )
            self.assertEqual(result["commit"], target)
            report_path = root / "ready.json"
            report_path.write_text(json.dumps({"semantic_reviews": [result]}))
            with closing(store.connect(database)) as db, db:
                report_digest = store.register_artifact(db, report_path, "application/json")
            build = dict(report_digest=report_digest, delivery_commit=target, delivery_tree=receipt["tree"])
            semantic.require_delivery_review(database, build)
            with self.assertRaisesRegex(ValueError, "exact delivery review"):
                semantic.require_delivery_review(database, dict(build, delivery_tree="c" * 40))
            receipt["tree"] = "b" * 40
            with closing(store.connect(database)) as db, db:
                db.execute(
                    "UPDATE jobs SET result_json=? WHERE id=?",
                    (json.dumps(receipt), job["job_id"]),
                )
            with self.assertRaisesRegex(ValueError, "receipt changed"):
                semantic.require_delivery_review(database, build)
            with self.assertRaisesRegex(ValueError, "stale"):
                semantic.require_review(
                    database,
                    "wave-1",
                    repo,
                    base,
                    target,
                    "Foundation owner",
                    "foundation-owner",
                    {},
                    timeout=0,
                )

    def test_old_ready_report_without_review_cannot_be_accepted(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database)
            path = root / "ready.json"
            path.write_text('{"status":"ready"}')
            with closing(store.connect(database)) as db, db:
                report_digest = store.register_artifact(db, path, "application/json")
            with self.assertRaisesRegex(ValueError, "exact delivery review"):
                semantic.require_delivery_review(database, dict(report_digest=report_digest, delivery_commit="a" * 40, delivery_tree="b" * 40))

    def test_refusal_is_not_retried_or_verified(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base, target = self.source(root)
            database = root / "queue.sqlite"
            seed_job(database)
            job = semantic.review_job(
                repo, base, target, "Foundation owner", "foundation-owner", {}
            )
            semantic.enqueue(database, "wave-1", job)
            with closing(store.connect(database)) as db, db:
                db.execute(
                    "UPDATE jobs SET status='needs_review' WHERE id=?", (job["job_id"],)
                )
            with self.assertRaisesRegex(ValueError, "requires owner action"):
                semantic.require_review(
                    database,
                    "wave-1",
                    repo,
                    base,
                    target,
                    "Foundation owner",
                    "foundation-owner",
                    {},
                    timeout=0,
                )

    def test_evidence_cannot_silently_truncate(self):
        with tempfile.TemporaryDirectory() as directory:
            repo, base, target = self.source(Path(directory))
            with self.assertRaisesRegex(ValueError, "32 KiB"):
                semantic.review_job(
                    repo,
                    base,
                    target,
                    "Foundation",
                    "foundation-owner",
                    {"large": "x" * 32000},
                )


if __name__ == "__main__":
    unittest.main()
