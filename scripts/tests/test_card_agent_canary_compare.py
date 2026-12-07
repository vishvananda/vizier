from __future__ import annotations

import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest


SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_store as store

SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_canary_compare_tests",
    SCRIPTS / "card-agent-canary-compare.py",
)
assert SPEC is not None and SPEC.loader is not None
comparison = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = comparison
SPEC.loader.exec_module(comparison)


class CardAgentCanaryComparisonTests(unittest.TestCase):
    def test_retains_a_passing_comparison(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_run(database, root, canary_rate=4.0)

            report = comparison.compare(
                database, "canary-example", root / "comparison.json"
            )

            self.assertEqual(report["status"], "passed")
            self.assertEqual(report["baseline"]["cards_per_hour"], 2.0)
            self.assertEqual(report["change"]["cards_per_hour_ratio"], 2.0)
            connection = store.connect(database)
            retained = connection.execute(
                "SELECT status, report_digest FROM canary_comparisons"
            ).fetchone()
            self.assertEqual(retained["status"], "passed")
            self.assertEqual(
                retained["report_digest"], store.sha256(root / "comparison.json")
            )
            connection.close()

    def test_retains_a_failed_throughput_comparison(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_run(database, root, canary_rate=1.0)

            report = comparison.compare(
                database, "canary-example", root / "comparison.json"
            )

            self.assertEqual(report["status"], "failed")
            self.assertIn("did not improve", report["reason"])
            connection = store.connect(database)
            self.assertEqual(
                connection.execute(
                    "SELECT status FROM canary_comparisons"
                ).fetchone()[0],
                "failed",
            )
            connection.close()

    def test_rejects_a_canary_that_only_promoted_preexisting_work(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_run(database, root, canary_rate=1.0, fresh_cards=0)

            with self.assertRaisesRegex(ValueError, "canary verified cards"):
                comparison.compare(
                    database, "canary-example", root / "comparison.json"
                )

    def test_unknown_baseline_is_retained_without_claiming_improvement(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_run(database, root, canary_rate=4.0, missing_time=True)
            report = comparison.compare(database, "canary-example", root / "comparison.json")
            self.assertEqual(report["status"], "not-comparable")
            self.assertIsNone(report["change"]["cards_per_hour_ratio"])
            self.assertIsNone(report["change"]["manual_intervention_seconds"])
            self.assertEqual(report["canary"]["cards_per_hour"], 4.0)
            with store.connect(database) as connection:
                self.assertEqual(connection.execute("SELECT status FROM canary_comparisons").fetchone()[0], "not-comparable")


def seed_run(
    database: Path, root: Path, *, canary_rate: float, fresh_cards: int = 1, missing_time: bool = False
) -> None:
    review = root / "review.json"
    review.write_text(
        json.dumps(
            {
                "contract": "card-agent-retrospective-v1",
                "schema_version": 1,
                "review_id": "arn-atq-review",
                "measurements": {
                    "throughput": {
                        "verified_cards": 2,
                        "elapsed_seconds": None if missing_time else 3600,
                        "manual_intervention_seconds": None if missing_time else 300,
                        "scope": "queue-start-to-green-delivery-v1",
                        **({"timing_limitations": "Historical timing not retained."} if missing_time else {}),
                    }
                },
            }
        )
        + "\n",
        encoding="utf-8",
    )
    canary = root / "canary.json"
    elapsed = 3600 / canary_rate
    canary.write_text(
        json.dumps(
            {
                "contract": "card-agent-canary-report-v1",
                "schema_version": 1,
                "canary_id": "canary-example",
                "status": "ready-for-publication",
                "manual_interventions": 0,
                "performance": {
                    "throughput_scope": "queue-start-to-green-delivery-v1",
                    "cards": 1,
                    "fresh_cards": fresh_cards,
                    "preexisting_cards": 1 - fresh_cards,
                    "elapsed_seconds": elapsed,
                    "cards_per_hour": canary_rate if fresh_cards else 0,
                },
            }
        )
        + "\n",
        encoding="utf-8",
    )
    connection = store.connect(database)
    store.create_schema(connection)
    with connection:
        review_digest = store.register_artifact(
            connection, review, "application/json"
        )
        canary_digest = store.register_artifact(
            connection, canary, "application/json"
        )
        stamp = store.now()
        connection.execute(
            "INSERT INTO workflow_reviews(id, start_commit, end_commit, "
            "review_digest, status, workflow_versions_json, created_at, updated_at) "
            "VALUES('arn-atq-review', ?, ?, ?, 'frozen', '{}', ?, ?)",
            ("a" * 40, "b" * 40, review_digest, stamp, stamp),
        )
        connection.execute(
            "INSERT INTO canary_runs(id, status, review_id, initial_base, "
            "current_base, target_epochs, completed_epochs, config_json, "
            "report_digest, started_at, updated_at, finished_at) "
            "VALUES('canary-example', 'ready-for-publication', 'arn-atq-review', "
            "?, ?, 2, 2, '{}', ?, ?, ?, ?)",
            ("b" * 40, "c" * 40, canary_digest, stamp, stamp, stamp),
        )
    connection.close()


if __name__ == "__main__":
    unittest.main()
