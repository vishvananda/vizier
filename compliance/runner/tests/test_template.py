import json
from pathlib import Path
import unittest

from mtg_compliance import template
from mtg_compliance.syntax import SyntaxFailure, parse_document


ROOT = Path(__file__).resolve().parents[2]
VECTORS = ROOT / "spec" / "vectors" / "templates"


def instance(value: dict) -> template.Instance:
    return template.Instance(value["case_id"], value["card"], tuple(value["tags"]), value["bindings"])


class TemplateTests(unittest.TestCase):
    def test_every_valid_vector_expands_to_its_recorded_cases(self) -> None:
        for name in ("subject-only", "parameters", "typed", "catalog-subject"):
            directory = VECTORS / name
            with self.subTest(vector=name):
                source = (directory / "input.mtg").read_text()
                check = (directory / "input.check").read_text()
                found = instance(json.loads((directory / "instance.json").read_text()))
                self.assertEqual(template.expand_input(source), (directory / "standalone.mtg").read_text())
                self.assertEqual(template.expand_check(check, source), (directory / "standalone.check").read_text())
                self.assertEqual(template.expand_input(source, found), (directory / "instance.mtg").read_text())
                self.assertEqual(template.expand_check(check, source, found),
                                 (directory / "instance.check").read_text())

    def test_every_invalid_vector_is_refused(self) -> None:
        paths = sorted((VECTORS / "invalid").glob("*.mtg"))
        self.assertEqual(len(paths), 14)
        for path in paths:
            with self.subTest(path=path.name), self.assertRaises(template.TemplateError):
                template.expand_input(path.read_text())
        entries = json.loads((VECTORS / "invalid" / "instances.json").read_text())
        self.assertEqual(len(entries), 4)
        for name, entry in entries.items():
            source = (VECTORS / "invalid" / entry["input"]).read_text()
            with self.subTest(instance=name), self.assertRaises(template.TemplateError):
                template.expand_input(source, instance(entry["instance"]))

    def test_placeholders_are_integer_sums_and_differences_over_declared_names(self) -> None:
        self.assertEqual(template.evaluate("bonus - -1 + 1", {"bonus": 3}), 5)
        for bad in ("bonus * 2", "bonus +", "+ bonus", "-bonus", "2 bonus", "", "missing"):
            with self.subTest(expression=bad), self.assertRaises(template.TemplateError):
                template.evaluate(bad, {"bonus": 1})

    def test_typed_values_parse_and_render_their_canonical_spelling(self) -> None:
        for spelling, canonical, kind in (("7", "7", "integer"), ("-2", "-2", "integer"), ("white", "white", "word"),
                                          ('"caf\u00e9"', '"caf\\u00e9"', "string"),
                                          ("[white,blue]", "[white, blue]", "list"),
                                          ('[ "Legendary" , bear ]', '["Legendary", bear]', "list"), ("[]", "[]", "list"),
                                          ("{white:1,colorless: 2}", "{ white: 1, colorless: 2 }", "map"), ("{ }", "{}", "map")):
            with self.subTest(spelling=spelling):
                value = template.parse_value(spelling)
                self.assertEqual(template.render(value), canonical)
                self.assertEqual(template.kind(value), kind)
                self.assertEqual(template.parse_value(template.render(value)), value)
        self.assertEqual(template.render(template.parse_value('["caf\\u00e9"]')), '["caf\\u00e9"]')
        for bad in ("none", "[white,]", "[white blue]", "{ white: a }", "{ white: 1, white: 2 }", "{ white }",
                    '"unterminated', '"\\ud800"', "a-b", '["open]', ""):
            with self.subTest(spelling=bad), self.assertRaises(template.TemplateError):
                template.parse_value(bad)
        self.assertIs(template.parse_binding("none"), template.ABSENT)
        self.assertEqual(template.parse_binding(3), 3)
        self.assertEqual(template.binding(template.ABSENT), "none")
        self.assertEqual(template.binding(template.parse_value("{ red: 1 }")), "{ red: 1 }")
        self.assertEqual(template.binding(4), 4)

    def test_an_absent_optional_placeholder_omits_its_whole_line(self) -> None:
        values = {"power": 2, "supertypes": template.parse_value('["Legendary"]'),
                  "pool": template.parse_value("{ green: 1 }")}
        text = "a;\n$c.power = %{power?};\n$c.supertypes = %{supertypes?};\n  mana A = %{pool};\nz = %{power + 1};\n"
        self.assertEqual(template.substitute(text, values),
                         'a;\n$c.power = 2;\n$c.supertypes = ["Legendary"];\n  mana A = { green: 1 };\nz = 3;\n')
        values.update(power=template.ABSENT, supertypes=template.ABSENT)
        text = ("a;\n$c.power = %{power?};\n$c.supertypes = %{supertypes?}; # %{not a placeholder}\n"
                "  mana A = %{pool};\nlast = %{power?}")
        self.assertEqual(template.substitute(text, values), "a;\n  mana A = { green: 1 };\n")
        for bad in ("%{power}", "%{power + 1}", "%{pool + 1}", "%{2 + power?}", "%{pool?}x%{power}", "%{missing?}"):
            with self.subTest(text=bad), self.assertRaises(template.TemplateError):
                template.substitute(bad, values)
        self.assertEqual(template.substitute("plain", {}), "plain")

    def test_a_template_parses_as_its_standalone_case(self) -> None:
        for name in ("parameters", "typed", "catalog-subject"):
            source = (VECTORS / name / "input.mtg").read_text()
            standalone = (VECTORS / name / "standalone.mtg").read_text()
            self.assertEqual(parse_document(source, "input").semantic(), parse_document(standalone, "input").semantic())
        with self.assertRaisesRegex(SyntaxFailure, "template: "):
            parse_document((VECTORS / "invalid" / "no-subject.mtg").read_text(), "input")


if __name__ == "__main__":
    unittest.main()
