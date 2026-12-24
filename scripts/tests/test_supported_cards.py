from __future__ import annotations

import json
from pathlib import Path
import tempfile
import unittest

from scripts import card_evidence, card_set, card_support, supported_cards


ORACLE_ID = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"
IMPORT_ARN = "1" * 64
IMPORT_ATQ = "2" * 64
SEMANTIC = "3" * 64


class SupportedCardsTests(unittest.TestCase):
    def test_oracle_refresh_preserves_verified_membership_and_printing(self) -> None:
        first = {"oracle_id": ORACLE_ID, "name": "Shared", "type_line": "Artifact Creature — Construct",
                 "oracle_text": "Original text.", "set": "ARN", "collector_number": "1"}
        other = {**first, "oracle_id": "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb"}
        source = "".join(json.dumps(row) + "\n" for row in (first, other)).encode()
        refreshed = {**first, "type_line": "Artifact Creature — Dragon Construct", "oracle_text": "Current text."}
        result = supported_cards.apply_oracle_refresh(source, {ORACLE_ID: refreshed})
        self.assertEqual([json.loads(line) for line in result.splitlines()], [refreshed, other])
        with self.assertRaisesRegex(ValueError, "changes source identity or metadata"):
            supported_cards.apply_oracle_refresh(source, {ORACLE_ID: {**refreshed, "set": "ATQ"}})
        with self.assertRaisesRegex(ValueError, "names unverified identities"):
            supported_cards.apply_oracle_refresh(source, {"unknown": refreshed})

    def test_duplicate_membership_emits_one_semantically_matching_definition(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.write_set(root, "ARN", "1", IMPORT_ARN, SEMANTIC)
            self.write_set(root, "ATQ", "80a", IMPORT_ATQ, SEMANTIC)

            source, evidence = supported_cards.assemble_publication(
                ["ARN", "ATQ"], root=root
            )

            rows = [json.loads(line) for line in source.decode().splitlines()]
            self.assertEqual(len(rows), 1)
            self.assertEqual(rows[0]["set"], "ARN")
            self.assertIn(f"|-|-|import|{IMPORT_ARN}", evidence.decode())
            self.assertIn(f"|0|0|resolve|{SEMANTIC}", evidence.decode())

    def test_reprint_keeps_the_printing_from_its_earliest_release(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.write_set(root, "5ED", "345", IMPORT_ATQ, SEMANTIC, "1997-03-24")
            self.write_set(root, "ARN", "55", IMPORT_ARN, SEMANTIC, "1993-12-17")

            source, evidence = supported_cards.assemble_publication(
                ["5ED", "ARN"], root=root
            )

            rows = [json.loads(line) for line in source.decode().splitlines()]
            self.assertEqual([row["set"] for row in rows], ["ARN"])
            self.assertIn(f"|-|-|import|{IMPORT_ARN}", evidence.decode())

    def test_the_membership_is_written_before_any_set_has_evidence(self) -> None:
        """A newly verified reprint has no set evidence until its set's playtest source lists it, and that
        source selects by the membership: the membership must not wait for the evidence (2026-09-23)."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.write_set(root, "5ED", "345", IMPORT_ATQ, SEMANTIC, "1997-03-24")
            self.write_set(root, "ARN", "55", IMPORT_ARN, SEMANTIC, "1993-12-17")
            source, _ = supported_cards.assemble_publication(["5ED", "ARN"], root=root)
            self.assertEqual(supported_cards.assemble_sources(["5ED", "ARN"], root=root), source)
            card_set.set_context("5ED", root).evidence_aggregate.write_text(card_evidence.HEADER + "\n")
            with self.assertRaisesRegex(ValueError, "no aggregate evidence"):
                supported_cards.assemble_publication(["5ED", "ARN"], root=root)
            self.assertEqual(supported_cards.assemble_sources(["5ED", "ARN"], root=root), source)
            written = root / "fixtures/cards/supported-playtest.jsonl"
            self.assertTrue(supported_cards.write_membership(written, ["5ED", "ARN"], root=root))
            self.assertEqual(written.read_bytes(), source)
            self.assertFalse(supported_cards.write_membership(written, ["5ED", "ARN"], root=root))
            # The set's playtest source now selects the card, so its set evidence can be generated.
            context = card_set.set_context("5ED", root)
            _, records = card_set.load_support(context)
            self.assertIn(ORACLE_ID, card_set.playtest_source(context, records, written).decode())

    def test_membership_can_precede_candidate_regeneration(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.write_set(root, "ARN", "1", IMPORT_ARN, SEMANTIC)
            context = card_set.set_context("ARN", root)
            context.candidates.write_text("", encoding="utf-8")

            rows = [json.loads(line) for line in supported_cards.assemble_sources(["ARN"], root=root).splitlines()]
            self.assertEqual(rows, [{"name": "Shared", "oracle_id": ORACLE_ID}])
            with self.assertRaisesRegex(ValueError, "no matching candidate"):
                supported_cards.assemble_publication(["ARN"], root=root)

    def test_duplicate_membership_rejects_different_semantics(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.write_set(root, "ARN", "1", IMPORT_ARN, SEMANTIC)
            self.write_set(root, "ATQ", "80a", IMPORT_ATQ, "4" * 64)

            with self.assertRaisesRegex(ValueError, "semantic evidence.*differs"):
                supported_cards.assemble_publication(["ARN", "ATQ"], root=root)

    def test_seed_lists_newly_verified_compiled_cards_before_the_packs_are_built(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.write_set(root, "10E", "1", "a" * 64, "b" * 64, released_at="2007-07-13")
            self.write_set(root, "VIS", "2", "a" * 64, "b" * 64, released_at="1997-02-03")
            source = root / "fixtures/cards/supported-playtest.jsonl"
            source.parent.mkdir(parents=True, exist_ok=True)
            other = json.dumps({"name": "Older", "oracle_id": "0" * 8 + "-0000-4000-8000-" + "0" * 12})
            source.write_text(other + "\n", encoding="utf-8")
            # A verified card whose candidate is missing is not seeded; assemble names it.
            pending = card_set.set_context("VIS", root)
            pending.candidates.write_text("", encoding="utf-8")
            added = supported_cards.seed_verified(["10E", "VIS"], source, root=root)
            self.assertEqual(added, [("10E", ORACLE_ID, "Shared")])
            lines = source.read_text(encoding="utf-8").splitlines()
            self.assertEqual([json.loads(line)["oracle_id"] for line in lines], sorted([json.loads(other)["oracle_id"], ORACLE_ID]))
            self.assertEqual(json.loads(lines[-1] if ORACLE_ID > "0" else lines[0]), {"name": "Shared", "oracle_id": ORACLE_ID, "set": "10E"})
            self.assertEqual(supported_cards.seed_verified(["10E", "VIS"], source, root=root), [])
            # A pending card stays out (verification is inherited across sets, so every printing is pending).
            for code in ("10E", "VIS"):
                shard = card_support.shard_path(ORACLE_ID, card_set.set_context(code, root).cards)
                record = json.loads(shard.read_text())
                record["verification_status"] = "pending"
                shard.write_text(json.dumps(record))
            source.write_text(other + "\n", encoding="utf-8")
            self.assertEqual(supported_cards.seed_verified(["10E"], source, root=root), [])

    @staticmethod
    def write_set(
        root: Path,
        set_code: str,
        collector: str,
        import_digest: str,
        semantic_digest: str,
        released_at: str = "1993-01-01",
    ) -> None:
        context = card_set.set_context(set_code, root)
        collection = {
            "schema": 2,
            "coverage_version": 1,
            "set_code": set_code,
            "set_name": set_code,
            "released_at": released_at,
            "rules_release": "mcr-test",
            "oracle_release": "oracle-test",
            "oracle_sha256": "0" * 64,
            "source": "test",
            "source_retrieved_on": "2026-01-01",
            "set_api_uri": "https://example.invalid/set",
            "membership_uri": "https://example.invalid/cards",
            "baseline_audited_on": "2026-01-01",
            "membership_source_sha256": "5" * 64,
            "printing_count": 1,
            "oracle_card_count": 1,
        }
        record = {
            "schema": 2,
            "name": "Shared",
            "oracle_id": ORACLE_ID,
            "collector_numbers": [collector],
            "import_status": "compiled",
            "verification_status": "verified",
            "foundation_cases": [],
            "set_cases": [],
        }
        context.collection.parent.mkdir(parents=True, exist_ok=True)
        context.collection.write_text(json.dumps(collection), encoding="utf-8")
        support = card_support.shard_path(ORACLE_ID, context.cards)
        support.parent.mkdir(parents=True, exist_ok=True)
        support.write_text(json.dumps(record), encoding="utf-8")
        context.candidates.parent.mkdir(parents=True, exist_ok=True)
        context.audit.write_text(json.dumps({"cards": []}), encoding="utf-8")
        context.candidates.write_text(
            json.dumps({"name": "Shared", "oracle_id": ORACLE_ID, "set": set_code})
            + "\n",
            encoding="utf-8",
        )
        context.evidence_aggregate.parent.mkdir(parents=True, exist_ok=True)
        context.evidence_aggregate.write_text(
            card_evidence.HEADER + "\n" +
            f"{ORACLE_ID}|-|-|import|{import_digest}\n"
            f"{ORACLE_ID}|0|0|resolve|{semantic_digest}\n",
            encoding="utf-8",
        )


if __name__ == "__main__":
    unittest.main()
