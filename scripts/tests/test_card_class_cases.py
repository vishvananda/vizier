from __future__ import annotations

from pathlib import Path
import json
import os
import re
import subprocess
import tempfile
import unittest
import unittest.mock
from unittest.mock import patch

from scripts import card_class_cases as classes
import registry_fixture

ROOT = Path(__file__).resolve().parents[2]


def creature(**changes) -> dict:
    card = {"name": "Test Drake", "oracle_id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa", "layout": "normal",
            "type_line": "Creature — Drake", "power": "2", "toughness": "4", "colors": ["U"],
            "oracle_text": "Flying", "keywords": ["Flying"]}
    return {**card, **changes}


TEMPLATE = '''compliance = 3;
id = "foundation.combat.example";
case = "A generic flyer";
rules = "r";
oracle = "o";
defaults = isolated_action_v3;
tags = ["foundation:3"];
covers = ["702.9"];

definitions {
  card @flyer {
    name = "Generic Flyer";
    abilities { keyword flying; }
  }
  card @bear { name = "Bear"; }
}

state {
  card @flyer as $flyer { owner = A; }
  card @bear as $bear { owner = B; }
}
'''


class CardClassCasesTests(unittest.TestCase):
    def test_changeling_class_characteristics_include_every_creature_type(self) -> None:
        card = creature(name="Generic Changeling", type_line="Artifact Creature — Shapeshifter",
                        oracle_text="Changeling", keywords=["Changeling"])
        _, check = classes.characteristics(card, "set.TEST.changeling", "TEST", TEMPLATE)
        expected = sorted((ROOT / "crates/vizier-content-magic/src/creature_subtypes.txt").read_text().splitlines())
        self.assertIn(f"$card.subtypes = {json.dumps(expected)};", check)
        self.assertIsNotNone(classes.coverage(card))

    def test_flying_defender_uses_a_positive_blocking_template(self) -> None:
        card = creature(name="Wall of Air", type_line="Creature — Wall", power="1", toughness="5",
                        oracle_text="Defender, flying", keywords=["Defender", "Flying"])
        generated = classes.cases(ROOT, "2ED", card)
        _, mtg, check = generated["set.2ED.wall-of-air.flying"]
        self.assertTrue(check.startswith("legal;"), check)
        self.assertNotIn("A attack [$blocker]", mtg)
        found = classes.coverage(card)
        self.assertIn("foundation.combat.flying_rejects_ground_blocker", found.proofs)
        self.assertIn("foundation.combat.flying_defender_blocks_flying", {case for _, case, _ in found.templates})

    def test_distinct_real_flying_defenders_share_the_blocking_contract(self) -> None:
        rows = [json.loads(line) for line in (ROOT / "fixtures/cards/supported-playtest.jsonl").read_text().splitlines()
                if line]
        cards = [row for row in rows if row["name"] in ("Wall of Air", "Wall of Swords")]
        self.assertEqual(len(cards), 2)
        self.assertEqual(len({(row["power"], row["toughness"], row["mana_cost"]) for row in cards}), 2)
        for card in cards:
            generated = classes.cases(ROOT, "2ED", card)
            _, mtg, check = generated[f"set.2ED.{classes.slugify(card['name'])}.flying"]
            self.assertIn(f'card "{card["name"]}" as $blocker', mtg)
            self.assertTrue(check.startswith("legal;"))

    def test_subject_contracts_reject_unexercisable_and_out_of_bound_templates(self) -> None:
        for text, keywords, power in (("Defender, haste", ["Defender", "Haste"], "2"),
                                      ("Defender, vigilance", ["Defender", "Vigilance"], "2"),
                                      ("Deathtouch", ["Deathtouch"], "20")):
            self.assertIsNone(classes.coverage(creature(oracle_text=text, keywords=keywords, power=power)))
        # The reach case asserts the legal block and nothing about the flyer, so the subject's power is unbounded.
        self.assertIsNotNone(classes.coverage(creature(oracle_text="Reach", keywords=["Reach"], power="20")))

    def compiler_report(self, **changes) -> subprocess.CompletedProcess:
        row = {"oracle_id": creature()["oracle_id"],
               "shape": {"keywords": ["Flying"], "legendary": False, "power": 2, "toughness": 4, "rampage_amount": None, "abilities": []},
               "render_complete": True, "reason": None, **changes}
        return subprocess.CompletedProcess([], 0, json.dumps({"schema": 6, "cards": [row]}), "")

    def test_compiled_coverage_requires_shape_rendering_and_matching_source(self) -> None:
        with patch.object(classes.subprocess, "run", return_value=self.compiler_report()) as run:
            self.assertEqual(classes.compiled_coverage(ROOT, [creature()]), {creature()["oracle_id"]: True})
            self.assertEqual(json.loads(run.call_args.kwargs["input"]), creature())
            self.assertEqual(run.call_args.kwargs["cwd"], ROOT)
            self.assertIn("--locked", run.call_args.args[0])
        for changes in (
                {"shape": None}, {"render_complete": False}, {"render_complete": 1},
                {"reason": "uncovered effect"},
                {"shape": {"keywords": ["Flying", "Trample"], "legendary": False, "power": 2, "toughness": 4,
                           "rampage_amount": None, "abilities": []}},
                {"shape": {"keywords": ["Flying"], "legendary": True, "power": 2, "toughness": 4,
                           "rampage_amount": None, "abilities": []}},
                {"shape": {"keywords": ["Flying"], "legendary": False,
                           "power": 2, "toughness": 4, "rampage_amount": None}},  # a schema-3 shape
                {"shape": {"keywords": ["Flying"], "legendary": False, "power": 2, "toughness": 4,
                           "rampage_amount": None, "activated_pump": None}},      # a schema-5 shape
                {"shape": {"keywords": ["Flying"], "legendary": False, "power": 2, "toughness": 4,
                           "rampage_amount": None, "abilities": [
                               {"index": 2, "shape": "activated-pump", "parameters": {
                                   "cost": ["{R}"], "power": 1, "toughness": 0, "once_each_turn": False}}]}}):
            with patch.object(classes.subprocess, "run", return_value=self.compiler_report(**changes)):
                self.assertFalse(classes.compiled_coverage(ROOT, [creature()])[creature()["oracle_id"]], changes)

    def test_compiled_stats_must_match_the_template_subject(self) -> None:
        for power, toughness in ((3, 4), (2, 5), (True, 4), (2, None)):
            shape = {"keywords": ["Flying"], "legendary": False, "power": power, "toughness": toughness,
                     "rampage_amount": None, "abilities": []}
            with patch.object(classes.subprocess, "run", return_value=self.compiler_report(shape=shape)):
                self.assertFalse(classes.compiled_coverage(ROOT, [creature()])[creature()["oracle_id"]])

    def test_compiled_coverage_refuses_missing_or_mismatched_results_and_build_failure(self) -> None:
        for report in ({"schema": 1, "cards": []}, {"schema": 2, "cards": []}, {"schema": 3, "cards": []},
                       {"schema": 5, "cards": [{"oracle_id": creature()["oracle_id"]}]},
                       {"schema": 6, "cards": []}, {"schema": 6, "cards": [{"oracle_id": "different"}]}):
            with patch.object(classes.subprocess, "run", return_value=subprocess.CompletedProcess(
                    [], 0, json.dumps(report), "")):
                with self.assertRaisesRegex(ValueError, "coverage report"):
                    classes.compiled_coverage(ROOT, [creature()])
        with patch.object(classes.subprocess, "run", side_effect=subprocess.CalledProcessError(1, ["cargo"])):
            with self.assertRaises(subprocess.CalledProcessError):
                classes.compiled_coverage(ROOT, [creature()])

    def test_write_checks_whole_batch_before_creating_files(self) -> None:
        with tempfile.TemporaryDirectory() as directory, patch.object(
                classes, "admission", return_value={creature()["oracle_id"]: False}):
            with self.assertRaisesRegex(ValueError, "compiled template/rendering coverage"):
                classes.write(Path(directory), "XXX", [creature()])
            self.assertEqual(list(Path(directory).iterdir()), [])

    def test_admission_requires_all_foundations_after_typed_coverage(self) -> None:
        card = creature(type_line="Legendary Creature — Drake")
        with patch.object(classes.release_binding, "source", return_value={"commit": "base"}), \
                patch.object(classes, "compiled_coverage", return_value={card["oracle_id"]: True}), \
                patch.object(classes.foundation_proof, "admit", return_value={card["oracle_id"]: False}) as prove:
            self.assertFalse(classes.admission(ROOT, [card])[card["oracle_id"]])
            required = prove.call_args.args[1][card["oracle_id"]]
            self.assertEqual(set(required), {"foundation.combat.flying_rejects_ground_blocker",
                                             "foundation.effects.legend_rule_duplicate_names"})

    def test_a_template_the_derivation_cannot_read_refuses_its_card_not_the_sweep(self) -> None:
        """2026-09-25: one shape template the derivation refused raised out of admission and stopped every sweep."""
        bad, good = creature(name="Bad Card"), creature(name="Good Card")
        bad["oracle_id"], good["oracle_id"] = "bad-oracle", "good-oracle"
        shaped = classes.Coverage(kind="shape", templates=(("shape", "foundation.x.template", "subject"),),
                                  proofs=(), numeric=None, player_damage=(), shape=object(), life_gain=())
        plain = classes.coverage(creature())

        def covered(card, policy):
            return shaped if card["oracle_id"] == "bad-oracle" else plain

        def derive(found, card, case_id, subject, template, check):
            raise ValueError("trigger template must place its subject once")

        template = mock_path = unittest.mock.MagicMock()
        mock_path.read_text.return_value = "template"
        mock_path.with_suffix.return_value.read_text.return_value = "check"
        with patch.object(classes.release_binding, "source", return_value={"commit": "base"}), \
                patch.object(classes, "compiled_coverage", side_effect=lambda root, cards: {"bad-oracle": True, "good-oracle": True}), \
                patch.object(classes, "coverage", side_effect=covered), \
                patch.object(classes, "foundation_cases", return_value={"foundation.x.template": template}), \
                patch.object(classes, "derived", side_effect=derive), \
                patch.object(classes.foundation_proof, "admit", side_effect=lambda root, required: dict.fromkeys(required, True)):
            decisions = classes.admission(ROOT, [bad, good], refuse_invalid=True)
            with self.assertRaisesRegex(ValueError, "place its subject once"):
                classes.admission(ROOT, [bad, good])
        self.assertEqual(decisions, {"bad-oracle": False, "good-oracle": True})

    def test_admission_rereads_same_size_same_time_policy_changes(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            policy = root / "policy/proven-features.json"
            policy.parent.mkdir()
            policy.write_text(json.dumps({"schema": 2, "features": [{"name": "flying", "description": "Flying",
                "keywords": ["Flying"], "proof": ["foundation.old"], "substitutable": True, "subject": "flyer",
                "subject_contract": {"role": "attacker"}}]}))
            self.assertEqual(classes.coverage(creature(), policy).templates[0][1], "foundation.old")
            before = policy.stat()
            policy.write_text(policy.read_text().replace("foundation.old", "foundation.new"))
            os.utime(policy, ns=(before.st_atime_ns, before.st_mtime_ns))
            with patch.object(classes.release_binding, "source", return_value={"commit": "base"}), \
                    patch.object(classes, "compiled_coverage", return_value={creature()["oracle_id"]: True}), \
                    patch.object(classes.foundation_proof, "admit", return_value={creature()["oracle_id"]: True}) as prove:
                self.assertTrue(classes.admission(root, [creature()])[creature()["oracle_id"]])
                self.assertEqual(prove.call_args.args[1][creature()["oracle_id"]], ("foundation.new",))

    def test_alternative_admission_requires_primary_and_interaction_proofs(self) -> None:
        card = creature(oracle_text="Defender, flying", keywords=["Defender", "Flying"])
        with patch.object(classes.release_binding, "source", return_value={"commit": "base"}), \
                patch.object(classes, "compiled_coverage", return_value={card["oracle_id"]: True}), \
                patch.object(classes.foundation_proof, "admit", return_value={card["oracle_id"]: False}) as prove:
            self.assertFalse(classes.admission(ROOT, [card])[card["oracle_id"]])
            self.assertEqual(set(prove.call_args.args[1][card["oracle_id"]]), {
                "foundation.combat.defender_rejects_attacker",
                "foundation.combat.flying_rejects_ground_blocker",
                "foundation.combat.flying_defender_blocks_flying",
            })

    def test_admission_refuses_source_change_across_compilation_and_proof(self) -> None:
        with patch.object(classes.release_binding, "source", side_effect=[{"commit": "old"}, {"commit": "new"}]), \
                patch.object(classes, "compiled_coverage", return_value={creature()["oracle_id"]: False}), \
                patch.object(classes.foundation_proof, "admit", return_value={}):
            with self.assertRaisesRegex(ValueError, "source changed"):
                classes.admission(ROOT, [creature()])

    def test_multi_set_command_admits_before_its_first_write(self) -> None:
        order = []
        def pending_sets(root, codes):
            order.append(("admit", tuple(codes)))
            return {code: [creature()] for code in codes}
        def write(root, code, cards):
            order.append(("write", code))
            return []
        with patch.object(classes, "pending_sets", side_effect=pending_sets), \
                patch.object(classes.release_binding, "source", return_value={"commit": "base"}), \
                patch.object(classes, "_write_admitted", side_effect=write):
            self.assertEqual(classes.main(["write", "LEG", "ICE"]), 0)
        # Every set is admitted together, once, before the first write.
        self.assertEqual(order, [("admit", ("LEG", "ICE")), ("write", "LEG"), ("write", "ICE")])

    def test_sets_share_one_admission_and_a_reprint_is_proved_once(self) -> None:
        shared = creature()
        with patch.object(classes, "_class_candidates", side_effect=lambda root, card_set, code: [shared]), \
                patch.object(classes, "admission", return_value={shared["oracle_id"]: True}) as admitted:
            result = classes.pending_sets(Path("."), ["LEG", "ICE"])
        admitted.assert_called_once()
        self.assertEqual([card["oracle_id"] for card in admitted.call_args.args[1]], [shared["oracle_id"]])
        self.assertEqual(result, {"LEG": [shared], "ICE": [shared]})

    def test_multi_set_command_rejects_different_bases_before_writing(self) -> None:
        with patch.object(classes, "pending_sets", side_effect=lambda root, codes: {c: [creature()] for c in codes}), \
                patch.object(classes.release_binding, "source", side_effect=[{"commit": "old"}, {"commit": "new"}]), \
                patch.object(classes, "_write_admitted") as write:
            with self.assertRaisesRegex(ValueError, "source changed"):
                classes.main(["write", "LEG", "ICE"])
        write.assert_not_called()

    def test_class_accepts_only_text_that_is_wholly_covered_keywords(self) -> None:
        self.assertEqual(classes.coverage(creature()).kind, "keyword")
        self.assertEqual(classes.coverage(creature(oracle_text="", keywords=[])).kind, "vanilla")
        reminder = creature(oracle_text="Flying (This creature can't be blocked except by flyers.)\nVigilance",
                            keywords=["Flying", "Vigilance"])
        self.assertEqual([suffix for suffix, _, _ in classes.coverage(reminder).templates], ["flying", "vigilance"])
        named_self = creature(oracle_text="Flying\nWhen Test Drake dies, draw a card.")
        self.assertEqual(classes.coverage(named_self).kind, "composed")
        # A keyword no registered template covers yet: menace as it stood before its foundation (batch
        # 0fc26aa2, 2026-09-24) registered one, stated so in the registry this test reads.
        registry_fixture.install(self, unbuilt=("menace",))
        untemplated = "Menace"
        for refused in (
                creature(oracle_text="Flying\nWhen another creature dies, draw a card."),
                creature(oracle_text="Flying", keywords=[]),                         # the two readings disagree
                creature(oracle_text=untemplated, keywords=[untemplated]),           # no template yet
                creature(power="*"),                                                 # a characteristic-defining ability
                creature(type_line="Instant"),
                creature(type_line="Snow Creature — Drake"),
                creature(layout="transform")):
            self.assertIsNone(classes.coverage(refused), refused)

    def test_legendary_cites_the_legend_rule_without_a_case_of_its_own(self) -> None:
        found = classes.coverage(creature(type_line="Legendary Creature — Drake"))
        self.assertEqual(found.proofs, ("foundation.effects.legend_rule_duplicate_names",))
        vanilla = classes.coverage(creature(oracle_text="", keywords=[]))
        self.assertEqual(vanilla.proofs, (classes.CREATURE_PROOF,))  # the verified gate needs a foundation case
        self.assertEqual(len(found.templates), 1)

    def test_instantiation_changes_only_the_subject_and_the_header(self) -> None:
        text = classes.instantiate(TEMPLATE, "foundation.combat.example", "flyer", creature(), "set.XXX.test-drake.flying",
                                   "XXX")
        self.assertIn('card "Test Drake" as $flyer { owner = A; }', text)
        self.assertIn("card @bear as $bear { owner = B; }", text)
        self.assertIn('card @bear { name = "Bear"; }', text)
        self.assertNotIn("@flyer", text)
        self.assertIn('id = "set.XXX.test-drake.flying";', text)
        self.assertIn('tags = ["set:XXX", "class:generated"];', text)
        self.assertIn('covers = ["702.9"];', text)
        copies = classes.instantiate(TEMPLATE.replace("card @bear as", "card @flyer as"),
                                     "t", "flyer", creature(), "i", "XXX")
        self.assertEqual(copies.count('card "Test Drake" as $'), 2)
        with self.assertRaisesRegex(ValueError, "distinct aliases"):
            classes.instantiate(TEMPLATE.replace("card @bear as $bear", "card @flyer as $flyer"),
                                "t", "flyer", creature(), "i", "XXX")

    def test_catalog_default_only_replaces_the_subject_placement(self) -> None:
        source = TEMPLATE.replace("compliance = 3;", "compliance = 4;").replace(
            "definitions {\n  card @flyer {\n    name = \"Generic Flyer\";\n    abilities { keyword flying; }\n  }",
            'template { subject @flyer from "Wall of Air"; }\n\ndefinitions {')
        source = source.replace("card @bear as $bear", 'card "Wall of Air" as $bear')
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "case.mtg"
            path.write_text(source)
            path.with_suffix(".check").write_text("legal;\n")
            text, check = classes.template_text(path)
            actual = classes.instantiate(text, "foundation.combat.example", "flyer", creature(),
                                         "set.XXX.test-drake.flying", "XXX")
        self.assertIn('card "Test Drake" as $flyer', actual)
        self.assertIn('card "Wall of Air" as $bear', actual)
        self.assertNotIn("card @flyer", actual)
        from mtg_compliance import template
        expected = template.expand_input(source, template.Instance(
            "set.XXX.test-drake.flying", "Test Drake", ("set:XXX", classes.GENERATED_TAG)))
        self.assertEqual(actual, expected)
        self.assertEqual(check, "legal;\n")

    def test_catalog_lifelink_template_derives_and_expands(self) -> None:
        card = creature(name="Test Lifelinker", oracle_text="Lifelink", keywords=["Lifelink"],
                        power="3", toughness="4")
        cases = classes.cases(ROOT, "XXX", card)
        case_id = "set.XXX.test-lifelinker.lifelink"
        self.assertIn("A.life = 23;", cases[case_id][2])
        self.assertIn(case_id, classes.instances(ROOT, "XXX", card, cases))

    def test_catalog_blocking_shapes_derive_and_expand(self) -> None:
        for name, text in (("Phantom Warrior", "This creature can't be blocked."),
                           ("Goblin Raider", "This creature can't block.")):
            with self.subTest(name=name):
                card = creature(name=name, oracle_text=text, keywords=[])
                cases = classes.cases(ROOT, "XXX", card)
                instances = classes.instances(ROOT, "XXX", card, cases)
                self.assertTrue(any("blocking" in row["template"] or "cant_" in row["template"]
                                    for row in instances.values()))

    def test_catalog_flying_only_blocker_uses_real_ground_creature(self) -> None:
        rows = map(json.loads, (ROOT / "fixtures/cards/supported-playtest.jsonl").read_text().splitlines())
        card = next(row for row in rows if row["name"] == "Gloomwidow")
        cases = classes.cases(ROOT, "XXX", card)
        instances = classes.instances(ROOT, "XXX", card, cases)
        self.assertTrue(any(row["template"] == "foundation.combat.block_only_flying_rejects_ground"
                            for row in instances.values()))
        _, input_text, _ = next(value for value in cases.values()
                                if 'card "Grizzly Bears" as $attacker' in value[1])
        self.assertNotIn("card @attacker", input_text)

    def test_catalog_rampage_template_derives_printed_defaults(self) -> None:
        rows = map(json.loads, (ROOT / "fixtures/cards/supported-playtest.jsonl").read_text().splitlines())
        card = next(row for row in rows if row["name"] == "Horrible Hordes")
        cases = classes.cases(ROOT, "XXX", card)
        instances = classes.instances(ROOT, "XXX", card, cases)
        [rampage] = [row for row in instances.values()
                     if row["template"] == "foundation.combat.rampage_counts_blockers_beyond_first"]
        self.assertEqual(rampage["bindings"], {"power": 2, "rampage": 1, "toughness": 2})

    def test_catalog_pump_templates_derive_real_witness_stats(self) -> None:
        rows = {row["name"]: row for row in map(json.loads,
                (ROOT / "fixtures/cards/supported-playtest.jsonl").read_text().splitlines())}
        for name, template_id in (("Giant Growth", "foundation.effects.spell_pump_target_changes_stats"),
                                  ("Unnatural Predation", "foundation.effects.spell_pump_trample_snapshot"),
                                  ("Unnatural Predation", "foundation.effects.spell_pump_trample_expires"),
                                  ("Charge", "foundation.effects.spell_pump_controlled_snapshot"),
                                  ("Charge", "foundation.effects.spell_pump_controlled_expires")):
            with self.subTest(name=name):
                card = rows[name]
                cases = classes.cases(ROOT, "XXX", card)
                instances = classes.instances(ROOT, "XXX", card, cases)
                self.assertTrue(any(row["template"] == template_id for row in instances.values()))

    def test_catalog_regeneration_template_derives_printed_ability(self) -> None:
        rows = map(json.loads, (ROOT / "fixtures/cards/supported-playtest.jsonl").read_text().splitlines())
        card = next(row for row in rows if row["name"] == "Drowned")
        cases = classes.cases(ROOT, "XXX", card)
        instances = classes.instances(ROOT, "XXX", card, cases)
        self.assertTrue(any(row["template"] == "foundation.effects.self_regenerate_activation_survives_destruction"
                            for row in instances.values()))

    def test_catalog_trigger_templates_derive_real_defaults(self) -> None:
        rows = {row["name"]: row for row in map(json.loads,
                (ROOT / "fixtures/cards/supported-playtest.jsonl").read_text().splitlines())}
        for name, template_id in (("Feral Prowler", "foundation.effects.dies_draw_generic"),
                                  ("Elvish Visionary", "foundation.effects.enters_draw_creature"),
                                  ("Fire Imp", "foundation.effects.enters_damage_target_creature")):
            with self.subTest(name=name):
                card = rows[name]
                cases = classes.cases(ROOT, "XXX", card)
                instances = classes.instances(ROOT, "XXX", card, cases)
                self.assertTrue(any(row["template"] == template_id for row in instances.values()))

    def test_catalog_entry_choice_templates_derive_real_defaults(self) -> None:
        rows = {row["name"]: row for row in map(json.loads,
                (ROOT / "fixtures/cards/supported-playtest.jsonl").read_text().splitlines())}
        for name, template_id in (("Cenote Scout", "foundation.effects.enters_explore_land_template"),
                                  ("Augury Owl", "foundation.effects.enters_scry_template"),
                                  ("Kinsbaile Skirmisher", "foundation.effects.enters_pump_target_template")):
            with self.subTest(name=name):
                card = rows[name]
                cases = classes.cases(ROOT, "XXX", card)
                instances = classes.instances(ROOT, "XXX", card, cases)
                self.assertTrue(any(row["template"] == template_id for row in instances.values()))

    def test_catalog_tap_mana_consumers_include_mandatory_colorless(self) -> None:
        rows = {row["name"]: row for row in map(json.loads,
                (ROOT / "fixtures/cards/supported-playtest.jsonl").read_text().splitlines())}
        for name, color, consumer, extra in (("Llanowar Elves", "green", "Elvish Mystic", 0),
                                              ("Manakin", "colorless", "Eldrazi Ravager", 5)):
            with self.subTest(name=name):
                card = rows[name]
                cases = classes.cases(ROOT, "XXX", card)
                instances = classes.instances(ROOT, "XXX", card, cases)
                [row] = [row for row in instances.values()
                         if row["template"] == "foundation.mana.tap_mana_activation_pays_its_color"]
                self.assertEqual(row["bindings"], {"color": color, "consumer": json.dumps(consumer),
                                                   "consumer_extra": extra})

    def test_a_name_json_escapes_is_placed_literally(self) -> None:
        """"Lim-Dûl's High Guard" stopped every sweep reply: its `\\u00fb` was read as a regex template escape."""
        def literal(name: str) -> str:
            text = classes.without_definition(TEMPLATE, "flyer").replace(
                "card @flyer as $", f"card {json.dumps(name)} as $")
            headers = {"id": json.dumps("set.XXX.x.flying"),
                       "case": json.dumps(f"{name} in the place of the generic card of foundation.combat.example"),
                       "tags": json.dumps(["set:XXX", classes.GENERATED_TAG])}
            return "\n".join(next((f"{field} = {value};" for field, value in headers.items()
                                   if line.startswith(field + " = ")), line) for line in text.split("\n"))

        for name in ("Test Drake", "Lim-Dûl's High Guard", 'The "Quoted" Drake', "Back\\slash Drake"):
            with self.subTest(name=name):
                text = classes.instantiate(TEMPLATE, "foundation.combat.example", "flyer", creature(name=name),
                                           "set.XXX.x.flying", "XXX")
                self.assertEqual(text, literal(name))
                self.assertIn(f"card {json.dumps(name)} as $flyer", text)
                self.assertEqual(len(classes.cases(ROOT, "XXX", creature(name=name))),
                                 len(classes.cases(ROOT, "XXX", creature())))

    def test_characteristics_are_read_off_the_card(self) -> None:
        _, check = classes.characteristics(creature(type_line="Legendary Artifact Creature — Drake Ally"), "i", "XXX",
                                           TEMPLATE)
        self.assertEqual(check, 'legal;\n$card.zone = battlefield;\n$card.colors = [blue];\n'
                                '$card.supertypes = ["Legendary"];\n$card.card_types = ["Artifact", "Creature"];\n'
                                '$card.subtypes = ["Ally", "Drake"];\n$card.power = 2;\n$card.toughness = 4;\n'
                                'stack.objects = [];\n')

    def test_registered_templates_have_one_subject_and_explicit_numeric_contracts(self) -> None:
        index = classes.foundation_cases(ROOT)
        for keyword, templates in classes.proven_features.substitutable().items():
            for template in templates:
                path = index[template.case_id]
                text, expected = classes.template_text(path)
                classes.instantiate(text, template.case_id, template.subject, creature(), "set.XXX.x", "XXX")
                if template.player_damage is not None:
                    # The defending player's life is the one number it reads, derived from the card's power.
                    self.assertNotRegex(expected, r"\.(power|toughness|damage)\b")
                    self.assertIn("B.life = 15;", classes.player_damage_check(
                        text, expected, template.subject, 5))
                elif template.life_gain is not None:
                    # The controller's life is the one number it reads, derived from the card's power.
                    self.assertNotRegex(expected, r"\.(power|toughness|damage)\b")
                    self.assertIn("A.life = 25;", classes.life_gain_check(
                        text, expected, template.subject, 5))
                elif template.rampage_blockers is None:
                    # Fixed props can have numeric observations; only the substituted
                    # subject's numbers require a numeric template contract.
                    self.assertNotRegex(expected,
                                        rf"\${re.escape(template.subject)}\.(power|toughness|damage)\b|life", keyword)
                else:
                    self.assertEqual(keyword, "rampage")
                    classes.rampage_check(text, expected, template.subject,
                                          classes.RampageParameters(3, 3, 1, template.rampage_blockers))
        for proof in (classes.CREATURE_PROOF, *classes.SUPERTYPE_PROOFS.values()):
            self.assertIn(proof, index)

    def test_every_template_decides_every_templated_keyword(self) -> None:
        """A new keyword template must be checked against every other template before combining with it.

        A case another keyword can decide proves nothing about its own: an evasion template whose blocker
        the second keyword also rejects, a first-strike template the subject survives some other way. At
        runtime an unlisted keyword refuses the subject; this test makes the author of a new template decide,
        for each template, whether the new keyword can decide it (excluded) or not (compatible).
        """
        templates = classes.proven_features.substitutable()
        covered = {keyword for keyword, options in templates.items()
                   if any(option.rampage_blockers is None for option in options)}
        for keyword, options in templates.items():
            for template in options:
                contract = template.contract
                with self.subTest(template=template.case_id, keyword=keyword):
                    self.assertIsNotNone(contract.compatible_keywords)
                    if template.rampage_blockers is not None:
                        continue  # the numeric class admits its keyword alone
                    role_refused = {"defender"} if contract.role.value == "attacker" else set()
                    undecided = covered - {keyword} - contract.compatible_keywords - contract.excluded_keywords
                    self.assertEqual(undecided - role_refused, set())
                    self.assertLessEqual(contract.compatible_keywords, covered - {keyword})

    def test_haste_is_proven_by_the_attack_not_by_the_attacker_tapping(self) -> None:
        """Vigilance keeps an attacker untapped, so a haste case that asserted the tap failed every vigilant card."""
        for set_code, name in (("ALA", "Bull Cerodon"), ("APC", "Lightning Angel")):
            with self.subTest(card=name):
                path = ROOT / "fixtures/cards/sets" / set_code / "candidates.jsonl"
                card = next(json.loads(line) for line in path.read_text().splitlines()
                            if line and json.loads(line)["name"] == name)
                generated = classes.cases(ROOT, set_code, card)
                slug = classes.slugify(name)
                _, _, haste = generated[f"set.{set_code}.{slug}.haste"]
                _, _, vigilance = generated[f"set.{set_code}.{slug}.vigilance"]
                self.assertNotIn("tapped", haste)
                self.assertIn("A.attacks_declared = 1;", haste)
                self.assertIn("tapped = false", vigilance)

    def test_reach_is_proven_by_the_legal_block_whatever_else_the_blocker_prints(self) -> None:
        """The reach case once asserted its 0/20 flyer's survival, which Deadly Recluse's deathtouch broke (2X2,
        2026-09-24). A template asserts what its keyword produces, the legal block, and nothing about the prop."""
        path = ROOT / "fixtures/cards/sets/2X2/candidates.jsonl"
        rows = {json.loads(line)["name"]: json.loads(line) for line in path.read_text().splitlines() if line}
        generated = classes.cases(ROOT, "2X2", rows["Deadly Recluse"])
        self.assertEqual(sorted(generated), ["set.2X2.deadly-recluse", "set.2X2.deadly-recluse.deathtouch",
                                             "set.2X2.deadly-recluse.reach"])
        _, mtg, check = generated["set.2X2.deadly-recluse.reach"]
        self.assertIn('card "Deadly Recluse" as $reacher', mtg)
        self.assertEqual(check, "legal;\ncombat.present = false;\n")
        self.assertEqual(sorted(classes.cases(ROOT, "2X2", rows["Winged Coatl"])),
                         ["set.2X2.winged-coatl", "set.2X2.winged-coatl.deathtouch",
                          "set.2X2.winged-coatl.flash", "set.2X2.winged-coatl.flying"])

    def test_refresh_rewrites_stale_cases_and_refuses_uncovered_ones(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            stale, current = root / "a.haste.mtg", root / "b.haste.mtg"
            for path, text in ((stale, "old"), (current, "new")):
                path.write_text(text)
                path.with_suffix(".check").write_text(text)
            with patch.object(classes, "_generated", return_value=iter([(stale, ("new", "new check")),
                                                                        (current, ("new", "new"))])):
                self.assertEqual(classes.refresh(root), ["a.haste.mtg"])
            self.assertEqual(stale.with_suffix(".check").read_text(), "old\nnew check\n")
            with patch.object(classes, "_generated", return_value=iter([(stale, ("new", "new check")),
                                                                        (current, ("new", "new"))])):
                self.assertEqual(classes.stale(root), [])
            stale.with_suffix(".check").write_text("old\n")
            with patch.object(classes, "_generated", return_value=iter([(stale, ("new", "new check"))])):
                self.assertEqual(classes.stale(root), ["a.haste.mtg"])
            with patch.object(classes, "_generated", return_value=iter([(stale, None)])), \
                    self.assertRaisesRegex(ValueError, "no template covers"):
                classes.refresh(root)
            template = "legal;\ncombat.present = false;\n"
            survival = "legal;\n$flyer.zone = battlefield;\n$reacher.zone = battlefield;\n"
            self.assertEqual(classes._missing_check_lines(survival, template), [])
            self.assertEqual(classes._missing_check_lines(
                "legal;\n$flyer.zone = battlefield;\n", template), ["combat.present = false;"])

    def test_the_binder_reads_typed_facts_off_the_printed_face(self) -> None:
        templates = classes._templates()
        declared = {"colors": templates.parse_value("[green]"), "supertypes": templates.parse_value('["Legendary"]'),
                    "card_types": templates.parse_value('["Creature"]'), "subtypes": templates.parse_value('["Bear"]'),
                    "power": 2, "toughness": 2}
        kodama = creature(name="Kodama", type_line="Legendary Creature — Spirit", power="6", toughness="4",
                          colors=["G"], oracle_text="", keywords=[])
        self.assertEqual(classes.bind(classes.coverage(kodama), kodama, "foundation.x", declared),
                         {"card_types": '["Creature"]', "colors": "[green]", "power": 6, "subtypes": '["Spirit"]',
                          "supertypes": '["Legendary"]', "toughness": 4})
        land = creature(name="Seat", type_line="Artifact Land", power=None, toughness=None, colors=[],
                        oracle_text="{T}: Add {U}.", keywords=[])
        found = classes.coverage(land)
        self.assertEqual(classes.bind(found, land, "foundation.x", declared),
                         {"card_types": '["Artifact", "Land"]', "colors": "[]", "power": "none", "subtypes": "[]",
                          "supertypes": "none", "toughness": "none"})
        mana_template = found.templates[0][1]
        self.assertEqual(classes.bind(found, land, mana_template, {"color": templates.Word("green")}), {"color": "blue"})
        pumper = creature(name="Test Drake", type_line="Creature — Minotaur", power="2", toughness="3", colors=["R"],
                          oracle_text="{1}{R}: Test Drake gets +2/+0 until end of turn.", keywords=[])
        found = classes.coverage(pumper)
        template_id = found.templates[0][1]
        text = "card @pumper as $pumper { }\nA activate $pumper ability printed 1;\nA activate $pumper ability printed 1;\n"
        self.assertEqual(
            classes.bind(found, pumper, template_id, {"pool": templates.parse_value("{ green: 2 }"), "position": 1,
                                                      "power_change": 1, "toughness_change": 1, "power": 2,
                                                      "toughness": 2}, text, "pumper"),
            {"pool": "{ red: 2, colorless: 2 }", "position": 1, "power": 2, "power_change": 2, "toughness": 3,
             "toughness_change": 0})
        self.assertEqual(classes.bind(found, pumper, template_id, {"pool": templates.parse_value("{ green: 1 }")},
                                      "card @pumper as $pumper { }\nA activate $pumper ability printed 1;\n", "pumper"),
                         {"pool": "{ red: 1, colorless: 1 }"})
        changeling = creature(name="Shapeshifter", type_line="Creature — Shapeshifter", oracle_text="Changeling",
                              keywords=["Changeling"])
        subtypes = classes.bind(classes.coverage(changeling), changeling, "foundation.x",
                                {"subtypes": templates.parse_value("[]")})["subtypes"]
        self.assertIn('"Shapeshifter"', subtypes)
        self.assertGreater(subtypes.count(","), 100)
        with self.assertRaisesRegex(ValueError, "declares power as a word"):
            classes.bind(classes.coverage(kodama), kodama, "foundation.x", {"power": templates.Word("two")})
        with self.assertRaisesRegex(ValueError, "no printed fact"):
            classes.bind(classes.coverage(kodama), kodama, "foundation.x", {"loyalty": 3})
        with self.assertRaisesRegex(ValueError, "pool"):
            classes.bind(classes.coverage(kodama), kodama, "foundation.x", {"pool": templates.parse_value("{}")})

    def test_shape_cards_run_their_templates_as_typed_instances(self) -> None:
        """Each shape template's placeholders say what its derivation says, so the binder lists an instance and the
        generator writes no file for it; the characteristics case is an instance of the printed-face template."""
        expected = {
            ("AKH", "Minotaur Sureshot", "activated-pump"): {"pool": "{ red: 1, colorless: 1 }", "position": 2,
                                                              "power": 2, "power_change": 1, "toughness": 3,
                                                              "toughness_change": 0},
            ("BRC", "Ancient Den", "activated-tap-mana"): {"color": "white", "consumer": '"Suntail Hawk"',
                                                            "consumer_extra": 0},
            ("ECL", "Sun-Dappled Celebrant", "convoke"): {"pool": "{ white: 2, green: 3 }"},
            ("BOK", "Shuko", "equip-pump"): {"pool": "{}", "power_change": 1, "toughness_change": 0},
        }
        for (code, name, suffix), bindings in expected.items():
            with self.subTest(card=name):
                card = classes.candidate(ROOT, code, name)
                generated = classes.cases(ROOT, code, card)
                listed = classes.instances(ROOT, code, card, generated)
                own = f"set.{code}.{classes.slugify(name)}"
                self.assertEqual(listed[f"{own}.{suffix}"]["bindings"], bindings)
                self.assertEqual(set(generated), set(listed))
                self.assertEqual(listed[own]["template"], "foundation.characteristics.printed_face")

    def test_the_characteristics_templates_run_standalone(self) -> None:
        for stem, expected in (
                ("printed-face", '$card.supertypes = ["Legendary"];'),
                ("printed-spell-face", '$card.subtypes = ["Arcane"];')):
            path = ROOT / "compliance/cases/foundation/00-characteristics" / f"{stem}.mtg"
            mtg, check = classes.template_text(path)
            self.assertIn("compliance = 3;", mtg)
            self.assertIn(expected, check)
            self.assertNotIn("%{", mtg + check)

    def test_committed_generated_cases_are_current(self) -> None:
        self.assertEqual(classes.stale(ROOT), [])

    def test_committed_template_instances_are_current(self) -> None:
        self.assertEqual(classes.drifted(ROOT), [])


if __name__ == "__main__":
    unittest.main()
