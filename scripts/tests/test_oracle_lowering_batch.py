"""Combined Oracle lowering batches retain shared and printing-specific evidence."""

import gzip
import json
from pathlib import Path
import tempfile
import unittest

import oracle_lowering_batch as batch


class OracleLoweringBatch(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)

    def case(self, name, text):
        path = batch.CASES / "foundation" / (name + ".mtg")
        (self.root / path).parent.mkdir(parents=True, exist_ok=True)
        (self.root / path).write_text(f'id = "foundation.{name}";\n{text}')
        return path

    def test_combines_identity_face_edited_and_related_cases(self):
        oid = "11223344-5555-6666-7777-888899990000"
        self.case("face", 'card "Back" as $subject;')
        self.case("uuid", f'card "oracle:{oid}" as $subject;')
        self.case("sibling", 'card "Longer Back" as $subject;')
        edited = self.case("new", "")
        self.case("counter-choice", "")
        selected, covered = batch.select(
            self.root, {oid: "Front // Back", "other": "Unrelated"}, {edited}, ["counter-"])
        self.assertEqual(selected, {"foundation.face", "foundation.uuid", "foundation.new",
                                    "foundation.counter-choice"})
        self.assertEqual(covered, {oid})

    def test_instances_and_shared_cases_cover_every_printing_once(self):
        oid = "11223344-5555-6666-7777-888899990000"
        for code in ("A", "B"):
            directory = self.root / "fixtures/card-support" / code / "cards/11"
            directory.mkdir(parents=True)
            (directory / (oid + ".json")).write_text(json.dumps({
                "oracle_id": oid, "foundation_cases": ["foundation.shared"],
                "set_cases": [f"set.{code}.direct"],
                "instances": [{"case_id": f"set.{code}.generated"}],
            }))
        selected, covered = batch.select(self.root, {oid: "Card"}, set(), [])
        self.assertEqual(selected, {"foundation.shared", "set.A.direct", "set.A.generated",
                                    "set.B.direct", "set.B.generated"})
        self.assertEqual(covered, {oid})

    def test_focused_runner_requires_a_direct_fixture_for_every_case(self):
        first = self.case("first", "")
        second = self.case("second", "")
        authored = {}
        cases, _ = batch.select(self.root, {}, {second}, [], authored=authored)
        cases.add("foundation.first")
        self.assertEqual(batch.foundation_packet(cases, authored)["cases"], [
            ["foundation.first", str(first)], ["foundation.second", str(second)]])
        self.assertIsNone(batch.foundation_packet(cases | {"foundation.missing"}, authored))
        self.assertIsNone(batch.foundation_packet(cases | {"set.A.generated"}, authored))
        authored["set.A.direct"] = batch.CASES / "sets/A/card.mtg"
        self.assertIsNone(batch.foundation_packet(cases | {"set.A.direct"}, authored))

    def test_focused_runner_rejects_ambiguous_case_ids(self):
        first = self.case("first", "")
        second = self.case("second", "")
        (self.root / second).write_text((self.root / first).read_text())
        with self.assertRaisesRegex(ValueError, "duplicate case ID"):
            batch.select(self.root, {}, {second}, [], authored={})

    def test_prior_witnesses_follow_selection_without_expanding_changed_cards(self):
        oid = "11223344-5555-6666-7777-888899990000"
        self.case("current", 'card "Current"; card "Back";')
        self.case("prior", f'card "oracle:{oid}";')
        self.case("unused", 'card "Back"; card "Other";')
        review = self.root / "card-review.tsv"
        review.write_text("oracle_id\tname\nold\tFront // Back\nunused\tOther\n"
                          f"{oid}\tEarlier\nnew\tCurrent\n")
        authored = {}
        cases, covered = batch.select(self.root, {"new": "Current"}, set(), [], authored=authored)
        self.assertEqual(cases, {"foundation.current"})
        self.assertEqual(covered, {"new"})
        cases.update({"foundation.prior", "set.A.generated"})
        self.assertEqual(batch.witnesses(self.root, cases, authored, review), {"old", oid, "new"})

    def test_witnesses_are_deduplicated_and_never_added_to_verified_sources(self):
        base, full, temp = (self.root / name for name in ("base", "full", "temp"))
        def row(oid):
            return json.dumps({"oracle_id": oid}) + "\n"
        base.write_text(row("existing"))
        full.write_text(row("existing") + row("extra") + row("unused"))
        batch.batch_source(base, full, {"existing", "extra"}, temp)
        self.assertEqual(temp.read_text(), row("existing") + row("extra"))
        self.assertEqual(base.read_text(), row("existing"))
        with self.assertRaisesRegex(ValueError, "missing witnesses"):
            batch.batch_source(base, full, {"unknown"}, temp)

    def test_only_a_card_that_can_specialize_brings_its_versions(self):
        with tempfile.TemporaryDirectory() as directory:
            sources = Path(directory) / "sources.jsonl"
            names = ("base", "white", "blue")
            parts = [{"component": "combo_piece", "name": name} for name in names]
            sources.write_text("".join(json.dumps({
                "oracle_id": f"id-{name}", "name": name, "all_parts": parts,
                "keywords": ["Specialize"] if name == "base" else []}) + "\n" for name in names))
            self.assertEqual(batch.specialize_families(sources, {"id-base"}),
                             {"id-base", "id-white", "id-blue"})
            self.assertEqual(batch.specialize_families(sources, {"id-white"}), set())

    def test_attractions_take_the_lit_numbers_of_every_printing(self):
        with tempfile.TemporaryDirectory() as directory:
            printings = Path(directory) / "printings.jsonl.gz"
            with gzip.open(printings, "wt") as rows:
                for lights in ([6, 2], [2, 6], [3, 6]):
                    print(json.dumps({"oracle_id": "swinger", "attraction_lights": lights}), file=rows)
                print(json.dumps({"oracle_id": "other", "attraction_lights": [4, 6]}), file=rows)
            attraction = json.dumps({"oracle_id": "swinger", "type_line": "Artifact \u2014 Attraction"})
            plain = '{"oracle_id": "bear",  "type_line": "Creature", "oracle_text": "Open an Attraction."}'
            lines = batch.with_light_sets([plain, attraction], printings)
            self.assertEqual(lines[0], plain)
            self.assertEqual(json.loads(lines[1])["attraction_light_sets"], [[2, 6], [3, 6]])
            self.assertEqual(batch.with_light_sets([plain], Path("missing")), [plain])

    def test_direct_pack_resolves_the_meld_result_from_physical_fronts(self):
        base, full, temp = (self.root / name for name in ("verified", "all", "replay"))
        fixture = self.case("meld", 'card "Front"; card "Partner";')
        cards = [{"oracle_id": "a", "name": "Front", "layout": "meld", "all_parts": [
            {"component": "meld_part", "name": "Partner"},
            {"component": "meld_result", "name": "Result"},
            {"component": "combo_piece", "name": "Checklist"},
        ]}, {"oracle_id": "b", "name": "Partner"}, {"oracle_id": "c", "name": "Result"},
            {"oracle_id": "d", "name": "Checklist"}]
        base.write_text("".join(json.dumps(row) + "\n" for row in cards))
        full.write_text(base.read_text())
        batch.batch_source(base, full, set(), temp, direct_cases=[self.root / fixture])
        self.assertEqual(list(map(json.loads, temp.read_text().splitlines())), cards[:3])

    def test_direct_pack_keeps_mana_sources_faces_and_pending_witnesses(self):
        base, full, temp = (self.root / name for name in ("verified", "all", "replay"))
        oid = "11223344-5555-6666-7777-888899990000"
        fixture = self.case("direct", f'card "Back"; card oracle "{oid}"; card "Extra";')
        cards = [("other", "Unused"), ("face", "Front // Back"), (oid, "By ID")]
        cards.extend((land.lower(), land) for land in ("Plains", "Island", "Swamp", "Mountain", "Forest"))
        lines = [json.dumps({"oracle_id": key, "name": name}) + "\n" for key, name in cards]
        extra = '{"oracle_id":"new","name":"Extra"}\n'
        base.write_text("".join(lines))
        full.write_text("".join(lines) + extra)
        batch.batch_source(base, full, {"face", "new"}, temp, direct_cases=[self.root / fixture])
        self.assertEqual(temp.read_text(), "".join(lines[1:]) + extra)
        self.assertEqual(base.read_text(), "".join(lines))
