"""The keyword templates added for first strike, trample, fear, landwalk, banding, flash and lifelink.

Each template is a foundation case whose generic subject a real card replaces. It is valid only when the case,
with any card its contract admits in that place, still depends on the keyword; `card_class_cases.py
mutations` runs each one without its keyword on the engine and requires a failure. These tests pin what can
be decided without the engine: which cards each contract admits and what the generated cases say.
"""

from __future__ import annotations

import json
from pathlib import Path
import tempfile
import unittest

from scripts import card_class_cases as classes

ROOT = Path(__file__).resolve().parents[2]
NEW = {
    "first strike": "foundation.combat.first_strike_blocker_survives_lethal_attacker",
    "trample": "foundation.combat.trample_reaches_player_after_blocker_leaves",
    "fear": "foundation.combat.fear_rejects_green_reach_blocker",
    "swampwalk": "foundation.combat.swampwalk_rejects_colorless_reach_blocker",
    "forestwalk": "foundation.combat.forestwalk_rejects_colorless_reach_blocker",
    "islandwalk": "foundation.combat.islandwalk_rejects_colorless_reach_blocker",
    "mountainwalk": "foundation.combat.mountainwalk_rejects_colorless_reach_blocker",
    "banding": "foundation.combat.banding_bands_with_nonbander",
    "flash": "foundation.casting.flash_creature_cast_on_opponents_turn",
    "lifelink": "foundation.combat.lifelink_gains_its_power_from_a_blocker",
}


def real(set_code: str, name: str) -> dict:
    return classes.candidate(ROOT, set_code, name)


def creature(text: str, keywords: list[str], power: str = "2", toughness: str = "2", **changes) -> dict:
    card = {"name": "Test Beast", "oracle_id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa", "layout": "normal",
            "type_line": "Creature — Beast", "power": power, "toughness": toughness, "colors": ["G"],
            "oracle_text": text, "keywords": keywords}
    return {**card, **changes}


