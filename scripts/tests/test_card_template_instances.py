import json
from pathlib import Path
import sys
import tomllib
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_set
import card_support
import card_template_instances as instances

ROOT = Path(__file__).resolve().parents[2]
EXALTED = "foundation.combat.exalted_strengthens_other_attacker"


def record(**changes) -> dict:
    value = {"schema": 2, "name": "Court Archers", "oracle_id": "cc1cb63e-5811-44ab-af50-37a96f79fc78",
             "collector_numbers": ["162"], "import_status": "compiled", "verification_status": "verified",
             "foundation_cases": [EXALTED], "set_cases": ["set.ALA.court-archers", "set.ALA.court-archers.exalted"],
             "instances": [{"case_id": "set.ALA.court-archers.exalted", "template": EXALTED, "bindings": {}}]}
    value.update(changes)
    return value


class TemplateInstanceTests(unittest.TestCase):
    def test_records_derive_the_manifest_the_runner_reads(self) -> None:
        values = instances.entries([record(), record(name="Other", instances=[
            {"case_id": "set.ALA.court-archers", "template": EXALTED, "bindings": {"bonus": 2}}])])
        self.assertEqual([entry["id"] for entry in values], ["set.ALA.court-archers", "set.ALA.court-archers.exalted"])
        parsed = tomllib.loads(instances.render("ALA", values))["instance"]
        self.assertEqual(parsed, [{"id": "set.ALA.court-archers", "card": "Other", "template": EXALTED,
                                   "bindings": {"bonus": 2}},
                                  {"id": "set.ALA.court-archers.exalted", "card": "Court Archers",
                                   "template": EXALTED}])

    def test_typed_bindings_render_as_toml_strings_of_their_spelling(self) -> None:
        typed = {"card_types": '["Creature"]', "colors": "[green]", "power": 6, "pool": "{ red: 1, colorless: 1 }",
                 "supertypes": "none", "name_like": '["Lim-D\u00fbl\'s \\"Guard\\""]'}
        values = instances.entries([record(instances=[
            {"case_id": "set.ALA.court-archers", "template": EXALTED, "bindings": typed}])])
        parsed = tomllib.loads(instances.render("ALA", values))["instance"]
        self.assertEqual(parsed[0]["bindings"], typed)

    def test_support_records_validate_their_instances(self) -> None:
        cards = ROOT / "fixtures/card-support/ALA/cards"
        path = card_support.shard_path(record()["oracle_id"], cards)
        card_support.validate_record(record(), path, cards)
        without = record()
        del without["instances"]
        card_support.validate_record(without, path, cards)
        exalted = record()["instances"][0]
        card_support.validate_record(record(instances=[{**exalted, "bindings": {"color": "white", "power": "none"}}]),
                                     path, cards)
        for bad in ([], [{**exalted, "case_id": "foundation.x"}], [{**exalted, "bindings": {"bonus": True}}],
                    [{**exalted, "bindings": {"Bonus": 1}}], [{**exalted, "template": "set.ALA.x"}],
                    [exalted, exalted], [{**exalted, "extra": 1}], [{**exalted, "bindings": {"color": ""}}],
                    [{**exalted, "bindings": {"color": 1.5}}], [{**exalted, "bindings": {"color": ["white"]}}]):
            with self.subTest(bad=bad), self.assertRaisesRegex(ValueError, "instance"):
                card_support.validate_record(record(instances=bad), path, cards)

    def test_reprints_keep_their_own_instances(self) -> None:
        other = record(set_cases=["set.CON.court-archers"],
                       instances=[{"case_id": "set.CON.court-archers", "template": EXALTED, "bindings": {}}])
        facts = card_set.verification_facts([record(), other])
        self.assertEqual(facts["instances"], record()["instances"])
        self.assertNotIn("instances", card_set.verification_facts([{}, other]))

    def test_committed_support_records_carry_the_exalted_instances(self) -> None:
        found = [value for path in sorted((ROOT / "fixtures/card-support").glob("*/cards/*/*.json"))
                 for value in json.loads(path.read_text(encoding="utf-8")).get("instances", [])
                 if value["template"] == EXALTED]
        self.assertGreaterEqual(len(found), 8)


if __name__ == "__main__":
    unittest.main()
