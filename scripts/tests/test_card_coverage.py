from __future__ import annotations

import contextlib
import gzip
import hashlib
import io
import json
from pathlib import Path
import tempfile
import unittest

from scripts import card_coverage, card_set


LEGAL = {"vintage": "legal"}
NOT_LEGAL = {"vintage": "not_legal"}
SET_TYPES = {
    "lea": "core", "2ed": "core", "arn": "expansion", "xyz": "expansion",
    "cmd": "commander", "ppp": "promo", "promoxyz": "promo", "promobook": "promo",
    "unh": "funny", "ydmu": "alchemy", "nxt": "expansion", "c99": "commander",
    "r99": "expansion",
}


def identity(number: int) -> str:
    return f"{number:08d}-0000-4000-8000-000000000000"


# name: (oracle facts, [(set, collector, reprint, printing overrides)])
CARDS = {
    "Alpha Bear": ({}, [("lea", "1", False, {}), ("2ed", "1", True, {})]),
    "Old Card": ({}, [("arn", "1", False, {})]),
    "New Card": ({}, [("xyz", "1", False, {})]),
    "Promo First": ({}, [("promoxyz", "1", False, {}), ("xyz", "2", True, {})]),
    "Promo Only": ({}, [("promobook", "1", False, {})]),
    "Promo Reprinted": ({}, [("ppp", "1", False, {}), ("cmd", "2", True, {})]),
    "Commander Card": ({}, [("cmd", "1", False, {})]),
    "Reprinted Later": ({}, [("c99", "1", False, {}), ("r99", "1", True, {})]),
    "Bear Token": ({"layout": "token"}, [("xyz", "T1", False, {"layout": "token"})]),
    "Acorn Card": ({"legalities": NOT_LEGAL}, [("unh", "1", False, {"legalities": NOT_LEGAL})]),
    "Alchemy Card": ({}, [("ydmu", "1", False, {"games": ["arena"]})]),
    "Preview Card": ({}, [("nxt", "1", False, {"released_at": "2026-09-01"})]),
}


class CoverageFixture:
    def __init__(self, root: Path, registry: str = "") -> None:
        self.root = root
        oracle_rows, default_rows = [], []
        for number, (name, (facts, printings)) in enumerate(CARDS.items(), 1):
            oracle_id = identity(number)
            base = {
                "oracle_id": oracle_id, "name": name, "layout": "normal",
                "type_line": "Creature", "legalities": LEGAL, **facts,
            }
            oracle_rows.append(base)
            for code, collector, reprint, overrides in printings:
                default_rows.append({
                    **base,
                    "set": code, "set_type": SET_TYPES[code], "set_name": code.upper(),
                    "set_uri": f"https://api.scryfall.com/sets/{code}",
                    "set_search_uri": f"https://api.scryfall.com/cards/search?q=e:{code}",
                    "collector_number": collector, "lang": "en", "games": ["paper"],
                    "reprint": reprint, "released_at": "2000-01-01", **overrides,
                })
        self.oracle = self.write_rows("oracle.jsonl.gz", oracle_rows)
        self.default = self.write_rows("default.jsonl.gz", default_rows)
        self.manifest = root / "manifest.json"
        self.manifest.write_text(json.dumps({"entries": {
            "default_cards": {"sha256": self.digest(self.default),
                              "updated_at": "2026-08-27T21:05:41+00:00"},
            "oracle_cards": {"sha256": "0" * 64, "updated_at": "2026-08-22T21:02:00+00:00"},
            "oracle_grammar_source": {"sha256": self.digest(self.oracle)},
            "comprehensive_rules": {"effective_date": "2026-08-07"},
        }}))
        self.registry = root / card_set.SETS_COVERAGE
        self.registry.parent.mkdir(parents=True)
        self.registry.write_text(
            'coverage_version = 1\noracle_release = "oracle-test"\n\n'
            '[[sets]]\ncode = "ARN"\ndisposition = "suite"\n\n'
            '[[sets]]\ncode = "LEA"\ndisposition = "equivalent_to"\nequivalent_to = "2ED"\n'
            + registry
        )
        card_set.import_membership(card_set.set_context("ARN", root), self.default, self.manifest)

    def write_rows(self, name: str, rows: list[dict]) -> Path:
        path = self.root / name
        with gzip.open(path, "wt", encoding="utf-8") as stream:
            for row in rows:
                stream.write(json.dumps(row) + "\n")
        return path

    @staticmethod
    def digest(path: Path) -> str:
        return hashlib.sha256(path.read_bytes()).hexdigest()

    def report(self) -> dict:
        snapshot = card_coverage.read_snapshot(self.oracle, self.default, self.manifest)
        return card_coverage.coverage_report(
            snapshot,
            card_coverage.imported_sets(self.root / "fixtures/card-support"),
            card_set.registered_sets(self.registry),
        )

    def arguments(self) -> list[str]:
        return [
            "--oracle", str(self.oracle), "--default-cards", str(self.default),
            "--manifest", str(self.manifest),
            "--support-root", str(self.root / "fixtures/card-support"),
            "--sets-registry", str(self.registry),
        ]