class KeywordTemplateTests(unittest.TestCase):
    def test_each_new_keyword_has_its_template(self) -> None:
        templates = classes.proven_features.substitutable()
        for keyword, case_id in NEW.items():
            with self.subTest(keyword=keyword):
                self.assertEqual([template.case_id for template in templates[keyword]], [case_id])
                self.assertIsNotNone(templates[keyword][0].contract.compatible_keywords)

    def test_real_cards_with_different_stats_take_each_template(self) -> None:
        for (set_code, name), keywords in {
                ("10E", "Youthful Knight"): ["first-strike"],
                ("STH", "Wall of Razors"): ["defender", "first-strike"],
                ("7ED", "Razorfoot Griffin"): ["first-strike", "flying"],
                ("BNG", "Charging Badger"): ["trample"],
                ("FRF", "Pilgrim of the Fires"): ["first-strike", "trample"],
                ("10E", "Severed Legion"): ["fear"],
                ("10E", "Plague Beetle"): ["swampwalk"],
                ("10E", "Rushwood Dryad"): ["forestwalk"],
                ("PTK", "Zodiac Horse"): ["islandwalk"],
                ("10E", "Rock Badger"): ["mountainwalk"],
                ("WTH", "Benalish Infantry"): ["banding"],
                ("TSP", "Ashcoat Bear"): ["flash"],
                ("10E", "Benalish Knight"): ["first-strike", "flash"],
                ("JOU", "Cloaked Siren"): ["flash", "flying"],
                ("THB", "Riptide Turtle"): ["defender", "flash"],
                ("SOM", "Darksteel Sentinel"): ["flash", "indestructible", "vigilance"],
                ("SHM", "Plumeveil"): None,            # the fixture pool cannot pay a hybrid cost
                ("TLE", "Aardvark Sloth"): ["lifelink"],
                ("2X2", "Deadly Recluse"): ["deathtouch", "reach"],
                ("AER", "Gifted Aetherborn"): ["deathtouch", "lifelink"],
                ("C13", "Vampire Nighthawk"): ["deathtouch", "flying", "lifelink"],
                ("KLD", "Aerial Responder"): ["flying", "lifelink", "vigilance"],
                ("WAR", "Banehound"): ["haste", "lifelink"],
                ("STX", "Moldering Karok"): ["lifelink", "trample"],
                ("BLB", "Brightblade Stoat"): ["first-strike", "lifelink"]}.items():
            with self.subTest(card=name):
                card = real(set_code, name)
                found = classes.coverage(card)
                if keywords is None:
                    self.assertIsNone(found)
                    continue
                self.assertIsNotNone(found)
                self.assertEqual([suffix for suffix, _, _ in found.templates], keywords)
                generated = classes.cases(ROOT, set_code, card)
                for suffix in keywords:
                    _, mtg, check = generated[f"set.{set_code}.{classes.slugify(name)}.{suffix}"]
                    self.assertIn(f'card {json.dumps(name)} as $', mtg)
                    self.assertTrue(check.startswith("legal;") or check == "illegal;\n", check)

    def test_the_trample_case_expects_the_real_cards_power_in_damage(self) -> None:
        for power, life in (("1", 19), ("6", 14), ("19", 1)):
            card = creature("Trample", ["Trample"], power=power)
            _, _, check = classes.cases(ROOT, "XXX", card)["set.XXX.test-beast.trample"]
            self.assertIn(f"B.life = {life};", check)
        # A trampler with no power deals nothing, so it would pass without trample; twenty kills the player.
        for power in ("0", "20"):
            self.assertIsNone(classes.coverage(creature("Trample", ["Trample"], power=power)))

    def test_the_lifelink_case_expects_the_real_cards_power_in_life_gained(self) -> None:
        for power, life in (("1", 21), ("6", 26), ("19", 39)):
            card = creature("Lifelink", ["Lifelink"], power=power)
            _, mtg, check = classes.cases(ROOT, "XXX", card)["set.XXX.test-beast.lifelink"]
            # The controller's life is the keyword's outcome and the one assertion: the blocker's survival and
            # the defending player's life are the prop's, which deathtouch or trample on the card may change.
            self.assertEqual(check, f"legal;\nA.life = {life};\n")
            self.assertIn('card "Test Beast" as $lifelinker', mtg)
        # A lifelinker with no power gains nothing, so it would pass without lifelink; twenty and more could
        # kill the defending player once a deathtouch trampler assigns all but one damage to them.
        for power in ("0", "20"):
            self.assertIsNone(classes.coverage(creature("Lifelink", ["Lifelink"], power=power)))
        for keywords in (["Deathtouch", "Lifelink"], ["Lifelink", "Trample"], ["Deathtouch", "Lifelink", "Trample"]):
            found = classes.coverage(creature(", ".join(keywords), keywords, power="3"))
            self.assertEqual([suffix for suffix, _, _ in found.templates], [k.lower() for k in keywords], keywords)

    def test_the_flash_case_casts_the_real_card_from_hand_on_the_opponents_turn(self) -> None:
        card = creature("Flash", ["Flash"], power="0", toughness="5", colors=["U"])
        found = classes.coverage(card)
        self.assertEqual(found.templates, (("flash", NEW["flash"], "flasher"),))
        _, mtg, check = classes.cases(ROOT, "XXX", card)["set.XXX.test-beast.flash"]
        self.assertIn('card "Test Beast" as $flasher { owner = A; controller = A; zone = hand; }', mtg)
        self.assertIn("A cast $flasher;", mtg)
        self.assertIn("active = B;", mtg)
        self.assertNotIn("@flasher", mtg)
        self.assertEqual(check, "legal;\n$flasher.zone = battlefield;\nstack.objects = [];\n")
        # Casting is not attacking: a flash defender takes the template.
        self.assertIsNotNone(classes.coverage(creature("Defender, flash", ["Defender", "Flash"])))
        # The adapter refuses to choose a payment for a hybrid or Phyrexian symbol, and the pool has no
        # colorless mana; a lifelinker is placed, not cast, so its cost does not matter.
        for cost in ("{2}{G}", "{W}{W}{W}", "{6}", ""):
            self.assertIsNotNone(classes.coverage(creature("Flash", ["Flash"], mana_cost=cost)), cost)
        for cost in ("{4}{G/U}{G/U}", "{W/U}", "{1}{B/P}", "{C}{C}", "{X}{G}", "{S}"):
            self.assertIsNone(classes.coverage(creature("Flash", ["Flash"], mana_cost=cost)), cost)
            self.assertIsNotNone(classes.coverage(creature("Lifelink", ["Lifelink"], mana_cost=cost)), cost)

    def test_first_strike_needs_power_and_a_toughness_the_attacker_kills(self) -> None:
        self.assertIsNotNone(classes.coverage(creature("First strike", ["First strike"], power="1", toughness="20")))
        for power, toughness in (("0", "2"), ("2", "21")):
            self.assertIsNone(classes.coverage(creature("First strike", ["First strike"], power=power,
                                                        toughness=toughness)))

    def test_the_flying_attack_template_refuses_fear_and_blocking_takes_the_card(self) -> None:
        # A green ground blocker is also rejected by fear, so the attack case cannot prove flying for it.
        found = classes.coverage(creature("Flying, fear", ["Flying", "Fear"]))
        self.assertEqual(dict((suffix, case) for suffix, case, _ in found.templates)["flying"],
                         "foundation.combat.flying_defender_blocks_flying")
        self.assertIn("foundation.combat.flying_rejects_ground_blocker", found.proofs)

    def test_landwalk_drops_the_umbrella_keyword_the_source_adds(self) -> None:
        card = real("10E", "Plague Beetle")
        self.assertEqual(sorted(card["keywords"]), ["Landwalk", "Swampwalk"])
        self.assertEqual(classes.printed_keywords(card), ["swampwalk"])
        # The umbrella alone is not a printed walk.
        self.assertIsNone(classes.printed_keywords(creature("Landwalk", ["Landwalk"]) | {"oracle_text": "Swampwalk"}))
        self.assertIsNone(classes.coverage(creature("Plainswalk", ["Landwalk", "Plainswalk"])))
        self.assertIsNone(classes.coverage(creature("Desertwalk", ["Landwalk", "Desertwalk"])))

    def test_an_unlisted_keyword_keeps_a_card_out_of_the_template(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            policy = Path(directory) / "proven-features.json"
            value = json.loads((ROOT / "policy/proven-features.json").read_text())
            entry = next(entry for entry in value["features"] if entry["name"] == "fear")
            entry["subject_contract"]["compatible_keywords"].remove("haste")
            policy.write_text(json.dumps(value))
            card = creature("Fear, haste", ["Fear", "Haste"])
            self.assertIsNone(classes.coverage(card, policy))
            self.assertIsNotNone(classes.coverage(card))


class ContractSchemaTests(unittest.TestCase):
    def entry(self, **changes) -> dict:
        return {"name": "trample", "description": "trample", "keywords": ["Trample"], "proof": ["foundation.a"],
                "substitutable": True, "subject": "tramper",
                "subject_contract": {"role": "attacker", "minimum_power": 1, "compatible_keywords": []}, **changes}

    def test_template_rows_reject_unknown_bounds_keywords_and_damage(self) -> None:
        proven = classes.proven_features
        self.assertEqual(proven.entry_templates(self.entry(player_damage="B"))[0].player_damage, "B")
        self.assertEqual(proven.entry_templates(self.entry(life_gain="A"))[0].life_gain, "A")
        for changes in ({"player_damage": "A"},
                        {"life_gain": "B"},
                        {"life_gain": "A", "player_damage": "B"},
                        {"life_gain": "A", "subject_contract": {"role": "spell", "minimum_power": 1}},
                        {"life_gain": "A", "subject_contract": {"role": "attacker", "compatible_keywords": []}},
                        {"subject_contract": {"role": "caster"}},
                        {"player_damage": "B", "subject_contract": {"role": "blocker", "minimum_power": 1}},
                        {"player_damage": "B", "subject_contract": {"role": "attacker"}},
                        {"for_keywords": ["flying"]}, {"for_keywords": []},
                        {"subject_contract": {"role": "attacker", "minimum_power": "1"}},
                        {"subject_contract": {"role": "attacker", "compatible_keywords": ["Flying"]}},
                        {"subject_contract": {"role": "attacker", "compatible_keywords": ["fear"],
                                              "excluded_keywords": ["fear"]}}):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                proven.entry_templates(self.entry(**changes))
        with self.assertRaisesRegex(ValueError, "cannot declare a template"):
            proven.entry_templates(self.entry(substitutable=False, subject_contract=None, subject=None))

    def test_a_template_serves_only_its_named_keywords(self) -> None:
        templates = classes.proven_features.substitutable()
        self.assertEqual({template.case_id for keyword in ("swampwalk", "forestwalk", "islandwalk", "mountainwalk")
                          for template in templates[keyword]},
                         {NEW[keyword] for keyword in ("swampwalk", "forestwalk", "islandwalk", "mountainwalk")})
        # An entry's keyword with no template of its own gets none (desertwalk before its foundation).
        walk = {"name": "walk", "description": "walk", "keywords": ["Swampwalk", "Desertwalk"], "proof": ["a"],
                "substitutable": True, "subject": "walker", "for_keywords": ["swampwalk"],
                "subject_contract": {"role": "attacker", "compatible_keywords": []}}
        served = classes.proven_features.templates_of(classes.proven_features.decode({"schema": 2, "features": [walk]}))
        self.assertEqual(set(served), {"swampwalk"})


if __name__ == "__main__":
    unittest.main()

class PrintedShapeDefaultTests(unittest.TestCase):
    def test_printed_defaults_derive_and_bind_distinct_shapes(self) -> None:
        names = {'Kranioceros', 'Knight of the Skyward Eye', 'Venerable Monk', 'Lightning Blast',
                 'Bloodrock Cyclops'}
        cards = {card['name']: card for line in (ROOT / 'fixtures/cards/supported-playtest.jsonl').read_text().splitlines()
                 if (card := json.loads(line))['name'] in names}
        self.assertEqual(set(cards), names)
        index = classes.foundation_cases(ROOT)
        for name, card in cards.items():
            with self.subTest(card=name):
                # instances() independently compares bound v4 expansion with
                # the typed legacy derivation, including checks and face position.
                self.assertTrue(classes.instances(ROOT, 'TST', card, index=index))

    def test_printed_once_each_turn_shape_can_be_mutated(self) -> None:
        from scripts import card_class_mutation as mutation
        path = classes.foundation_cases(ROOT)['foundation.effects.self_pump_once_each_turn_rejects_second_activation']
        text, _ = classes.template_text(path)
        mutant = mutation.mutant(text, 'pumper', 'activated-pump', 'foundation.class_mutation.test',
                                 'self_pump_until_end_of_turn', 'once_each_turn')
        self.assertIn('activated self_pump_until_end_of_turn 3 3', mutant)
        self.assertNotIn('once_each_turn = true', mutant)
