"""Landwalk proposals bind the real matching basic land."""

import json
import unittest

import oracle_ast_template_pilot as pilot
from mtg_compliance import template


class LandwalkBindingTests(unittest.TestCase):
    def test_each_basic_subtype_binds_its_matching_land(self):
        for subtype in ("Plains", "Island", "Swamp", "Mountain", "Forest"):
            with self.subTest(subtype=subtype):
                card = {"characteristics": {"card_types": ["Creature"], "power_toughness": [2, 2]},
                        "abilities": [{"kind": "Keyword", "args": {"kind": "Landwalk", "args": {
                            "kind": "Subtype", "args": subtype}}}]}
                rows = pilot.landwalk_instances(card, {"set": "TST", "name": "Subject"})
                self.assertEqual(len(rows), 2)
                for row in rows:
                    self.assertEqual(row["bindings"]["land_types"], f"[{subtype}]")
                    self.assertEqual(template.parse_binding(row["bindings"]["land_card"]), subtype)


if __name__ == "__main__":
    unittest.main()