class CardCoverageTests(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.fixture = CoverageFixture(Path(directory.name))

    def test_playable_count_names_every_exclusion(self) -> None:
        report = self.fixture.report()
        self.assertEqual(report["oracle_cards"], 12)
        self.assertEqual(report["playable"], 8)
        self.assertEqual(report["excluded"], {
            "layout token": 1,
            "no English paper printing": 1,
            "not legal in any format, first printed in funny": 1,
            "unreleased on the snapshot date": 1,
        })

    def test_imported_and_equivalent_sets_cover_without_being_planned(self) -> None:
        report = self.fixture.report()
        self.assertEqual(report["covered"], {
            "imported": ["ARN"], "registered": ["LEA"], "equivalent": {"LEA": "2ED"},
            "cards": 2,
        })
        self.assertNotIn("LEA", report["plan"]["to_import"])
        self.assertNotIn("2ED", report["plan"]["to_import"])
        self.assertNotIn("ARN", report["plan"]["to_import"])

    def test_any_registered_set_covers_and_is_never_planned(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            fixture = CoverageFixture(
                Path(directory), '\n[[sets]]\ncode = "CMD"\ndisposition = "suite"\n'
            )
            report = fixture.report()
        self.assertEqual(report["covered"]["registered"], ["CMD", "LEA"])
        self.assertEqual(report["covered"]["cards"], 4)
        self.assertEqual(report["plan"]["to_import"], ["C99", "XYZ"])

    def test_plan_prefers_originals_and_drops_redundant_promos(self) -> None:
        report = self.fixture.report()
        self.assertEqual(report["plan"]["to_import"], ["C99", "CMD", "XYZ"])
        rows = {row["code"]: row for row in report["plan"]["sets"]}
        self.assertEqual(rows["CMD"]["playable_cards"], 2)
        self.assertEqual(rows["XYZ"]["unique_cards"], 2)
        self.assertEqual(report["plan"]["covered"], 7)

    def test_missing_cards_name_the_set_the_importer_rejects(self) -> None:
        report = self.fixture.report()
        self.assertEqual(report["missing"], {
            "only in sets the importer rejects: PROMOBOOK (set code is not three to five characters)":
                ["Promo Only"],
        })
        rejected = "set code is not three to five characters"
        self.assertEqual(report["rejected_sets"], {"PROMOBOOK": rejected, "PROMOXYZ": rejected})

    def test_cli_prints_the_sets_to_import(self) -> None:
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            self.assertEqual(card_coverage.main([*self.fixture.arguments(), "--sets"]), 0)
        self.assertEqual(output.getvalue(), "C99 CMD XYZ\n")
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            card_coverage.main(self.fixture.arguments())
        self.assertIn("Predicted coverage after importing them: 7 / 8", output.getvalue())

    def test_snapshot_pins_are_verified(self) -> None:
        self.fixture.oracle.write_bytes(b"changed")
        with contextlib.redirect_stderr(io.StringIO()) as error:
            self.assertEqual(card_coverage.cli(self.fixture.arguments()), 2)
        self.assertIn("pinned SHA-256", error.getvalue())


if __name__ == "__main__":
    unittest.main()
