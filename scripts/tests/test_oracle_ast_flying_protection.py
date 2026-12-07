"""Flying-protection candidates bind real blockers matching the printed color."""

import json
from pathlib import Path
import unittest

import oracle_ast_template_pilot as pilot
from mtg_compliance import template


ROOT = Path(__file__).resolve().parents[2]


class FlyingProtectionBindingTests(unittest.TestCase):
    def test_each_color_binds_an_admitted_flyer(self):
        rows = {row["name"]: row for row in map(json.loads, (
            ROOT / "fixtures/cards/supported-playtest.jsonl").read_text().splitlines())}
        color_codes = {"white": "W", "blue": "U", "black": "B", "red": "R", "green": "G"}
        for color, name in pilot.FLYING_PROTECTION_BLOCKERS.items():
            with self.subTest(color=color):
                card = {"characteristics": {"card_types": ["Creature"]}, "abilities": [
                    {"kind": "Keyword", "args": {"kind": "Flying"}},
                    {"kind": "Keyword", "args": {"kind": "Protection", "args": {
                        "Objects": {"kind": "Any", "filter": {"kind": "Color", "args": color.title()}}}}},
                ]}
                source = {"set": "TST", "name": "Subject"}
                [instance] = pilot.flying_protection_instances(card, source)
                self.assertEqual(instance["bindings"]["color"], color)
                self.assertEqual(template.parse_binding(instance["bindings"]["blocker"]), name)
                row = rows[name]
                self.assertEqual(row["colors"], [color_codes[color]])
                self.assertTrue(row["oracle_id"])
                self.assertEqual(row["oracle_text"].split(" (")[0], "Flying")
        self.assertEqual(set(pilot.FLYING_PROTECTION_BLOCKERS), set(color_codes))


if __name__ == "__main__":
    unittest.main()
