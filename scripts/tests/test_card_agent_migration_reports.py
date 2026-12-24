import gzip
import json
from pathlib import Path
import shutil
import tempfile
import unittest

import card_agent_migration_reports as reports
import supported_pack


def write(root: Path, name: str, text: str) -> None:
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def use(oracle_id: str, form: str, text: str, kind: str = "ability") -> dict:
    return {"subject": {"oracle_id": oracle_id, "binding": {"kind": kind, "face_index": 0, "syntax_form": form}},
            "syntax": "mtg.ordinary", "span": {"start": 0, "end": len(text), "text": text}}


class MigrationReportTests(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp(prefix="migration-reports-"))
        self.addCleanup(shutil.rmtree, self.root)
        cards = [{"oracle_id": "a", "name": "Anthem", "keywords": [], "card_faces": []},
                 {"oracle_id": "b", "name": "Bolt", "keywords": [], "card_faces": []}]
        write(self.root, reports.SOURCE, "".join(json.dumps(card) + "\n" for card in cards))
        write(self.root, supported_pack.ARTIFACT_EVIDENCE, json.dumps({"syntax": {"uses": [
            use("a", "static.subject", "Creatures you control get +1/+1."),
            use("a", "static.subject", "White creatures you control get +1/+1."),
            use("b", "spell.damage", "Bolt deals 3 damage to any target."),
            use("b", "frame", "Flying", kind="frame")]}}))

    def test_clause_uses_join_faces_and_skip_nonprimary_bindings(self) -> None:
        context = use("a", "spell.draw", "X can't be greater than the number of snow lands you control.")
        context["subject"]["binding"]["clause_index"] = 1
        path = self.root / supported_pack.ARTIFACT_EVIDENCE
        retained = json.loads(path.read_text())
        retained["syntax"]["uses"].append(context)
        path.write_text(json.dumps(retained))
        uses = reports.clause_uses(self.root)
        self.assertEqual([u["form"] for u in uses], ["static.subject", "static.subject", "spell.damage"])
        self.assertEqual(uses[0]["face_name"], "Anthem")

        retained["syntax"]["uses"] = [context]
        path.write_text(json.dumps(retained))
        self.assertEqual(reports.clause_uses(self.root), [])

    def test_text_forms_classify_subsumed_portable_and_subject_spelling(self) -> None:
        uses = reports.clause_uses(self.root)
        uncompared = reports.text_forms(uses)["forms"]
        self.assertEqual(uncompared["static.subject"]["status"], "spells-subject")
        self.assertEqual(uncompared["spell.damage"]["status"], "neutral")
        same = {"general_form": "static.selected", "identical": True}
        none = {"general_form": None, "identical": False}
        compared = reports.text_forms(uses, [same, same, none])["forms"]
        self.assertEqual(compared["static.subject"]["status"], "subsumed")
        differs = {"general_form": "static.selected", "identical": False}
        portable = reports.text_forms(uses, [same, differs, none])["forms"]["static.subject"]
        self.assertEqual((portable["status"], portable["differs"]), ("portable", ["Anthem"]))

    def test_definitions_find_single_consumer_variants_in_name_families(self) -> None:
        write(self.root, reports.CENSUS, json.dumps({"cards": [
            {"name": "A", "effect_spec": ["ShuffleLibrary"], "action_kind": []},
            {"name": "B", "effect_spec": ["ShuffleLibrary", "MayShuffleLibrary"], "action_kind": []},
            {"name": "C", "effect_spec": ["DrawCards"], "action_kind": []}]}))
        write(self.root, reports.EFFECT_SPEC, "pub enum EffectSpec {\n    ShuffleLibrary,\n"
                                              "    MayShuffleLibrary { optional: bool },\n    DrawCards(u8),\n}\n")
        found = reports.definitions(self.root)
        self.assertEqual(found["single_consumer"]["effect_spec"], {"DrawCards": "C", "MayShuffleLibrary": "B"})
        families = found["families"]["effect_spec"]
        self.assertEqual([v["variant"] for v in families[0]["variants"]], ["MayShuffleLibrary", "ShuffleLibrary"])
        self.assertEqual(families[0]["single_consumer"], ["MayShuffleLibrary"])
        self.assertEqual(families[0]["variants"][0]["signature"], "bool")

    def test_template_units_rank_the_unit_that_completes_cards(self) -> None:
        oracle = [{"oracle_id": "x", "name": "Pump Knight", "layout": "normal", "type_line": "Creature — Knight",
                   "oracle_text": "Flying\nCycling {2}", "keywords": ["Flying", "Cycling"]},
                  {"oracle_id": "y", "name": "Pump Squire", "layout": "normal", "type_line": "Creature — Human",
                   "oracle_text": "Cycling {1}", "keywords": ["Cycling"]},
                  {"oracle_id": "z", "name": "Bird", "layout": "normal", "type_line": "Creature — Bird",
                   "oracle_text": "Flying", "keywords": ["Flying"]}]
        (self.root / reports.ORACLE).parent.mkdir(parents=True, exist_ok=True)
        with gzip.open(self.root / reports.ORACLE, "wt") as target:
            target.write("".join(json.dumps(card) + "\n" for card in oracle))
        for card in oracle:
            write(self.root, f"fixtures/card-support/TST/cards/{card['oracle_id']}/{card['oracle_id']}.json",
                  json.dumps({"oracle_id": card["oracle_id"]}))
        write(self.root, "compliance/cases/sets/TST/pump-knight.mtg", 'tags = ["set:TST", "Pump Knight"];\n')
        write(self.root, "compliance/cases/sets/TST/bird.mtg", 'tags = ["set:TST", "class:generated"];\n')
        flying_only = lambda card: card["oracle_text"].strip() == "Flying"  # noqa: E731
        found = reports.template_units(self.root, flying_only)
        self.assertEqual(found["status"], {"missing-1": 2, "templated": 1})
        unit = found["units"][0]
        self.assertEqual(unit["unit"], "Cycling {M}")
        self.assertEqual((unit["completes_hand_cased"], unit["completes_corpus"], unit["printed_by"]), (1, 2, 2))
        self.assertEqual(unit["exemplar_cases"], ["compliance/cases/sets/TST/pump-knight.mtg"])
        # The migration planner admits from these: each exemplar names its Oracle ID and its record's set.
        self.assertEqual(unit["exemplar_cards"], [{"name": "Pump Knight", "oracle_id": "x", "set": "TST"}])

    def test_a_unit_a_registered_shape_reads_is_a_residual_not_a_unit_to_author(self) -> None:
        """2026-10-16: the two-color mana shape published for lands and artifacts, and the next report still ranked
        "{M}: Add {M} or {M}." through Maraleaf Pixie, a creature printing it; the planner authored it again."""
        pixie = {"oracle_id": "p", "name": "Maraleaf Pixie", "layout": "normal", "type_line": "Creature — Faerie",
                 "oracle_text": "Flying\n{T}: Add {G} or {U}.", "keywords": ["Flying"]}
        (self.root / reports.ORACLE).parent.mkdir(parents=True, exist_ok=True)
        with gzip.open(self.root / reports.ORACLE, "wt") as target:
            target.write(json.dumps(pixie) + "\n")
        write(self.root, "fixtures/card-support/ECL/cards/p/p.json", json.dumps({"oracle_id": "p"}))
        flying_only = lambda card: card["oracle_text"].strip() == "Flying"  # noqa: E731
        shaped = lambda unit, card: "activated-tap-mana-choice" if unit.startswith("{T}: Add") else None  # noqa: E731
        found = reports.template_units(self.root, flying_only, shaped)
        self.assertEqual(found["units"], [])
        self.assertEqual(found["registered_units"], [
            {"unit": "{M}: Add {M} or {M}.", "shape": "activated-tap-mana-choice", "type_lines": ["Creature"],
             "cards": ["Maraleaf Pixie"], "completes_corpus": 1}])

    def test_the_shape_the_two_color_mana_unit_published_reads_a_creature_printing_it(self) -> None:
        import importlib.util
        import registry_fixture
        registry_fixture.install(self, unbuilt=("draw-a-card",))
        spec = importlib.util.spec_from_file_location("migration_reports_cli",
                                                      Path(__file__).resolve().parents[1] / "migration-reports.py")
        cli = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(cli)
        pixie = {"name": "Maraleaf Pixie", "type_line": "Creature — Faerie", "oracle_text": ""}
        self.assertEqual(cli.registered_shape("{T}: Add {G} or {U}.", pixie), "activated-tap-mana-choice")
        self.assertIsNone(cli.registered_shape("Draw a card.", pixie))

    def test_the_backlog_refuses_growth_of_tracked_debt(self) -> None:
        recorded = {"text_forms": {"subject_forms": 3}, "definitions": {"single_consumer_effect_spec": 5,
                                                                         "single_consumer_action_kind": 2}}
        same = {"text_forms": {"subject_forms": 3, "forms": 9},
                "definitions": {"single_consumer_effect_spec": 4, "single_consumer_action_kind": 2}}
        self.assertEqual(reports.regressions(same, recorded), [])
        grown = {**same, "text_forms": {"subject_forms": 4}}
        self.assertEqual(reports.regressions(grown, recorded), ["text_forms.subject_forms: 3 -> 4"])


if __name__ == "__main__":
    unittest.main()
