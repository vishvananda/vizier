"""Mutation check for class templates: a template counts only if its case fails without the keyword."""

from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

from scripts import card_class_cases as classes
from scripts import card_class_mutation as mutation

ROOT = Path(__file__).resolve().parents[2]
HASTE = "foundation.combat.haste_attacks_immediately"


class MutationTests(unittest.TestCase):
    def test_every_template_mutant_loses_only_its_keyword(self) -> None:
        index = classes.foundation_cases(ROOT)
        selected = mutation.templates()
        self.assertEqual(len({(template.case_id, template.keyword) for template in selected}), len(selected))
        for template in selected:
            with self.subTest(template=template.case_id, keyword=template.keyword):
                original = classes.template_text(index[template.case_id])[0]
                identity = mutation.mutant_id(template.case_id, template.removed())
                text = mutation.mutant(original, template.subject, template.keyword, identity, template.ability,
                                       template.option)
                start, end = mutation._definition(text, template.subject)
                definition = text[start:end]
                if template.ability is None:
                    token = mutation.keyword_token(template.keyword)
                    self.assertNotRegex(definition, rf"\b(keyword|static) {token}\b")
                elif template.option is None:
                    self.assertIsNone(mutation._ability_span(definition, template.ability))
                else:
                    self.assertIn(template.ability, definition)
                    self.assertNotIn(template.option, definition)
                self.assertIn(f'id = "{identity}";', text)
                # Outside the subject's definition and the header nothing changes.
                self.assertEqual(text[text.index("\nstate {"):], original[original.index("\nstate {"):])

    def test_printed_cantrips_preserve_draw_and_fizzle_in_the_class_probe(self) -> None:
        for filename, name, ability, cost in (
                ("spell-draw-damage.mtg", "Zap", "deal_damage", "[generic 2, colored red 1]"),
                ("spell-draw-pump.mtg", "Aggressive Urge", "pump_until_end_of_turn", "[generic 1, colored green 1]")):
            with self.subTest(name=name):
                path = ROOT / "compliance/cases/foundation/05-effects" / filename
                original, original_check = path.read_text(), path.with_suffix(".check").read_text()
                text, check = classes.template_text(path)
                self.assertEqual(text.count("card @draw_spell as $"), 2)
                self.assertIn(f"mana_cost = {cost};", text)
                self.assertIn("A cast $fizzled targeting $departing hold;", text)
                self.assertIn("$fizzled.zone = A.graveyard;", check)
                self.assertIn("$departing.zone = B.graveyard;", check)
                self.assertIn("A.cards_drawn = 1;", check)
                self.assertIn("B.cards_drawn = 0;", check)
                self.assertIn("$target.", original_check)
                self.assertNotIn("$target.", check)
                mutant = mutation.mutant(text, "draw_spell", f"spell-{ability}",
                                         "foundation.class_mutation.test", "cantrip")
                self.assertNotIn("spell cantrip", mutant)
                with self.assertRaisesRegex(ValueError, "exactly one fizzled"):
                    classes._printed_cantrip_probe(original.replace("as $fizzled", "as $other"), filename)
                with self.assertRaisesRegex(ValueError, "source-specific assertion"):
                    classes._printed_cantrip_check(original_check.replace("$target.", "$changed."), filename)
                rows = classes._catalog_rows()
                changed = dict(rows)
                changed[name] = [{**rows[name][0], "oracle_text": "Draw a card."}]
                with patch.object(classes, "_catalog_rows", return_value=changed):
                    with self.assertRaisesRegex(ValueError, "exact class contract"):
                        classes._printed_cantrip_probe(original, filename)

    def test_printed_mana_slots_generate_real_paid_consumers_and_refuse_drift(self) -> None:
        rows = (
            ("tap-mana-any-color-pays-each-color.mtg", "Ornithopter of Paradise", 2,
             "BFZ", "Lifespring Druid", ".activated-tap-mana-any-color"),
            ("tap-mana-choice-pays-either-color.mtg", "Simic Guildgate", 2,
             "INV", "Bloodstone Cameo", ".activated-tap-mana-choice"),
            ("tap-mana-controller-damage.mtg", "Grand Coliseum", 3,
             "ONS", "Grand Coliseum", ".activated-tap-mana-damage"),
        )
        for filename, source, position, code, candidate, suffix in rows:
            with self.subTest(source=source):
                path = ROOT / "compliance/cases/foundation/04-mana" / filename
                original = path.read_text()
                text, _ = classes.template_text(path)
                self.assertNotIn('card "' + source + '" as $', text)
                self.assertIn("card @source as $", text)
                self.assertIn("ability printed 1 producing", text)
                case_id = next(template.case_id for template in mutation.templates()
                               if template.case_id.endswith(filename.removesuffix(".mtg").replace("-", "_")))
                with self.assertRaisesRegex(ValueError, "consumer definition changed"):
                    classes._materialize_mana_consumers(
                        text.replace('name = "Class Mana Consumer ', 'name = "Altered Consumer ', 1),
                        case_id)
                with self.assertRaisesRegex(ValueError, "placement or ability position"):
                    classes._printed_mana_probe(original.replace(
                        f"ability printed {position} producing", "ability printed 99 producing", 1), filename)
                catalog = classes._catalog_rows()
                changed = dict(catalog)
                changed[source] = [{**catalog[source][0], "oracle_text": ""}]
                with patch.object(classes, "_catalog_rows", return_value=changed):
                    with self.assertRaisesRegex(ValueError, "exact class contract"):
                        classes._printed_mana_probe(original, filename)
                card = classes.candidate(ROOT, code, candidate)
                cases = classes.cases(ROOT, code, card)
                chosen = next(value for key, value in cases.items() if key.endswith(suffix))
                mtg, check = chosen[1:]
                self.assertNotIn("card @source", mtg)
                self.assertNotIn("@consumer", mtg)
                self.assertNotIn("_consumer {", mtg)
                self.assertIn(f'card "{candidate}" as $', mtg)
                self.assertIn("stack.objects = [];", check)
                if suffix.endswith("any-color"):
                    self.assertIn('A cast "Sliver Queen" as $consumer;', mtg)
                if suffix.endswith("damage"):
                    self.assertIn("A.life = 15;", check)
                    self.assertIn("B.life = 20;", check)

    def test_catalog_flyer_pair_preserves_and_removes_the_printed_keyword(self) -> None:
        index = classes.foundation_cases(ROOT)
        original, _ = classes.template_text(index["foundation.combat.flying_rejects_ground_blocker"])
        self.assertIn('name = "Class Template Subject";', original)
        self.assertIn('types = [creature];', original)
        self.assertIn('power = 1; toughness = 1;', original)
        self.assertIn('keyword flying;', original)
        mutant = mutation.mutant(original, "flyer", "flying", "foundation.mutant.flying")
        self.assertNotIn('keyword flying;', mutant)
        self.assertIn('power = 1; toughness = 1;', mutant)

    def test_catalog_trampler_mutation_keeps_printed_stats(self) -> None:
        index = classes.foundation_cases(ROOT)
        original, _ = classes.template_text(index["foundation.combat.trample_reaches_player_after_blocker_leaves"])
        self.assertIn('name = "Class Template Subject";', original)
        self.assertIn('power = 3;', original)
        self.assertIn('toughness = 3;', original)
        self.assertIn('keyword trample;', original)
        mutant = mutation.mutant(original, "tramper", "trample", "foundation.mutant.trample")
        self.assertNotIn('keyword trample;', mutant)
        self.assertIn('power = 3;', mutant)
        self.assertIn('toughness = 3;', mutant)

    def test_catalog_flying_wall_retains_defender_when_flying_is_removed(self) -> None:
        index = classes.foundation_cases(ROOT)
        original, _ = classes.template_text(index["foundation.combat.flying_defender_blocks_flying"])
        self.assertIn('keyword flying;', original)
        self.assertIn('keyword defender;', original)
        mutant = mutation.mutant(original, "blocker", "flying", "foundation.mutant.wall")
        self.assertNotIn('keyword flying;', mutant)
        self.assertIn('keyword defender;', mutant)

    def test_inline_shape_mutation_keeps_the_next_ability(self) -> None:
        block = 'card @subject { abilities { static cant_block; static cant_be_blocked; } }'
        changed, count = mutation._without_ability(block, 'cant_block')
        self.assertEqual(count, 1)
        self.assertNotIn('static cant_block;', changed)
        self.assertIn('static cant_be_blocked;', changed)

    def test_shape_mutation_preserves_names_containing_the_ability(self) -> None:
        index = classes.foundation_cases(ROOT)
        original = classes.template_text(index["foundation.casting.morph_template"])[0]
        mutant = mutation.mutant(original, "morpher", "morph", "foundation.mutant", "morph")
        self.assertIn('name = "Class Template Subject";', mutant)
        start, end = mutation._definition(mutant, "morpher")
        self.assertIsNone(mutation._ability_span(mutant[start:end], "morph"))
        with self.assertRaisesRegex(ValueError, "prints no morph"):
            mutation.mutant(mutant, "morpher", "morph", "foundation.twice", "morph")

    def test_a_template_whose_subject_lacks_the_keyword_is_refused(self) -> None:
        index = classes.foundation_cases(ROOT)
        text, _ = classes.template_text(index[HASTE])
        with self.assertRaisesRegex(ValueError, "prints no flying"):
            mutation.mutant(text, "sprinter", "flying", "foundation.class_mutation.x")
        with self.assertRaisesRegex(ValueError, "defines no @absent"):
            mutation.mutant(text, "absent", "haste", "foundation.class_mutation.x")

    def run_verdicts(self, rows: dict, timeout: str = "180") -> dict:
        selected = [mutation.Template("haste", HASTE, "sprinter")]
        mutant = mutation.mutant_id(HASTE, "haste")

        def run(command, **kwargs):
            if "prepare-compliance-corpus.py" in str(command[1]):
                output = Path(command[command.index("--output-root") + 1])
                (output / "compliance").mkdir(parents=True)
                return subprocess.CompletedProcess(command, 0)
            self.assertEqual(command[command.index("--timeout") + 1], timeout)
            self.assertEqual(command[command.index("--transport") + 1], "batch")
            report = Path(command[command.index("--json-report") + 1])
            written = (output_root(command) / mutation.MUTANTS / mutant.split(".")[-1]).with_suffix(".mtg")
            self.assertTrue(written.is_file())
            report.write_text(json.dumps({"cases": [{"id": key, **value} for key, value in rows.items()]}))
            return subprocess.CompletedProcess(command, 0)

        def output_root(command):
            return Path(command[command.index("--root") + 1])
        with patch.object(mutation.subprocess, "run", side_effect=run):
            return mutation.execute(ROOT, Path("/adapter"), selected)

    def test_a_mutant_counts_only_when_it_fails_in_play(self) -> None:
        mutant = mutation.mutant_id(HASTE, "haste")
        passed = {"passed": True, "result_code": 1, "failures": []}
        for result, expected in ((0, None), (1, None), (2, None), (3, "did not run"), (4, "did not run")):
            verdicts = self.run_verdicts({HASTE: passed, mutant: {
                "passed": False, "result_code": result, "failures": ["expected illegal"]}})
            with self.subTest(result=result):
                problem = verdicts["mutants"][mutant]
                self.assertEqual(problem, None) if expected is None else self.assertIn(expected, problem)
        verdicts = self.run_verdicts({HASTE: passed, mutant: passed})
        self.assertIn("still passes", verdicts["mutants"][mutant])
        self.assertEqual(len(mutation.problems(verdicts)), 1)
        verdicts = self.run_verdicts({HASTE: {"passed": False, "result_code": 0, "failures": ["x"]},
                                      mutant: {"passed": False, "result_code": 0, "failures": ["y"]}})
        self.assertEqual(mutation.problems(verdicts), [f"template {HASTE}: x"])

    def test_mutation_runs_use_the_card_lane_liveness_timeout(self) -> None:
        mutant = mutation.mutant_id(HASTE, "haste")
        rows = {
            HASTE: {"passed": True, "result_code": 0, "failures": []},
            mutant: {"passed": False, "result_code": 1, "failures": ["expected legal"]},
        }
        for value, expected in (("", "180"), ("45", "45"), ("7200", "7200")):
            with self.subTest(value=value), patch.dict(os.environ, {"VIZIER_CARD_CASE_TIMEOUT_SECONDS": value}):
                self.assertEqual(mutation.problems(self.run_verdicts(rows, expected)), [])
        for value in ("0", "7201", "soon", "1.5", "-1"):
            with self.subTest(value=value), patch.dict(os.environ, {"VIZIER_CARD_CASE_TIMEOUT_SECONDS": value}):
                with patch.object(mutation.subprocess, "run") as run:
                    with self.assertRaisesRegex(ValueError, "must be from 1 through 7200"):
                        mutation.execute(ROOT, Path("/adapter"), [])
                    run.assert_not_called()


class PendingTests(unittest.TestCase):
    def test_a_packets_unindexed_cases_are_declared_to_prepare_and_run(self):
        commands = []

        def run(command, **kwargs):
            commands.append(command)
            if "prepare-compliance-corpus.py" in str(command[1]):
                (Path(command[command.index("--output-root") + 1]) / "compliance").mkdir(parents=True)
                return subprocess.CompletedProcess(command, 0)
            identity = mutation.mutant_id(HASTE, "haste")
            Path(command[command.index("--json-report") + 1]).write_text(json.dumps({"cases": [
                {"id": HASTE, "passed": True, "result_code": 0, "failures": []},
                {"id": identity, "passed": False, "result_code": 1, "failures": ["expected legal"]}]}))
            return subprocess.CompletedProcess(command, 0)
        with patch.object(mutation.subprocess, "run", side_effect=run):
            verdicts = mutation.execute(ROOT, Path("/adapter"), [mutation.Template("haste", HASTE, "sprinter")],
                                        pending=["set.TST.new-card"])
        self.assertEqual(mutation.problems(verdicts), [])
        for command in commands:
            self.assertEqual(command[command.index("--pending-set-case") + 1], "set.TST.new-card")


if __name__ == "__main__":
    unittest.main()
