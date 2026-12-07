"""Real-card helpers keep pilot bindings synchronized with fixture operations."""

import unittest
from unittest.mock import patch

import oracle_ast_template_pilot as pilot
from mtg_compliance import template


class RealHelperBindingsTests(unittest.TestCase):
    def test_bounded_recruitment_binds_printed_cards_on_both_sides_of_the_limit(self):
        ability = {"cost": {"parts": []}, "body": {"instructions": []}}
        source = {"set": "MMQ", "name": "Cateran Brute", "oracle_text": "printed"}
        with patch.object(pilot, "printed_abilities", return_value=[{}]), \
                patch.object(pilot, "unannounced_activation", return_value=ability), \
                patch.object(pilot, "fixed_activation_mana_and_tap", return_value=("{ colorless: 2 }", True)), \
                patch.object(pilot, "bounded_recruitment_choice", return_value=("Mercenary", 2)) as choice:
            inclusive, too_expensive = pilot.bounded_recruitment_instances({}, source)
            self.assertEqual(template.parse_binding(inclusive["bindings"]["chosen"]), "Woodland Changeling")
            self.assertEqual(template.parse_binding(too_expensive["bindings"]["other"]), "Woodland Changeling")
            self.assertEqual(template.parse_binding(too_expensive["bindings"]["chosen"]), "Ghostly Changeling")

            choice.return_value = ("Rebel", 5)
            inclusive, = pilot.bounded_recruitment_instances({}, source)
            self.assertEqual(template.parse_binding(inclusive["bindings"]["chosen"]), "Changeling Hero")

    def test_morph_tax_pools_follow_printed_helper_costs(self):
        for tax in (1, 2, 4):
            amount = {"kind": "Integer", "args": tax}
            term = {"kind": "Term", "args": {"family": "ManaSymbol", "form": "ManaCostGeneric", "operands": [amount]}}
            cost = {"keyword": "Morph", "cards": {"kind": "Any"}, "per": None,
                    "first_each_turn": False, "change": {"Increase": term}}
            card = {"abilities": [{"kind": "Static", "args": {"kind": "Ordinary",
                    "affected": {"Players": {"kind": "All"}},
                    "changes": [{"kind": "PlayerRule", "args": {"KeywordCost": cost}}]}}]}
            rows = pilot.morph_cost_increase_instances(card, {"set": "TST", "name": "Taxer"})
            pools = {row["template"].rsplit(".", 1)[-1]: dict(template.parse_binding(row["bindings"]["pool"]).entries)
                     for row in rows if "pool" in row["bindings"]}
            self.assertEqual(pools["morph_cost_increase_rejects_underpayment"], {"colorless": 2 + tax, "blue": 1})
            self.assertEqual(pools["morph_cost_increase_megamorph"], {"colorless": 3 + tax, "blue": 1})
            self.assertEqual(pools["morph_cost_increase_megamorph_underpayment"], {"colorless": 2 + tax, "blue": 1})
            self.assertEqual(pools["morph_cost_increase_excludes_disguise"], {"colorless": 6, "red": 2})

    def test_sacrifice_rejection_binds_the_matching_real_card(self):
        additional = {"optional": False, "repetition": "Once", "cost": {"parts": [{}]}}
        card = {"abilities": [{"kind": "Casting", "args": {"AdditionalCost": additional}}, {}]}
        source = {"set": "TST", "name": "Spell"}
        for kind, name in (("Creature", "Grizzly Bears"), ("Land", "Forest")):
            with self.subTest(kind=kind), patch.object(pilot, "battlefield_sacrifice_type", return_value=kind), \
                    patch.object(pilot, "derive", return_value=(
                        "foundation.effects.spell_damage_any_target_damages_player",
                        {"amount": 3, "pool": "{ red: 1 }"})):
                rows = pilot.sacrifice_damage_instances(card, source)
                row = next(row for row in rows if row["template"].endswith("rejects_foreign_controller"))
                self.assertEqual(row["bindings"]["payment_type"], kind.lower())
                self.assertEqual(template.parse_binding(row["bindings"]["payment_card"]), name)

    def test_three_mana_combinations_bind_one_pip_consumers(self):
        forest = {"kind": "Zone", "args": {"scope": {"Shared": "Battlefield"}, "kind": "Permanent",
                                              "filter": {"kind": "Subtype", "args": "Forest"}}}
        payment = ["TapSymbol", {"Sacrifice": {"choose": {"Exactly": {"kind": "Constant", "args": 1}},
                                                "objects": forest}}]
        source = {"set": "TST", "name": "Lumberjack", "oracle_text": "printed"}
        choices = [{"Amount": {"amount": {"kind": "Constant", "args": 1}, "color": color}}
                   for color in ("Red", "Green")]
        def operation(amount):
            return {"kind": "AddMana", "args": {"players": pilot.ABILITY_CONTROLLER, "restriction": None,
                    "mana": {"Repeat": {"choice": "EachUnit", "amount": {"kind": "Constant", "args": amount},
                                        "production": {"ChooseOne": choices}}}}}
        for amount in (3, 4):
            with self.subTest(amount=amount), patch.object(pilot, "printed_abilities", return_value=[{}]), \
                    patch.object(pilot, "activation_effect", return_value=(payment, False, operation(amount))):
                rows = pilot.sacrifice_mana_combination_instances({}, source)
            if amount == 4:
                self.assertEqual(rows, [])
                continue
            self.assertEqual(len(rows), 2)
            self.assertEqual([row["bindings"]["mode"] for row in rows], [2, 3])
            for row in rows:
                bindings = row["bindings"]
                names = [template.parse_binding(bindings[f"payment_{word}"])
                         for word in ("one", "two", "three")]
                self.assertEqual(names.count("Raging Goblin"), bindings["first_count"])
                self.assertEqual(names.count("Elvish Mystic"), bindings["second_count"])

    def test_shield_binds_mana_for_variable_fireball(self):
        source = {"set": "TST", "name": "Shield"}
        for amount in (3, 7):
            with self.subTest(amount=amount):
                replacement = {
                    "duration": "EndOfTurn", "body": {"instructions": [{"kind": "Effect", "args": {
                        "operation": {"kind": "ModifyEvent", "args": {"change": "PreventDamage"}}}}]},
                    "event": {"Damage": {"grouping": "SourceRecipient", "subject": "Recipient",
                        "source_kind": "Any", "sources": {"kind": "Any"}, "kind": "Any",
                        "recipients": {"Target": {"slot": 0, "index": 0}}}},
                    "limit": {"TotalDamage": {"kind": "Constant", "args": amount}},
                }
                card = {"characteristics": {"card_types": ["Instant"], "mana_cost": [{"Color": "White"}]}}
                with patch.object(pilot, "sole_spell_effect", return_value=([],
                        {"kind": "CreateReplacement", "args": replacement})), \
                     patch.object(pilot, "one_fixed_target", return_value={"kind": "DamageRecipient", "filter": {"kind": "Any"}}):
                    [row] = pilot.prevention_instances(card, source)
                self.assertEqual(row["bindings"]["amount"], amount)
                self.assertEqual(dict(template.parse_binding(row["bindings"]["pool"]).entries),
                                 {"white": 1, "red": 1, "colorless": amount})


if __name__ == "__main__":
    unittest.main()
