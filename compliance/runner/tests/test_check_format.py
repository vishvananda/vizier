from pathlib import Path
import unittest
from unittest.mock import patch
from mtg_compliance import check_format

from mtg_compliance.check_format import (
    deserialize_check,
    deserialize_observation,
    serialize_check,
)
from mtg_compliance.expectation import compare_case_result
from mtg_compliance.messages import (
    ComparePredicate,
    FactFamily,
    FactKind,
    PresencePredicate,
)
from mtg_compliance.syntax import Limits, SyntaxFailure


ROOT = Path(__file__).resolve().parents[2]


class CheckFormatTests(unittest.TestCase):
    def test_deterministic_generated_object_alias_is_available_to_checks(self) -> None:
        for alias, zone in (("created_token_1", "battlefield"), ("created_conjured_1", "A.hand")):
            with self.subTest(alias=alias):
                expected = deserialize_check(
                    f"legal; ${alias}.zone = {zone};".encode(),
                    "generated-object.check",
                    aliases=set(),
                )
                self.assertEqual(expected.final_assertions[0].fact.subject, alias)

    def test_generated_ability_alias_in_fact_and_ordered_stack_round_trips(self) -> None:
        source = (
            b"legal;\n"
            b"$created_ability_1.controller = B;\n"
            b"stack.objects = [$spell, $created_ability_1, $created_ability_12];\n"
        )
        expected = deserialize_check(source, "ability.check", aliases={"spell"})
        controller, stack = expected.final_assertions
        self.assertEqual(controller.fact.family, FactFamily.OBJECT)
        self.assertEqual(controller.fact.kind, FactKind.OBJECT_CONTROLLER)
        self.assertEqual(controller.fact.subject, "created_ability_1")
        self.assertEqual(controller.expected.value, "B")
        self.assertEqual(stack.fact.kind, FactKind.STACK_OBJECTS)
        items, ordered = stack.expected.value
        self.assertTrue(ordered)
        self.assertEqual([item.value for item in items], [
            "spell", "created_ability_1", "created_ability_12"
        ])
        self.assertEqual(serialize_check(expected), source)

    def test_generated_ability_alias_rejects_noncanonical_and_unknown_names(self) -> None:
        for alias in (
            "created_ability_0", "created_ability_01", "created_ability_00",
            "created_ability", "created_ability_x", "created_abilities_1",
            "created_ability_extra_1", "unknown_1",
        ):
            for check in (
                f"legal; ${alias}.controller = B;",
                f"legal; stack.objects = [${alias}];",
            ):
                with self.subTest(alias=alias, check=check), self.assertRaisesRegex(
                    SyntaxFailure, "unknown object alias"
                ):
                    deserialize_check(check.encode(), "bad-ability.check", aliases=set())

    def test_materialized_component_aliases_use_positive_canonical_ordinals(self) -> None:
        expected = deserialize_check(
            b'legal; $materialized_component_1.definition = "Grizzly Bears";\n'
            b'$materialized_component_1.zone = A.hand;\n'
            b'$materialized_component_1.owner = A;\n',
            "component.check",
            aliases=set(),
        )
        self.assertEqual(len(expected.final_assertions), 3)
        for assertion in expected.final_assertions:
            self.assertEqual(assertion.fact.subject, "materialized_component_1")
        for alias in (
            "materialized_component_0", "materialized_component_01",
            "materialized_component", "materialized_component_x", "materialized_1",
            "created_token_0", "created_token_01",
            "created_conjured_0", "created_conjured_01",
        ):
            with self.subTest(alias=alias), self.assertRaisesRegex(SyntaxFailure, "unknown object alias"):
                deserialize_check(
                    f"legal; ${alias}.zone = A.hand;".encode(), "bad-component.check", aliases=set()
                )

    def test_bolt_check_round_trips(self) -> None:
        source = b"""\
legal;
A.life = 17;
$bolt.zone = B.graveyard;
stack.objects = [];
"""
        expected = deserialize_check(
            source,
            "bolt.check",
            aliases={"bolt"},
        )
        self.assertEqual(len(expected.final_assertions), 3)
        life, zone, stack = expected.final_assertions
        self.assertIsInstance(life, ComparePredicate)
        self.assertEqual(life.fact.family, FactFamily.PLAYER)
        self.assertEqual(life.fact.kind, FactKind.PLAYER_LIFE)
        self.assertEqual(life.expected.value, 17)
        self.assertIsInstance(zone, ComparePredicate)
        self.assertEqual(zone.fact.kind, FactKind.OBJECT_ZONE)
        self.assertEqual(zone.expected.value.player, "B")
        self.assertIsInstance(stack, PresencePredicate)
        self.assertEqual(serialize_check(expected), source)

    def test_current_enum_and_list_forms_are_typed(self) -> None:
        expected = deserialize_check(
            b"""\
legal;
$target.colors = [red, blue];
$target.role = permanent;
turn.upcoming_players = [B, A];
result.ended = true;
result.reason = empty_library;
result.B = loss;
""",
            "typed.check",
            aliases={"target"},
        )
        values = [predicate.expected for predicate in expected.final_assertions]
        self.assertEqual(values[0].kind, "list")
        self.assertEqual(values[0].value[1], False)
        self.assertEqual(values[0].value[0][0].value, "COLOR_RED")
        self.assertEqual(values[1].value, "OBJECT_ROLE_PERMANENT")
        self.assertEqual(values[2].value[1], True)
        self.assertEqual(values[4].value, ("MATCH_END_REASON_KIND_EMPTY_LIBRARY", None))
        self.assertEqual(values[5].value, "PLAYER_RESULT_KIND_LOSS")

    def test_counter_checks_are_typed_and_round_trip(self) -> None:
        source = b'legal;\nA.counter["poison"] = 2;\n$target.counter["mire"] = 1;\n'
        expected = deserialize_check(source, "counters.check", aliases={"target"})
        player, object_ = expected.final_assertions
        self.assertEqual(player.fact.kind, FactKind.PLAYER_COUNTER)
        self.assertEqual((player.fact.subject, player.fact.key), ("A", "poison"))
        self.assertEqual(object_.fact.kind, FactKind.OBJECT_COUNTER)
        self.assertEqual((object_.fact.subject, object_.fact.key), ("target", "mire"))
        self.assertEqual(serialize_check(expected), source)

    def test_unordered_color_check_ignores_observation_order(self) -> None:
        expected = deserialize_check(
            b"legal; $target.colors = [red, blue];",
            "colors.check",
            aliases={"target"},
        )
        output = (
            ROOT / "spec" / "vectors" / "valid" / "observation.mtgobs"
        ).read_bytes().replace(
            b"turn.number = 1;",
            b"$target.colors = [blue, red];\nturn.number = 1;",
        )
        self.assertEqual(compare_case_result(expected, 0, output), [])

    def test_illegal_check_has_no_assertions(self) -> None:
        expected = deserialize_check(b"illegal;\n", "illegal.check")
        self.assertEqual(expected.final_assertions, ())

    def test_rejects_semantic_and_structural_errors(self) -> None:
        invalid = {
            "empty legal": b"legal;",
            "illegal assertions": b"illegal; A.life = 20;",
            "duplicate": b"legal; A.life = 20; A.life = 19;",
            "unknown path": b"legal; A.lives = 20;",
            "unknown alias": b"legal; $missing.zone = battlefield;",
            "wrong type": b"legal; A.life = true;",
            "unknown enum": b"legal; result.A = victory;",
            "missing semicolon": b"legal; A.life = 20",
        }
        for name, source in invalid.items():
            with self.subTest(name=name), self.assertRaises(SyntaxFailure):
                deserialize_check(source, f"{name}.check", aliases=set())

    def test_failure_reports_line_and_column(self) -> None:
        with self.assertRaisesRegex(SyntaxFailure, r"failure.check:2:10"):
            deserialize_check(b"legal;\nA.life = nope;\n", "failure.check")

    def test_statement_and_list_limits_are_enforced(self) -> None:
        with self.assertRaisesRegex(SyntaxFailure, "statement count"):
            deserialize_check(
                b"legal; A.life = 17;",
                "statements.check",
                limits=Limits(statements=1),
            )
        with self.assertRaisesRegex(SyntaxFailure, "list item count"):
            deserialize_check(
                b"legal; turn.upcoming_players = [A, B];",
                "list.check",
                limits=Limits(list_items=1),
            )

    def test_valid_vector_is_accepted(self) -> None:
        path = ROOT / "spec" / "vectors" / "valid" / "legal.check"
        expected = deserialize_check(path.read_bytes(), str(path))
        self.assertEqual(len(expected.final_assertions), 2)

    def test_complete_observation_vector_is_typed(self) -> None:
        path = ROOT / "spec" / "vectors" / "valid" / "observation.mtgobs"
        observed = deserialize_observation(path.read_bytes(), str(path))
        self.assertGreater(len(observed.facts), 20)
        self.assertEqual(observed.action_outcomes[0].index, 0)
        self.assertEqual(observed.action_outcomes[0].result, "ACTION_RESULT_COMMITTED")

    def test_canonical_observation_uses_the_fast_path(self) -> None:
        path = ROOT / "spec" / "vectors" / "valid" / "observation.mtgobs"
        with patch(
            "mtg_compliance.check_format.lex",
            side_effect=AssertionError("canonical observation fell back to the general lexer"),
        ):
            observed = deserialize_observation(path.read_bytes(), str(path))
        self.assertGreater(len(observed.facts), 20)

    def test_cached_path_specs_match_uncached_and_complete_reference_results(self) -> None:
        path = ROOT / "spec/vectors/valid/observation.mtgobs"
        source = path.read_bytes()
        check_format._cached_observation_spec.cache_clear()
        first = deserialize_observation(source, "first.mtgobs")
        with patch(
            "mtg_compliance.check_format._parse_observation_spec",
            side_effect=AssertionError("cached path reparsed"),
        ):
            self.assertEqual(first, deserialize_observation(source, "second.mtgobs"))
        with patch("mtg_compliance.check_format._deserialize_canonical_observation", return_value=None):
            self.assertEqual(first, deserialize_observation(source, "reference.mtgobs"))
        for line in source.decode().splitlines()[2:]:
            key = line.partition(" = ")[0]
            self.assertEqual(check_format._fast_observation_spec(key), check_format._parse_observation_spec(key))

    def test_cached_specs_do_not_cache_values_completeness_or_limits(self) -> None:
        source = (ROOT / "spec/vectors/valid/observation.mtgobs").read_bytes()
        first = deserialize_observation(source, "first.mtgobs")
        changed = deserialize_observation(source.replace(b"A.life = 20;", b"A.life = 7;"), "changed.mtgobs")
        self.assertNotEqual(first.facts, changed.facts)
        for invalid in (
            source.replace(b"A.life = 20;", b"A.life = nope;"),
            source.replace(b"A.life = 20;", b""),
            source + b"A.life = 20;\n",
        ):
            with self.subTest(invalid=invalid[-40:]), self.assertRaises(SyntaxFailure):
                deserialize_observation(invalid, "invalid.mtgobs")
        with self.assertRaises(SyntaxFailure):
            deserialize_observation(source, "bounded.mtgobs", Limits(statements=2))

    def test_path_cache_bounds_keys_and_entries_without_rejecting_long_names(self) -> None:
        cache = check_format._cached_observation_spec
        cache.cache_clear()
        for number in range(4_100):
            key = f"$object_{number}.owner"
            self.assertEqual(check_format._fast_observation_spec(key), check_format._parse_observation_spec(key))
        self.assertEqual(cache.cache_info().currsize, 4_096)
        before = cache.cache_info()
        key = "$" + "a" * 300 + ".owner"
        self.assertEqual(check_format._fast_observation_spec(key), check_format._parse_observation_spec(key))
        self.assertIsNotNone(check_format._fast_observation_spec(key))
        self.assertEqual(cache.cache_info(), before)
        cache.cache_clear()

    def test_departed_turn_observation_has_no_active_player(self) -> None:
        path = ROOT / "spec" / "vectors" / "valid" / "observation.mtgobs"
        source = b"\n".join(
            line for line in path.read_bytes().splitlines()
            if not line.startswith(b"turn.active_player =")
        )
        observed = deserialize_observation(source, "departed-turn.mtgobs")
        self.assertFalse(any(
            reference.kind is FactKind.TURN_ACTIVE_PLAYER
            for reference in observed.facts
        ))
        check = b"legal;\nturn.active_player = absent;\n"
        expected = deserialize_check(check, "departed-turn.check")
        self.assertEqual(serialize_check(expected), check)
        self.assertEqual(compare_case_result(expected, 0, source), [])
        self.assertTrue(compare_case_result(expected, 0, path.read_bytes()))
        with self.assertRaisesRegex(SyntaxFailure, "complete observation omitted"):
            deserialize_observation(source.replace(b"turn.number = 1;", b""), "missing-turn.mtgobs")

    def test_observation_player_and_object_counters_are_typed(self) -> None:
        path = ROOT / "spec" / "vectors" / "valid" / "observation.mtgobs"
        source = path.read_bytes().replace(
            b"A.lands_played = 0;",
            b'A.counter["poison"] = 2;\nA.lands_played = 0;',
        ).replace(
            b"battlefield.objects = [];",
            b"battlefield.objects = [$target];\n"
            b'$target.owner = A;\n$target.zone = battlefield;\n'
            b"$target.role = permanent;\n$target.tapped = false;\n"
            b"$target.phased_out = false;\n$target.controlled_since = 1;\n"
            b'$target.damage = 0;\n$target.components = [];\n$target.counter["+1/+1"] = 3;',
        )
        observed = deserialize_observation(source, "counters.mtgobs")
        player = next(
            reference
            for reference in observed.facts
            if reference.kind is FactKind.PLAYER_COUNTER
        )
        object_ = next(
            reference
            for reference in observed.facts
            if reference.kind is FactKind.OBJECT_COUNTER
        )
        self.assertEqual((player.subject, player.key), ("A", "poison"))
        self.assertEqual((object_.subject, object_.key), ("target", "+1/+1"))
        self.assertEqual(observed.facts[player].value, 2)
        self.assertEqual(observed.facts[object_].value, 3)

    def test_unlimited_copies_is_a_typed_boolean_object_fact(self) -> None:
        expected = deserialize_check(
            b"legal;\n$subject.unlimited_copies = true;\n$ordinary.unlimited_copies = false;\n",
            "deck-copies.check", aliases={"subject", "ordinary"},
        )
        facts = [assertion.fact for assertion in expected.final_assertions]
        self.assertEqual({fact.kind for fact in facts}, {FactKind.OBJECT_UNLIMITED_COPIES})
        self.assertEqual({fact.family for fact in facts}, {FactFamily.OBJECT})

    def test_commander_eligibility_is_a_typed_boolean_object_fact(self) -> None:
        """The commander foundation (Freyalise, batch cf9068b6, 2026-10-16) proves "can be your commander" with
        positive and negative object assertions; the runner refused the field."""
        expected = deserialize_check(
            b"legal;\n$leader.can_be_commander = true;\n$walker.can_be_commander = false;\n",
            "commander.check",
            aliases={"leader", "walker"},
        )
        facts = {assertion.fact.subject: assertion for assertion in expected.final_assertions}
        self.assertEqual({fact.fact.kind for fact in facts.values()}, {FactKind.OBJECT_CAN_BE_COMMANDER})
        self.assertEqual({fact.fact.family for fact in facts.values()}, {FactFamily.OBJECT})

    def test_observation_rejects_legacy_json_and_duplicate_facts(self) -> None:
        with self.assertRaisesRegex(SyntaxFailure, "expected observation header"):
            deserialize_observation(b'{"schemaVersion": 1}', "legacy.mtgobs")
        path = ROOT / "spec" / "vectors" / "valid" / "observation.mtgobs"
        duplicate = path.read_bytes().replace(
            b"A.life = 20;",
            b"A.life = 20;\nA.life = 20;",
        )
        with self.assertRaisesRegex(SyntaxFailure, "duplicate observation fact"):
            deserialize_observation(duplicate, "duplicate.mtgobs")


if __name__ == "__main__":
    unittest.main()
