from __future__ import annotations

import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_store as store

SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_retrospective_tests", SCRIPTS / "card-agent-retrospective.py"
)
assert SPEC is not None and SPEC.loader is not None
retrospective = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = retrospective
SPEC.loader.exec_module(retrospective)


class CardAgentRetrospectiveTests(unittest.TestCase):
    def test_missing_rebase_counters_require_an_explicit_measurement_limitation(self):
        value = reconciliation_value("a" * 40, "b" * 40, Path(__file__))
        value["measurements"].update(gate_instructions_retired=None, manual_repair_seconds=None)
        with self.assertRaisesRegex(ValueError, "timing_limitations"):
            retrospective.parse_reconciliation(value)
        value["measurements"]["timing_limitations"] = "Linux gate retained CPU and RSS; instructions and operator attention were not measured."
        self.assertIsNone(retrospective.parse_reconciliation(value)["measurements"]["manual_repair_seconds"])
        value["measurements"]["gate_status"] = "failed"
        with self.assertRaisesRegex(ValueError, "did not pass"):
            retrospective.parse_reconciliation(value)

    def test_ingest_is_idempotent_and_freeze_pins_versions(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, start, end = create_repo(root / "repo")
            evidence = root / "timing.json"
            evidence.write_text('{"seconds": 12}\n', encoding="utf-8")
            review = review_value(start, end, evidence)
            review_path = root / "review.json"
            review_path.write_text(json.dumps(review), encoding="utf-8")
            database = root / "queue.sqlite"

            first = retrospective.ingest(database, review_path, repo)
            second = retrospective.ingest(database, review_path, repo)
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "DELETE FROM workflow_review_sets WHERE review_id=?",
                    (review["review_id"],),
                )
            connection.close()
            restored = retrospective.ingest(database, review_path, repo)
            with self.assertRaisesRegex(ValueError, "awaits independent analysis"):
                retrospective.freeze(
                    database,
                    review["review_id"],
                    {"planner": "v2", "prompt": "v6"},
                    root / "premature-freeze.json",
                )
            decision = retrospective.decide(
                database,
                review["review_id"],
                "reduce-validation-waste",
                "accepted",
                "The measured cache reuse lowers validator cost.",
                "validation",
                "validator-v2",
            )
            with self.assertRaisesRegex(ValueError, "Dark rebase analysis"):
                retrospective.freeze(
                    database,
                    review["review_id"],
                    {"planner": "v2", "prompt": "v6"},
                    root / "unreconciled-freeze.json",
                )
            rebase_report = root / "rebase-analysis.json"
            rebase_report.write_text(
                json.dumps(reconciliation_value(start, end, evidence)),
                encoding="utf-8",
            )
            reconciliation = retrospective.reconcile(
                database,
                review["review_id"],
                rebase_report,
                repo,
            )
            frozen = retrospective.freeze(
                database,
                review["review_id"],
                {"planner": "v2", "prompt": "v6"},
                root / "freeze.json",
            )

            self.assertEqual(first, second)
            self.assertEqual(restored["sets"], ["ARN", "ATQ"])
            self.assertEqual(first["findings"], 1)
            self.assertEqual(first["sets"], ["ARN", "ATQ"])
            self.assertEqual(decision["decision"], "accepted")
            self.assertEqual(reconciliation["rebased_commit"], end)
            self.assertEqual(frozen["workflow_versions"]["planner"], "v2")
            self.assertEqual(frozen["review_sets"], ["ARN", "ATQ"])
            self.assertEqual(frozen["rebase_analysis"]["rebased_commit"], end)
            self.assertEqual(
                retrospective.reconcile(
                    database, review["review_id"], rebase_report, repo
                )["report_digest"],
                reconciliation["report_digest"],
            )
            connection = store.connect(database)
            self.assertEqual(
                connection.execute("SELECT status FROM workflow_reviews").fetchone()[0],
                "frozen",
            )
            self.assertEqual(
                connection.execute("SELECT COUNT(*) FROM workflow_finding_evidence").fetchone()[0],
                1,
            )
            connection.close()

    def test_ingest_rejects_changed_evidence(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, start, end = create_repo(root / "repo")
            evidence = root / "timing.json"
            evidence.write_text("changed\n", encoding="utf-8")
            review = review_value(start, end, evidence)
            review["findings"][0]["evidence"][0]["sha256"] = "0" * 64
            review_path = root / "review.json"
            review_path.write_text(json.dumps(review), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "changed evidence"):
                retrospective.ingest(root / "queue.sqlite", review_path, repo)

    def test_independent_analysis_rejects_predecided_findings(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, start, end = create_repo(root / "repo")
            evidence = root / "timing.json"
            evidence.write_text('{"seconds": 12}\n', encoding="utf-8")
            review = review_value(start, end, evidence)
            review["findings"][0]["decision"] = "rejected"
            review_path = root / "review.json"
            review_path.write_text(json.dumps(review), encoding="utf-8")

            with self.assertRaisesRegex(ValueError, "requires pending findings"):
                retrospective.ingest(
                    root / "queue.sqlite",
                    review_path,
                    repo,
                    require_pending=True,
                )

    def test_ingest_rejects_an_unmeasurable_throughput_baseline(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, start, end = create_repo(root / "repo")
            evidence = root / "timing.json"
            evidence.write_text('{"seconds": 12}\n', encoding="utf-8")
            review = review_value(start, end, evidence)
            review["measurements"]["throughput"]["elapsed_seconds"] = 0
            review_path = root / "review.json"
            review_path.write_text(json.dumps(review), encoding="utf-8")

            with self.assertRaisesRegex(ValueError, "throughput values are invalid"):
                retrospective.ingest(root / "queue.sqlite", review_path, repo)

    def test_missing_historical_timing_requires_an_explanation(self) -> None:
        review = review_value("a" * 40, "b" * 40, Path(__file__))
        throughput = review["measurements"]["throughput"]
        throughput["elapsed_seconds"] = None
        throughput["manual_intervention_seconds"] = None
        with self.assertRaisesRegex(ValueError, "throughput values are invalid"):
            retrospective.parse_review(review)
        throughput["timing_limitations"] = "Historical runs did not retain comparable wall/attention time."
        self.assertIsNone(retrospective.parse_review(review)["measurements"]["throughput"]["elapsed_seconds"])


def review_value(start: str, end: str, evidence: Path) -> dict:
    return {
        "contract": "card-agent-retrospective-v1",
        "schema_version": 1,
        "review_id": "arn-atq-review",
        "start_commit": start,
        "end_commit": end,
        "sets": ["ARN", "ATQ"],
        "measurements": {
            "card_counts": {"ARN": 78, "ATQ": 85},
            "failed_checks": [],
            "manual_interventions": [],
            "merge_repairs": [],
            "repeated_checks": [],
            "route_counts": {"A": 10},
            "timing_reports": ["timing.json"],
            "throughput": {
                "verified_cards": 20,
                "elapsed_seconds": 3600,
                "manual_intervention_seconds": 900,
                "scope": "queue-start-to-green-delivery-v1",
            },
        },
        "findings": [
            {
                "id": "reduce-validation-waste",
                "class": "build-validation-waste",
                "summary": "Reuse the fixed validator cache.",
                "decision": "pending",
                "reason": "Retired instructions fell in the measured run.",
                "owner": "review-author",
                "evidence": [
                    {
                        "label": "timing",
                        "media_type": "application/json",
                        "path": evidence.name,
                        "sha256": hashlib.sha256(evidence.read_bytes()).hexdigest(),
                    }
                ],
            }
        ],
    }


def reconciliation_value(start: str, end: str, evidence: Path) -> dict:
    return {
        "contract": "card-agent-rebase-analysis-v1",
        "schema_version": 1,
        "review_id": "arn-atq-review",
        "review_end_commit": end,
        "rebase_base_commit": end,
        "dark_base_commit": start,
        "dark_head_commit": end,
        "rebased_commit": end,
        "measurements": {
            "absorbed_candidates": 0,
            "gate_elapsed_seconds": 12,
            "gate_instructions_retired": 1000,
            "gate_maximum_resident_kib": 1024,
            "gate_status": "passed",
            "gate_system_seconds": 2,
            "gate_user_seconds": 8,
            "manual_repair_seconds": 0,
            "manual_repairs": 0,
            "stale_dependencies": 0,
            "textual_conflicts": 0,
        },
        "finding_outcomes": [
            {
                "finding_id": "reduce-validation-waste",
                "outcome": "confirmed",
                "reason": "The rebased gate retained the measured cache improvement.",
            }
        ],
        "evidence": [
            {
                "label": "rebase timing",
                "media_type": "application/json",
                "path": evidence.name,
                "sha256": hashlib.sha256(evidence.read_bytes()).hexdigest(),
            }
        ],
    }


def create_repo(path: Path) -> tuple[Path, str, str]:
    path.mkdir()
    run(("git", "init", "--quiet"), path)
    run(("git", "config", "user.name", "Test"), path)
    run(("git", "config", "user.email", "test@example.invalid"), path)
    (path / "README.md").write_text("start\n", encoding="utf-8")
    run(("git", "add", "."), path)
    run(("git", "commit", "--quiet", "-m", "start"), path)
    start = output(("git", "rev-parse", "HEAD"), path)
    (path / "README.md").write_text("end\n", encoding="utf-8")
    run(("git", "commit", "--quiet", "-am", "end"), path)
    return path, start, output(("git", "rev-parse", "HEAD"), path)


def run(command: tuple[str, ...], cwd: Path) -> None:
    subprocess.run(command, cwd=cwd, check=True)


def output(command: tuple[str, ...], cwd: Path) -> str:
    return subprocess.run(
        command, cwd=cwd, check=True, text=True, stdout=subprocess.PIPE
    ).stdout.strip()


if __name__ == "__main__":
    unittest.main()
