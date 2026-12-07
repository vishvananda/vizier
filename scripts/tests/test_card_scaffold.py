from __future__ import annotations

import json
from pathlib import Path
import tempfile
import tomllib
import unittest
from unittest.mock import patch

from scripts import card_scaffold


ORACLE_A = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"
ORACLE_B = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb"


class CardScaffoldTests(unittest.TestCase):
    def test_cluster_cli_writes_the_requested_scaffold(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            audit = root / "audit.json"
            output = root / "output"
            audit.write_text(json.dumps(self.audit()), encoding="utf-8")
            arguments = [
                "scaffold-card-cluster.py",
                "--set-code",
                "ARN",
                "--route",
                "A",
                "--delivery-scope",
                "engine-local",
                "--output",
                str(output),
                str(audit),
                "1",
                "upkeep-damage",
            ]

            with patch("sys.argv", arguments):
                self.assertEqual(card_scaffold.main(), 0)

            self.assertTrue((output / "upkeep-damage/verification.conf").is_file())

    def test_semantic_cluster_uses_set_owned_paths_and_complete_blockers(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            audit = root / "audit.json"
            audit.write_text(json.dumps(self.audit()), encoding="utf-8")

            card_scaffold.scaffold(
                "arn",
                audit,
                1,
                "upkeep-damage",
                root / "target",
                repository_root=root,
                route="C",
                delivery_scope="engine-local",
                serialization_owner="foundation lane",
                reserved_format_boundaries=["rules IR 70"],
                review_started_at="2026-09-01T12:00:00Z",
            )

            destination = root / "target" / "upkeep-damage"
            verification = tomllib.loads(
                (destination / "verification.conf").read_text(encoding="utf-8")
            )
            self.assertEqual(verification["set_code"], "ARN")
            self.assertEqual(verification["semantic_fragments"], ["trigger:step"])
            self.assertEqual(verification["complete_unlock_count"], 1)
            self.assertEqual(verification["verification_version"], 3)
            self.assertEqual(verification["route"], "C")
            self.assertEqual(verification["delivery_scope"], "engine-local")
            self.assertEqual(verification["serialization_owner"], "foundation lane")
            self.assertEqual(verification["reserved_format_boundaries"], ["rules IR 70"])
            self.assertEqual(
                verification["representation_review_started_at"],
                "2026-09-01T12:00:00Z",
            )
            self.assertEqual(verification["canonical_rendering"], "pending")
            self.assertEqual(verification["effective_rendering"], "pending")
            self.assertEqual(
                {card["name"]: len(card["blockers"]) for card in verification["cards"]},
                {"Alpha": 2, "Beta": 1},
            )
            self.assertTrue(
                (
                    destination
                    / "compliance"
                    / "cases"
                    / "sets"
                    / "ARN"
                    / "alpha.mtg.template"
                ).is_file()
            )
            support = destination / "fixtures" / "card-support" / "ARN" / "cards"
            self.assertTrue((support / "aa" / f"{ORACLE_A}.json.template").is_file())
            self.assertTrue((support / "bb" / f"{ORACLE_B}.json.template").is_file())
            self.assertFalse((destination / "fixtures" / "cards" / "supported.jsonl").exists())
            close = (destination / "batch-close.md.template").read_text(encoding="utf-8")
            self.assertIn("Focused evidence (s)", close)
            self.assertIn("| Alpha | C | engine-local | TODO |", close)
            self.assertIn("Start head: `TODO`", close)
            self.assertIn("## Throughput evidence", close)
            self.assertIn("Build/preparation (s)", close)
            self.assertIn("## Consolidation review", close)
            self.assertIn("## Performance evidence", close)
            self.assertIn("Launcher retired instructions exclude child processes", close)
            self.assertIn("fresh/checked-reference evidence", close)
            self.assertIn("per-route focused median/p95 and sample counts", close)
            self.assertIn("Amortize each foundation across its named consumers", close)
            self.assertIn("Use `unavailable` for data that was not captured", close)
            self.assertIn("do not combine --systemic with --promote", close)
            self.assertIn("preceding stable phase", close)
            self.assertIn("empty or constrained initial pool", close)
            self.assertIn("positive result as well as the suppressed action", close)
            self.assertIn("census traversal of every payload and owner", close)
            self.assertIn("behavioral witness", close)
            self.assertIn("intended final rejection point and a legal control", close)
            self.assertIn("one committed effect identity", close)
            self.assertIn("bounded per-part captures, and group retirement", close)
            self.assertIn("shared tag decoder and test unknown tags", close)
            self.assertIn("compare IR query and characteristic-expression callers", close)
            self.assertIn("test crossed payload/timing combinations", close)
            self.assertIn("finish assembly to rebuild indexes", close)

    def test_named_batch_scaffolds_already_parsed_cards(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            audit = root / "audit.json"
            report = self.audit()
            report["cards"][0]["status"] = "parsed"
            report["cards"][0]["blockers"] = []
            audit.write_text(json.dumps(report), encoding="utf-8")

            card_scaffold.scaffold_batch(
                "ARN",
                audit,
                "m2-a-parsed",
                [ORACLE_A],
                root / "target",
                repository_root=root,
                route="A",
                delivery_scope="card-local",
                review_started_at="2026-09-01T13:00:00Z",
            )

            destination = root / "target/m2-a-parsed"
            verification = tomllib.loads(
                (destination / "verification.conf").read_text(encoding="utf-8")
            )
            self.assertEqual(verification["gap_kind"], "named-batch")
            self.assertEqual(verification["cards"][0]["blocker_count"], 0)
            self.assertEqual(
                verification["cards"][0]["focused_evidence_elapsed_seconds"],
                "pending",
            )
            self.assertTrue(
                (destination / "compliance/cases/sets/ARN/alpha.mtg.template").is_file()
            )

    @staticmethod
    def audit() -> dict:
        blocker_a = {
            "gap_kind": "unsupported_syntax",
            "ability_clause": "at the beginning of your upkeep, this creature deals damage.",
            "semantic_fragments": ["action:damage", "trigger:step"],
            "likely_primitives": ["EffectSpec::DealDamage", "TriggerSpec"],
            "provisional_route": "A",
        }
        blocker_b = {
            "gap_kind": "unsupported_syntax",
            "ability_clause": "this creature doesn't untap.",
            "semantic_fragments": ["action:untap"],
            "likely_primitives": ["ActionKind::SetObjectTapped"],
            "provisional_route": "C",
        }
        return {
            "schema_version": 3,
            "cards": [
                {
                    "name": "Alpha",
                    "oracle_id": ORACLE_A,
                    "status": "unsupported",
                    "provisional_route": "C",
                    "blockers": [blocker_a, blocker_b],
                },
                {
                    "name": "Beta",
                    "oracle_id": ORACLE_B,
                    "status": "unsupported",
                    "provisional_route": "A",
                    "blockers": [blocker_a],
                },
            ],
            "semantic_clusters": [
                {
                    "rank": 1,
                    "semantic_fragments": ["trigger:step"],
                    "ability_clauses": [blocker_a["ability_clause"]],
                    "likely_primitives": blocker_a["likely_primitives"],
                    "provisional_route": "A",
                    "blocked_count": 2,
                    "complete_unlock_count": 1,
                    "score": 1201,
                    "blocked_cards": [
                        {"name": "Alpha", "oracle_id": ORACLE_A, "remaining_blocker_count": 1},
                        {"name": "Beta", "oracle_id": ORACLE_B, "remaining_blocker_count": 0},
                    ],
                    "unlocked_cards": [{"name": "Beta", "oracle_id": ORACLE_B}],
                }
            ],
            "ranked_gaps": [],
        }


if __name__ == "__main__":
    unittest.main()
