from __future__ import annotations

import contextlib
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib
import unittest
from unittest import mock

from scripts import card_derived, card_set, card_support


ORACLE_A = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"
ORACLE_B = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb"


class CardSetTests(unittest.TestCase):
    def test_verification_index_follows_record_changes(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            arn = card_set.set_context("ARN", root)
            atq = card_set.set_context("ATQ", root)

            def write(context, oracle_id: str, status: str) -> Path:
                path = card_support.shard_path(oracle_id, context.cards)
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(json.dumps({
                    "oracle_id": oracle_id, "verification_status": status,
                    "foundation_cases": [], "set_cases": [f"set.{context.set_code}.case"],
                }) + "\n", encoding="utf-8")
                return path

            write(arn, ORACLE_A, "pending")
            self.assertEqual(
                ["pending"],
                [r["verification_status"] for r in card_set.verification_records(atq)[ORACLE_A]],
            )

            write(arn, ORACLE_A, "verified")
            write(atq, ORACLE_A, "partial")
            write(atq, ORACLE_B, "pending")
            index = card_set.verification_records(arn)

            self.assertEqual(
                ["verified", "partial"],
                [record["verification_status"] for record in index[ORACLE_A]],
            )
            self.assertEqual(["set.ATQ.case"], index[ORACLE_B][0]["set_cases"])
            self.assertEqual(
                "verified",
                card_set.verification_facts(index[ORACLE_A])["verification_status"],
            )

    def test_bulk_operations_read_support_once_and_refresh_rewritten_sets(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            arn = card_set.set_context("ARN", root)
            atq = card_set.set_context("ATQ", root)

            def write(context, status: str) -> None:
                path = card_support.shard_path(ORACLE_A, context.cards)
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(json.dumps({
                    "oracle_id": ORACLE_A, "verification_status": status,
                }) + "\n", encoding="utf-8")

            def statuses() -> list[str]:
                return [
                    record["verification_status"]
                    for record in card_set.verification_records(atq)[ORACLE_A]
                ]

            write(arn, "pending")
            write(atq, "pending")
            with card_set.shared_support_records():
                self.assertEqual(["pending", "pending"], statuses())
                self.assertIs(
                    card_set.verification_records(arn), card_set.verification_records(atq)
                )
                write(arn, "verified")
                with mock.patch.object(Path, "read_text", side_effect=AssertionError):
                    self.assertEqual(["pending", "pending"], statuses())
                card_set._support_written(arn)
                self.assertEqual(["verified", "pending"], statuses())
            write(atq, "partial")
            self.assertEqual(["verified", "partial"], statuses())

    def test_derived_output_is_stable_and_worktree_local(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            first = root / "first"
            second = root / "second"
            shared = root / "shared-target"
            first.mkdir()
            second.mkdir()
            shared.mkdir()
            (first / "target").symlink_to(shared, target_is_directory=True)
            (second / "target").symlink_to(shared, target_is_directory=True)
            self.assertEqual(card_derived.output_root(first), card_derived.output_root(first))
            self.assertNotEqual(
                card_derived.output_root(first).resolve(),
                card_derived.output_root(second).resolve(),
            )
            self.assertEqual(card_derived.output_root(first).parent.name, "card-derived")

    def test_import_preserves_membership_and_collector_identifiers(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            context = card_set.set_context("ARN", root)
            snapshot, manifest = self.write_snapshot(
                root,
                [
                    self.member(ORACLE_A, "Alternate", "2†"),
                    self.member(ORACLE_A, "Alternate", "2"),
                    self.member(ORACLE_B, "Artifact", "80a"),
                    {**self.member(ORACLE_B, "Artifact", "80b"), "lang": "de"},
                ],
            )

            card_set.import_membership(context, snapshot, manifest)

            collection = card_support.load_collection(context.collection, "ARN")
            records = card_support.load_records(root=context.cards)
            self.assertEqual(collection["schema"], 2)
            self.assertEqual(collection["printing_count"], 3)
            self.assertEqual(collection["oracle_card_count"], 2)
            self.assertEqual(records[0]["collector_numbers"], ["2", "2†"])
            self.assertEqual(records[1]["collector_numbers"], ["80a"])
            provenance = card_set.load_original_set_provenance(context, records)
            inventory = json.loads(
                card_support.source_inventory_with_provenance_bytes(
                    collection, records, provenance
                )
            )
            self.assertEqual(inventory["schema_version"], 3)
            self.assertEqual(inventory["printing_count"], 3)
            self.assertEqual(inventory["cards"][0]["original_set_codes"], ["ARN"])

    def test_an_attraction_gets_the_lights_of_all_its_printings(self) -> None:
        def printing(number: int, set_code: str, oracle_id: str, **facts) -> str:
            return json.dumps({
                "set": set_code, "lang": "en", "oracle_id": oracle_id, "name": "Ride",
                "collector_number": str(number), "released_at": "2022-10-07",
                "games": ["paper"], "layout": "normal", "type_line": "Artifact",
                "legalities": {"legacy": "legal"}, **facts,
            })

        ride = "11111111-1111-4111-8111-111111111111"
        other = "22222222-2222-4222-8222-222222222222"
        rows = card_set.snapshot_rows([
            printing(1, "unf", ride, attraction_lights=[6, 2]),
            printing(2, "unf", ride, attraction_lights=[2, 6]),
            printing(3, "sld", ride, attraction_lights=[3, 6]),
            printing(4, "unf", other),
        ])
        members = card_set.select_members(rows, ["UNF"], "2026-01-01")[0]["UNF"]
        lit = [member.get("attraction_light_sets") for member in members]
        self.assertEqual(lit, [[[2, 6], [3, 6]], [[2, 6], [3, 6]], None])
        record = card_set.support_record(members[:2], {})
        self.assertEqual(record["attraction_light_sets"], [[2, 6], [3, 6]])
        self.assertNotIn("attraction_light_sets", card_set.support_record(members[2:], {}))

    def test_original_set_provenance_uses_first_paper_printing(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            context = card_set.set_context("ARN", root)
            arn_reprint = {
                **self.member(ORACLE_A, "Mountain", "92"),
                "reprint": True,
            }
            lea_original = {
                **self.member(ORACLE_A, "Mountain", "292", set_code="lea"),
                "set_name": "Limited Edition Alpha",
            }
            digital_original = {
                **self.member(ORACLE_A, "Mountain", "1", set_code="ydmu"),
                "games": ["arena"],
            }
            snapshot, manifest = self.write_snapshot(
                root, [arn_reprint, lea_original, digital_original]
            )

            card_set.import_membership(context, snapshot, manifest)

            records = card_support.load_records(root=context.cards)
            self.assertEqual(
                card_set.load_original_set_provenance(context, records),
                {ORACLE_A: ["LEA"]},
            )

    def test_provenance_can_refresh_without_rewriting_legacy_support(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            context = card_set.set_context("2ED", root)
            context.collection.parent.mkdir(parents=True)
            collection = {
                "schema": 1,
                "coverage_version": 1,
                "set_code": "2ED",
                "set_name": "Unlimited Edition",
                "released_at": "1993-12-01",
                "rules_release": "mcr-test",
                "oracle_release": "oracle-test",
                "oracle_sha256": "0" * 64,
                "source": "Scryfall",
                "source_retrieved_on": "2026-08-27",
                "set_api_uri": "https://api.scryfall.com/sets/2ed",
                "membership_uri": "https://api.scryfall.com/cards/search?q=e:2ed",
                "baseline_audited_on": "2026-08-27",
            }
            context.collection.write_text(json.dumps(collection), encoding="utf-8")
            record = {
                "schema": 1,
                "name": "Legacy",
                "oracle_id": ORACLE_A,
                "collector_numbers": [1],
                "import_status": "compiled",
                "verification_status": "verified",
                "foundation_cases": [],
                "set_cases": [],
            }
            path = card_support.shard_path(ORACLE_A, context.cards)
            path.parent.mkdir(parents=True)
            path.write_text(json.dumps(record), encoding="utf-8")
            snapshot, manifest = self.write_snapshot(
                root / "snapshot",
                [self.member(ORACLE_A, "Legacy", "1", set_code="2ed")],
            )

            card_set.refresh_original_set_provenance(context, snapshot, manifest)

            self.assertEqual(json.loads(context.collection.read_text()), collection)
            self.assertEqual(json.loads(path.read_text()), record)
            self.assertEqual(
                card_set.load_original_set_provenance(context, [record]),
                {ORACLE_A: ["2ED"]},
            )

    def test_same_oracle_identity_can_belong_to_several_sets(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            arn = card_set.set_context("ARN", root)
            atq = card_set.set_context("ATQ", root)
            arn_snapshot, arn_manifest = self.write_snapshot(
                root / "arn",
                [self.member(ORACLE_A, "Shared", "1")],
            )
            atq_snapshot, atq_manifest = self.write_snapshot(
                root / "atq",
                [self.member(ORACLE_A, "Shared", "80a", set_code="atq")],
            )

            card_set.import_membership(arn, arn_snapshot, arn_manifest)
            card_set.import_membership(atq, atq_snapshot, atq_manifest)

            arn_records = card_support.load_records(root=arn.cards)
            atq_records = card_support.load_records(root=atq.cards)
            self.assertEqual(arn_records[0]["oracle_id"], atq_records[0]["oracle_id"])
            self.assertNotEqual(arn_records[0]["collector_numbers"], atq_records[0]["collector_numbers"])

    def test_starter_deck_collectors_with_letter_prefixes_import(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            context = card_set.set_context("8ED", root)
            snapshot, manifest = self.write_snapshot(root, [
                self.member(ORACLE_A, "Silverback Ape", "S7", set_code="8ed"),
                self.member(ORACLE_A, "Silverback Ape", "280", set_code="8ed"),
                self.member(ORACLE_B, "Giant Octopus", "S3", set_code="8ed"),
            ])

            card_set.import_membership(context, snapshot, manifest)

            records = card_support.load_records(root=context.cards)
            self.assertEqual(
                [record["collector_numbers"] for record in records],
                [["280", "S7"], ["S3"]],
            )

    def test_digital_rebalanced_printings_stay_out_of_paper_membership(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            context = card_set.set_context("ARN", root)
            rebalanced = {
                **self.member(ORACLE_B, "A-Alternate", "A-2"),
                "games": ["arena"],
                "digital": True,
            }
            snapshot, manifest = self.write_snapshot(
                root, [self.member(ORACLE_A, "Alternate", "2"), rebalanced]
            )

            card_set.import_membership(context, snapshot, manifest)

            records = card_support.load_records(root=context.cards)
            self.assertEqual([record["oracle_id"] for record in records], [ORACLE_A])

    def test_membership_keeps_only_released_playable_printings(self) -> None:
        excluded = {
            "token": {"layout": "token"},
            "art card": {"layout": "art_series"},
            "sticker sheet": {"type_line": "Stickers"},
            "acorn card": {"legalities": {"vintage": "not_legal"}},
            "preview": {"released_at": "2026-09-01"},
            "foreign": {"lang": "ja"},
        }
        for label, overrides in excluded.items():
            with self.subTest(label), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                context = card_set.set_context("ARN", root)
                snapshot, manifest = self.write_snapshot(root, [
                    self.member(ORACLE_A, "Kept", "1"),
                    {**self.member(ORACLE_B, "Excluded", "2"), **overrides},
                ])

                card_set.import_membership(context, snapshot, manifest)

                collection = card_support.load_collection(context.collection, "ARN")
                records = card_support.load_records(root=context.cards)
                self.assertEqual([record["name"] for record in records], ["Kept"])
                self.assertEqual(collection["printing_count"], 1)

    def test_reversible_printing_joins_its_face_oracle_identity(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            context = card_set.set_context("TDM", root)
            snapshot, manifest = self.write_snapshot(root, [
                self.member(ORACLE_A, "Regent // Territory", "150", set_code="tdm"),
                self.reversible(ORACLE_A, ["Regent", "Territory"], "381"),
                self.reversible(ORACLE_B, ["Hellkite", "Hellkite"], "380"),
            ])

            card_set.import_membership(context, snapshot, manifest)

            records = card_support.load_records(root=context.cards)
            self.assertEqual(
                [(record["name"], record["collector_numbers"]) for record in records],
                [("Regent // Territory", ["150", "381"]), ("Hellkite", ["380"])],
            )

    def test_rows_without_one_oracle_identity_still_fail(self) -> None:
        split_faces = self.reversible(ORACLE_A, ["Regent", "Other"], "381")
        split_faces["card_faces"][1]["oracle_id"] = ORACLE_B
        missing = self.member(ORACLE_A, "Missing", "2", set_code="tdm")
        del missing["oracle_id"]
        for label, row in [("split faces", split_faces), ("no identity", missing)]:
            with self.subTest(label), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                snapshot, manifest = self.write_snapshot(root, [
                    self.member(ORACLE_A, "Regent", "1", set_code="tdm"), row,
                ])
                with self.assertRaisesRegex(ValueError, "row 2 has no Oracle ID"):
                    card_set.import_membership(
                        card_set.set_context("TDM", root), snapshot, manifest
                    )

    def test_printings_released_on_other_days_share_set_identity(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            context = card_set.set_context("ONE", root)
            rows = [
                {**self.member(ORACLE_A, "Early", "416", set_code="one"),
                 "released_at": "2023-02-03"},
                {**self.member(ORACLE_A, "Early", "1", set_code="one"),
                 "released_at": "2023-02-10"},
                {**self.member(ORACLE_B, "Later", "2", set_code="one"),
                 "released_at": "2023-02-10"},
            ]
            snapshot, manifest = self.write_snapshot(root, rows)

            card_set.import_membership(context, snapshot, manifest)

            collection = card_support.load_collection(context.collection, "ONE")
            self.assertEqual(collection["released_at"], "2023-02-10")
            for field in ["set_name", "set_uri", "released_at"]:
                with self.subTest(field), tempfile.TemporaryDirectory() as damaged:
                    changed = [dict(row) for row in rows]
                    changed[1][field] = "" if field == "released_at" else "Other"
                    snapshot, manifest = self.write_snapshot(Path(damaged), changed)
                    with self.assertRaisesRegex(ValueError, "inconsistent set metadata"):
                        card_set.import_membership(
                            card_set.set_context("ONE", Path(damaged)), snapshot, manifest
                        )

    def test_digital_original_falls_back_to_first_paper_printing(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            context = card_set.set_context("MB2", root)
            snapshot, manifest = self.write_snapshot(root, [
                {**self.member(ORACLE_A, "Pup", "1", set_code="ymid"),
                 "games": ["arena"], "released_at": "2021-12-09"},
                {**self.member(ORACLE_A, "Pup", "7", set_code="mb2"),
                 "reprint": True, "released_at": "2024-08-02"},
                {**self.member(ORACLE_A, "Pup", "9", set_code="j26"),
                 "reprint": True, "released_at": "2025-01-01"},
            ])

            card_set.import_membership(context, snapshot, manifest)

            records = card_support.load_records(root=context.cards)
            self.assertEqual(
                card_set.load_original_set_provenance(context, records),
                {ORACLE_A: ["MB2"]},
            )

    def test_sets_registered_as_equivalent_are_never_imported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            registry = root / card_set.SETS_COVERAGE
            registry.parent.mkdir(parents=True)
            registry.write_text(
                'coverage_version = 1\n\n[[sets]]\ncode = "ARN"\ndisposition = "suite"\n\n'
                '[[sets]]\ncode = "ATQ"\ndisposition = "equivalent_to"\n'
                'equivalent_to = "ARN"\n'
            )
            snapshot, manifest = self.write_snapshot(root / "data", [
                self.member(ORACLE_A, "First", "1"),
                self.member(ORACLE_B, "Second", "2", set_code="atq"),
            ])
            contexts = [card_set.set_context(code, root) for code in ["ARN", "ATQ"]]
            with self.assertRaisesRegex(ValueError, "ATQ is registered as equivalent to ARN"):
                card_set.import_memberships(contexts, snapshot, manifest)
            self.assertFalse((root / "fixtures").exists())
            card_set.import_memberships(contexts[:1], snapshot, manifest)
            self.assertEqual(
                card_set.registered_sets(registry), {"ARN": None, "ATQ": "ARN"}
            )

    def test_reprint_inherits_one_oracle_verification_record(self) -> None:
        inherited = {
            "verification_status": "verified",
            "foundation_cases": ["foundation.shared"],
            "set_cases": ["set.2ED.shared"],
        }
        record = card_set.support_record(
            [self.member(ORACLE_A, "Shared", "1")],
            {},
            [inherited],
        )
        self.assertEqual(record["verification_status"], "verified")
        self.assertEqual(record["foundation_cases"], ["foundation.shared"])
        self.assertEqual(record["set_cases"], ["set.2ED.shared"])

    def test_uncompiled_reprint_keeps_shared_evidence_without_claiming_verification(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = card_set.set_context("2X2", root)
            reprint = card_set.set_context("DTK", root)
            source_path = card_support.shard_path(ORACLE_A, source.cards)
            source_path.parent.mkdir(parents=True)
            source_path.write_text(json.dumps({
                "oracle_id": ORACLE_A,
                "import_status": "compiled",
                "verification_status": "verified",
                "foundation_cases": ["foundation.shared"],
                "set_cases": ["set.2X2.shared"],
            }) + "\n", encoding="utf-8")
            record = {
                "oracle_id": ORACLE_A,
                "import_status": "unsupported",
                "verification_status": "pending",
                "foundation_cases": [],
                "set_cases": [],
            }

            inherited = card_set.inherit_verification(reprint, [record])[0]
            self.assertEqual(inherited["import_status"], "unsupported")
            self.assertEqual(inherited["verification_status"], "pending")
            self.assertEqual(inherited["foundation_cases"], ["foundation.shared"])
            self.assertEqual(inherited["set_cases"], ["set.2X2.shared"])
            self.assertEqual(record["verification_status"], "pending")

            compiled = card_set.inherit_verification(
                reprint, [{**record, "import_status": "compiled"}]
            )[0]
            self.assertEqual(compiled["verification_status"], "verified")

    def test_set_playtest_view_uses_supported_oracle_membership(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            context = card_set.set_context("ARN", root)
            context.candidates.parent.mkdir(parents=True)
            context.candidates.write_text(
                json.dumps({"oracle_id": ORACLE_A, "name": "Shared", "set": "ARN"}) + "\n"
                + json.dumps({"oracle_id": ORACLE_B, "name": "Other", "set": "ARN"}) + "\n"
            )
            context.audit.write_text(json.dumps({"cards": []}))
            supported = root / "supported.jsonl"
            supported.write_text(json.dumps({"oracle_id": ORACLE_A, "name": "Shared"}) + "\n")
            records = [
                {"oracle_id": ORACLE_A, "name": "Shared", "import_status": "compiled"},
                {"oracle_id": ORACLE_B, "name": "Other", "import_status": "compiled"},
            ]
            rows = [json.loads(line) for line in card_set.playtest_source(
                context, records, supported
            ).decode().splitlines()]
            self.assertEqual([row["oracle_id"] for row in rows], [ORACLE_A])

    def test_set_playtest_view_holds_the_cards_that_its_cards_name(self) -> None:
        """A set can print a card that names a card of another set (rule 111.11)."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            context = card_set.set_context("ARN", root)
            context.candidates.parent.mkdir(parents=True)
            nest = {"oracle_id": ORACLE_B, "name": "Nest"}
            context.candidates.write_text(json.dumps(nest) + "\n")
            named = [{"oracle_id": ORACLE_A, "name": "Shared"}]
            context.audit.write_text(json.dumps({"cards": [{**nest, "named_cards": named}]}))
            supported = root / "supported.jsonl"
            supported.write_text(json.dumps(nest) + "\n" + json.dumps(named[0]) + "\n")
            records = [{**nest, "import_status": "compiled"}]
            rows = card_set.playtest_source(context, records, supported).decode().splitlines()
            self.assertEqual({json.loads(row)["name"] for row in rows}, {"Nest", "Shared"})
            supported.write_text(json.dumps(nest) + "\n")
            with self.assertRaisesRegex(ValueError, "names Shared, which is not supported"):
                card_set.playtest_source(context, records, supported)

    def test_batch_playtest_matches_single_sets_and_shares_reads(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            supported = root / "fixtures/cards/supported-playtest.jsonl"
            supported.parent.mkdir(parents=True)
            supported.write_text(
                "".join(json.dumps({"oracle_id": value}) + "\n" for value in (ORACLE_A, ORACLE_B))
            )
            records = {}
            for code, oracle_id in (("ARN", ORACLE_A), ("ATQ", ORACLE_B)):
                context = card_set.set_context(code, root)
                context.candidates.parent.mkdir(parents=True)
                context.candidates.write_text(
                    json.dumps({"oracle_id": oracle_id, "name": code, "set": code}) + "\n"
                )
                context.audit.write_text(json.dumps({"cards": []}))
                records[code] = [{"oracle_id": oracle_id, "name": code, "import_status": "compiled"}]

            def run(codes: list[str], directory: str) -> dict[str, bytes]:
                arguments = [value for code in codes for value in ("--set-code", code)]
                outputs = [root / directory / f"{code}.jsonl" for code in codes]
                self.assertEqual(card_set.main(
                    [*arguments, "playtest", *map(str, outputs)]
                ), 0)
                return {path.stem: path.read_bytes() for path in outputs}

            set_context = card_set.set_context
            with (
                mock.patch.object(
                    card_set, "set_context", side_effect=lambda code: set_context(code, root)
                ),
                mock.patch.object(card_set, "load_support", side_effect=lambda context: (
                    {}, records[context.set_code]
                )),
                mock.patch.object(
                    card_set, "shared_support_records", wraps=card_set.shared_support_records
                ) as shared,
                mock.patch.object(
                    card_set, "supported_rows", wraps=card_set.supported_rows
                ) as supported_reads,
            ):
                single = {**run(["ARN"], "single"), **run(["ATQ"], "single")}
                self.assertEqual(supported_reads.call_count, 2)
                shared.reset_mock()
                supported_reads.reset_mock()
                self.assertEqual(run(["ARN", "ATQ"], "batch"), single)
                shared.assert_called_once_with()
                supported_reads.assert_called_once()
            self.assertEqual(json.loads(single["ATQ"])["oracle_id"], ORACLE_B)
            with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
                card_set.main(["--set-code", "ARN", "--set-code", "ATQ", "playtest", "one.jsonl"])

    def test_batch_matches_single_imports_and_reads_snapshot_once(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            snapshot, manifest = self.write_snapshot(root / "data", [
                self.member(ORACLE_A, "Shared", "1"),
                {**self.member(ORACLE_A, "Shared", "80a", set_code="atq"), "reprint": True},
                {**self.member(ORACLE_B, "Reprint", "2", set_code="atq"), "reprint": True},
                {**self.member(ORACLE_A, "Shared", "3"), "lang": "de"},
                {**self.member(ORACLE_B, "Reprint", "1", set_code="dig"), "games": ["arena"]},
                self.member(ORACLE_B, "Reprint", "1", set_code="lea"),
            ])
            for code in ["ARN", "ATQ"]:
                card_set.import_membership(
                    card_set.set_context(code, root / "single"), snapshot, manifest
                )
            contexts = [card_set.set_context(code, root / "batch") for code in ["ARN", "ATQ"]]
            with (
                mock.patch.object(card_set.gzip, "open", wraps=gzip.open) as read,
                mock.patch.object(card_set, "verify_snapshot", wraps=card_set.verify_snapshot) as pin,
            ):
                card_set.import_memberships(contexts, snapshot, manifest)
            read.assert_called_once()
            pin.assert_called_once()
            self.assertEqual(self.files(root / "single"), self.files(root / "batch"))
            self.assertEqual(
                card_set.load_original_set_provenance(
                    contexts[1], card_support.load_records(root=contexts[1].cards)
                ),
                {ORACLE_A: ["ARN"], ORACLE_B: ["LEA"]},
            )
            before = self.files(root / "batch")
            card_set.import_memberships(list(reversed(contexts)), snapshot, manifest, check=True)
            self.assertEqual(before, self.files(root / "batch"))

    def test_batch_checks_drift_in_each_set_without_rewriting_it(self) -> None:
        for damaged in ["ARN", "ATQ"]:
            with self.subTest(set_code=damaged), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                snapshot, manifest = self.write_snapshot(root / "data", [
                    self.member(ORACLE_A, "First", "1"),
                    self.member(ORACLE_B, "Second", "80b", set_code="atq"),
                ])
                contexts = [card_set.set_context(code, root) for code in ["ARN", "ATQ"]]
                card_set.import_memberships(contexts, snapshot, manifest)
                context = next(value for value in contexts if value.set_code == damaged)
                path = next(context.cards.rglob("*.json"))
                record = json.loads(path.read_text())
                record["collector_numbers"] = ["wrong"]
                path.write_text(json.dumps(record))
                before = self.files(root)
                with self.assertRaises(ValueError):
                    card_set.import_memberships(contexts, snapshot, manifest, check=True)
                self.assertEqual(before, self.files(root))

    def test_batch_keeps_provenance_validation_for_each_set(self) -> None:
        for damaged in ["arn", "atq"]:
            for malformed in ["missing", "invalid"]:
                with (
                    self.subTest(set_code=damaged, kind=malformed),
                    tempfile.TemporaryDirectory() as directory,
                ):
                    root = Path(directory)
                    rows = [
                        self.member(ORACLE_A, "First", "1"),
                        self.member(ORACLE_B, "Second", "80b", set_code="atq"),
                    ]
                    bad = next(row for row in rows if row["set"] == damaged)
                    bad["reprint"] = True
                    if malformed == "invalid":
                        rows.append({**bad, "set": "bad-code", "reprint": False})
                    snapshot, manifest = self.write_snapshot(root / "data", rows)
                    contexts = [card_set.set_context(code, root) for code in ["ARN", "ATQ"]]
                    with self.assertRaisesRegex(ValueError, "original printing|invalid original set"):
                        card_set.import_memberships(contexts, snapshot, manifest, check=True)

    def test_batch_verifies_snapshot_pin_before_reading_members(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            snapshot, manifest = self.write_snapshot(root, [self.member(ORACLE_A, "First", "1")])
            snapshot.write_bytes(b"not the pinned snapshot")
            contexts = [card_set.set_context(code, root) for code in ["ARN", "ATQ"]]
            with mock.patch.object(card_set, "memberships_from_snapshot") as read:
                with self.assertRaisesRegex(ValueError, "pinned SHA-256"):
                    card_set.import_memberships(contexts, snapshot, manifest, check=True)
            read.assert_not_called()

    def test_cli_batches_only_membership_and_rejects_duplicate_sets(self) -> None:
        with mock.patch.object(card_set, "import_memberships") as imported:
            self.assertEqual(card_set.main([
                "--set-code", "ARN", "--set-code", "ATQ", "import-membership", "--check"
            ]), 0)
        self.assertEqual([value.set_code for value in imported.call_args.args[0]], ["ARN", "ATQ"])
        self.assertTrue(imported.call_args.kwargs["check"])
        for command, codes in [
            ("check", ["ARN", "ATQ"]), ("import-membership", ["ARN", "arn"])
        ]:
            with self.subTest(command=command), contextlib.redirect_stderr(io.StringIO()):
                with self.assertRaises(SystemExit) as failure:
                    card_set.main(["--set-code", codes[0], "--set-code", codes[1], command])
                self.assertEqual(failure.exception.code, 2)

    def test_batch_shell_rejects_bad_selection_before_running_checks(self) -> None:
        script = Path(card_set.ROOT) / "scripts/update-card-set.sh"
        with tempfile.TemporaryDirectory() as directory:
            environment = dict(
                os.environ,
                VIZIER_ORACLE_GRAMMAR_SOURCE=str(Path(directory) / "missing-source"),
                VIZIER_ORACLE_FACES=str(Path(directory) / "missing-faces"),
            )
            for arguments in [[], ["ARN", "arn"], ["ARN", "not-a-set"]]:
                with self.subTest(arguments=arguments):
                    result = subprocess.run(
                        ["bash", str(script), "--check", *arguments], env=environment,
                        capture_output=True, text=True,
                    )
                    self.assertEqual(result.returncode, 2, result.stderr)
                    self.assertNotIn("unbound variable", result.stderr)

    @staticmethod
    def files(root: Path) -> dict[str, bytes]:
        return {
            str(path.relative_to(root)): path.read_bytes()
            for path in root.rglob("*") if path.is_file()
        }

    def test_audit_sync_updates_import_status_only(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            context = card_set.set_context("ARN", root)
            snapshot, manifest = self.write_snapshot(
                root,
                [
                    self.member(ORACLE_A, "Compiled", "1"),
                    self.member(ORACLE_B, "Blocked", "2"),
                ],
            )
            card_set.import_membership(context, snapshot, manifest)
            audit = root / "audit.json"
            audit.write_text(
                json.dumps(
                    {
                        "cards": [
                            {"oracle_id": ORACLE_A, "status": "parsed"},
                            {"oracle_id": ORACLE_B, "status": "unsupported"},
                        ]
                    }
                ),
                encoding="utf-8",
            )

            card_set.sync_audit(context, audit)

            records = card_support.load_records(root=context.cards)
            self.assertEqual(
                {record["name"]: record["import_status"] for record in records},
                {"Compiled": "compiled", "Blocked": "unsupported"},
            )
            self.assertTrue(
                all(record["verification_status"] == "pending" for record in records)
            )

    def test_generic_renderer_preserves_unlimited_tracker(self) -> None:
        # Tracker documents are historical views. Pin renderer inputs here instead
        # of comparing today's expanded foundation metadata with an older view.
        fixture = """
set_code = "2ED"
membership_sha256 = "fixture-membership"
[[cards]]
collector_numbers = ["1"]
name = "Animate Wall"
import_status = "compiled"
verification_status = "verified"
foundation_cases = ["foundation.effects.enchant_wall", "foundation.combat.wall_attacks"]
rules = ["303.4", "508.1c"]
set_cases = ["set.2ED.animate_wall_attacks"]
[[cards]]
collector_numbers = ["2"]
name = "Unfinished | Card"
import_status = "unsupported"
verification_status = "partial"
[[cards]]
collector_numbers = ["281", "282", "283"]
name = "Island"
import_status = "compiled"
verification_status = "pending"
"""
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory)
            context = card_set.set_context("2ED")
            coverage = output / context.coverage.relative_to(card_set.ROOT)
            coverage.parent.mkdir(parents=True)
            coverage.write_text(fixture, encoding="utf-8")
            with mock.patch.object(card_set.card_derived, "output_root", return_value=output):
                values = card_set.load_coverage(context)
        expected = r"""# Unlimited Card Tracker

Status: active

This generated view covers 302 collector-number entries and 292 Oracle
identities. The five basic lands each have three art variants. Edit the
matching `fixtures/card-support/2ED/cards/<prefix>/<oracle-id>.json` shard,
then run the publication command.

## Summary

- Import: compiled 2, unsupported 1.
- Verification: partial 1, pending 1, verified 1.
- Membership SHA-256: `fixture-membership`.

A card reaches `verified` after its importer path succeeds and its
foundation, numbered-rule, and set cases pass through the production
engine, with complete canonical and effective rules-text rendering.
`partial` records useful evidence that does not meet that gate.

## Cards

| No. | Card | Import | Verification | Foundation | Rules | Set |
|---:|---|---|---|---|---|---|
| 1 | Animate Wall | compiled | verified | `foundation.effects.enchant_wall`, `foundation.combat.wall_attacks` | `303.4`, `508.1c` | `set.2ED.animate_wall_attacks` |
| 2 | Unfinished \| Card | unsupported | partial | - | - | - |
| 281, 282, 283 | Island | compiled | pending | - | - | - |
"""
        self.assertEqual(card_set.render_tracker(values), expected)

    @staticmethod
    def member(
        oracle_id: str,
        name: str,
        collector: str,
        *,
        set_code: str = "arn",
    ) -> dict:
        return {
            "oracle_id": oracle_id,
            "name": name,
            "collector_number": collector,
            "set": set_code,
            "set_name": "Arabian Nights" if set_code == "arn" else "Antiquities",
            "released_at": "1993-12-17" if set_code == "arn" else "1994-03-04",
            "set_uri": f"https://api.scryfall.com/sets/{set_code}",
            "set_search_uri": f"https://api.scryfall.com/cards/search?q=e:{set_code}",
            "lang": "en",
            "games": ["paper"],
            "reprint": False,
            "layout": "normal",
            "legalities": {"vintage": "legal", "standard": "not_legal"},
        }

    @classmethod
    def reversible(cls, oracle_id: str, names: list[str], collector: str) -> dict:
        row = cls.member(oracle_id, " // ".join([*names, names[0]]), collector, set_code="tdm")
        del row["oracle_id"]
        row["layout"] = "reversible_card"
        row["card_faces"] = [
            {"oracle_id": oracle_id, "name": name, "layout": "normal"} for name in names
        ]
        return row

    @staticmethod
    def write_snapshot(root: Path, members: list[dict]) -> tuple[Path, Path]:
        root.mkdir(parents=True, exist_ok=True)
        snapshot = root / "default.jsonl.gz"
        with gzip.open(snapshot, "wt", encoding="utf-8") as stream:
            for member in members:
                stream.write(json.dumps(member) + "\n")
        digest = hashlib.sha256(snapshot.read_bytes()).hexdigest()
        manifest = root / "manifest.json"
        manifest.write_text(
            json.dumps(
                {
                    "entries": {
                        "default_cards": {
                            "sha256": digest,
                            "updated_at": "2026-08-27T21:05:41+00:00",
                        },
                        "oracle_cards": {
                            "sha256": "0" * 64,
                            "updated_at": "2026-08-22T21:02:00+00:00",
                        },
                        "comprehensive_rules": {"effective_date": "2026-08-07"},
                    }
                }
            ),
            encoding="utf-8",
        )
        return snapshot, manifest


if __name__ == "__main__":
    unittest.main()
