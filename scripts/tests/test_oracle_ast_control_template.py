"""The source-control pilot expands its target classes to printed witnesses."""

import unittest
from unittest.mock import patch

import oracle_ast_template_pilot as pilot
from mtg_compliance import template


def control_activation(target_filter, mana=()):
    cost = [{"Mana": list(mana)}] if mana else []
    controller = {"kind": "AbilityController"}
    target = {
        **pilot.CREATURE_TARGET,
        "filter": target_filter,
        "chooser": None,
        "constraints": [],
        "count": {"Exactly": {"kind": "Constant", "args": 1}},
        "distribute": None,
        "players": None,
        "slot": 0,
    }
    operation = {
        "kind": "CreateContinuousEffect",
        "args": {
            "source": pilot.SOURCE,
            "affected": {"Objects": pilot.ONE_TARGET},
            "evaluation": "Snapshot",
            "changes": [{"kind": "SetController", "args": controller}],
            "duration": {
                "WhileControlled": {"object": pilot.SOURCE, "player": controller}
            },
        },
    }
    return {
        "kind": "Activated",
        "args": {
            "origin": "Ordinary",
            "limits": pilot.ordinary_activation_limits(),
            "cost": {"parts": [*cost, "TapSymbol"]},
            "announcement": {
                "targets": [target],
                "modes": None,
            },
            "body": {"instructions": [{"kind": "Effect", "args": {"operation": operation}}]},
        },
    }


class SourceControlWitnessTests(unittest.TestCase):
    def test_printed_artifact_and_subtype_bindings_keep_their_contract(self):
        text = (pilot.FOUNDATION / "control-while-source-controlled.mtg").read_text()
        parsed = template.parse(text)
        self.assertEqual(parsed.default_card, "Merieke Ri Berit")
        self.assertEqual(
            set(parsed.parameters),
            {"pool", "position", "target_types", "target_subtypes", "target_power", "target_toughness"},
        )

        aladdin = control_activation(
            {"kind": "CardType", "args": "Artifact"},
            ({"Generic": 1}, {"Color": "Red"}, {"Color": "Red"}),
        )
        thrull = control_activation({"kind": "Subtype", "args": "Thrull"})
        witnesses = [
            ("Aladdin", "ARN", [aladdin], 1, "[artifact]", "[]", "none"),
            ("Thrull Champion", "FEM", [{"kind": "Static", "args": {}}, thrull],
             2, "[creature]", '["Thrull"]', 2),
        ]
        for name, set_code, abilities, position, types, subtypes, stat in witnesses:
            with self.subTest(name=name), patch.object(pilot, "printed_abilities", return_value=abilities):
                card = {"characteristics": {"card_types": ["Creature"]}}
                source = {"name": name, "set": set_code, "oracle_text": "printed"}
                [row] = pilot.source_control_instances(card, source)
                self.assertEqual(row["bindings"]["position"], position)
                self.assertEqual(row["bindings"]["target_types"], types)
                self.assertEqual(row["bindings"]["target_subtypes"], subtypes)
                self.assertEqual(row["bindings"]["target_power"], stat)
                self.assertEqual(row["bindings"]["target_toughness"], stat)
                instance = template.Instance(row["id"], name, (f"set:{set_code}",), row["bindings"])
                expanded = template.expand_input(text, instance)
                self.assertIn('card "Universal Automaton" as $target', expanded)
                self.assertIn('card "Fire Whip" as $whip', expanded)
                self.assertIn('card "Seasinger" as $thief', expanded)
                self.assertNotIn("definitions {", expanded)


if __name__ == "__main__":
    unittest.main()
