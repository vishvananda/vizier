from __future__ import annotations

import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock


SCRIPT = Path(__file__).resolve().parents[1] / "check-card-scale-architecture.py"
SPEC = importlib.util.spec_from_file_location("vizier_card_scale_architecture", SCRIPT)
assert SPEC is not None and SPEC.loader is not None
architecture = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = architecture
SPEC.loader.exec_module(architecture)


def empty_inventory() -> dict:
    return {
        "native_operations": [],
        "runtime_card_debt": [],
        "restricted_native_callers": {},
        "inline_compiler_effect_tags": [],
        "compiler": {"card_shaped_metadata_keys": []},
        "versions": [],
    }


class CardScaleArchitectureTests(unittest.TestCase):
    def test_literal_operand_inventory_excludes_evaluator_and_constructors(self) -> None:
        decoder = """fn operand(program: &Program, input: Register) -> Option<i64> {
    program.operations.iter().find_map(|operation| match operation {
        Operation::ConstInt { out, value } if *out == input => Some(*value),
        _ => None,
    })
}
"""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            game = root / "crates/vizier-magic/src/game"
            game.mkdir(parents=True)
            (game / "evaluator_constant.rs").write_text(decoder)
            (game / "fixture_tests.rs").write_text(decoder)
            (game / "fixture.rs").write_text(
                "fn fixture() { let op = Operation::ConstInt { out, value: 1 }; }\n"
            )
            (game / "presence.rs").write_text(
                "fn presence() { match operation { Operation::ConstInt { .. } => true, _ => false } }\n"
                "// Operation::ConstBool { out, value } => Some(*value)\n"
            )
            nested = game / "resolution"
            nested.mkdir()
            (nested / "pending.rs").write_text(decoder)
            expected = "crates/vizier-magic/src/game/resolution/pending.rs::operand::ConstInt"
            self.assertEqual(architecture.runtime_literal_decoders(root), [expected])
            # A new evaluator-prefixed file cannot grant itself an exception.
            (game / "evaluator_shortcut.rs").write_text(decoder.replace("ConstInt", "ConstBool"))
            self.assertEqual(architecture.runtime_literal_decoders(root), [
                "crates/vizier-magic/src/game/evaluator_shortcut.rs::operand::ConstBool",
                expected,
            ])

    def test_literal_operand_ratchet_rejects_new_locations_not_only_growth(self) -> None:
        baseline = empty_inventory()
        baseline["runtime_literal_decoders"] = ["old::literal::ConstInt"]
        actual = empty_inventory()
        actual["runtime_literal_decoders"] = ["new::literal::ConstInt"]
        failures = architecture.validate(Path("."), baseline, actual, [], [], [])
        self.assertIn(
            "new runtime literal-operand decoder: new::literal::ConstInt", failures
        )
        actual["runtime_literal_decoders"] = []
        self.assertFalse(any("literal-operand" in item for item in architecture.validate(
            Path("."), baseline, actual, [], [], []
        )))

    def test_authoring_owners_reject_uncompiled_and_renamed_copies(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in ("AbilityAst", "EffectSpec"):
                path = root / architecture.MIDDLE_TIER_ENUMS[name][0]
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(f"pub enum {name} {{ Shared }}\n")
            runtime = root / "crates/vizier-content-magic/src"
            runtime.mkdir(parents=True)
            (runtime / "lib.rs").write_text("pub use model::*;\nmod model;\n")
            (runtime / "model.rs").write_text("pub enum RuntimeValue { Shared }\n")
            number = root / "crates/vizier-content-text/src/number.rs"
            number.parent.mkdir(parents=True, exist_ok=True)
            number.write_text("pub enum NumberExpr<V, X> { Variable(V), Extension(X) }\n")
            cost = root / "crates/vizier-content-text/src/cost.rs"
            cost.write_text("pub enum AdditionalCostSpec<S, X> { Sacrifice(S), Extension(X) }\n")
            effect = root / "crates/vizier-content-text/src/effect.rs"
            effect.write_text("pub enum EffectPrimitive<D, R> { Draw { count: D, recipient: R } }\n")
            mode = root / "crates/vizier-content-text/src/mode.rs"
            mode.write_text("pub struct ModeSpec<T> { pub effects: T }\npub struct ModeChoiceSpec<M> { pub modes: Vec<M> }\n")
            self.assertEqual(architecture.authoring_owner_failures(root), [])
            self.assertEqual(
                architecture.effect_variants(root, ["Primitive", "CounterTarget"]),
                ["CounterTarget", "Draw"],
            )
            for relative, declaration in [
                ("vizier-content-magic/src/ability_spec.rs", "pub enum EffectSpec { Old }"),
                ("vizier-content-magic/src/forgotten/number.rs", "pub enum NumberExpr { Old }"),
                ("vizier-content-magic-compiler/src/forgotten/cost.rs", "pub enum AdditionalCostSpec { Old }"),
                ("vizier-content-magic-compiler/src/forgotten/effect.rs", "pub enum EffectPrimitive { Old }"),
                ("vizier-content-magic-compiler/src/forgotten/mode.rs", "pub struct ModeSpec { old: u8 }"),
                ("vizier-rules/src/forgotten/choice.rs", "pub struct ModeChoiceSpec { old: u8 }"),
                ("vizier-content-magic-compiler/src/forgotten/copy.rs", "enum AbilityAst { Old }"),
                ("vizier-content-text/src/forgotten.rs", "enum AbilityAst<G: Vocabulary> { Old(G::Effect) }"),
                ("vizier-rules/src/copy.rs", "pub enum EffectSpec { Old }"),
                (
                    "vizier-content-magic-compiler/src/hash_program_ir.rs",
                    "pub(super) fn hash_action_kind(hash: &mut Hasher, kind: ActionKind) {}",
                ),
            ]:
                path = root / "crates" / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(declaration)
            failures = architecture.authoring_owner_failures(root)
            self.assertEqual(len(failures), 10)
            self.assertTrue(any("number.rs declares NumberExpr" in item for item in failures))
            self.assertTrue(any("cost.rs declares AdditionalCostSpec" in item for item in failures))
            self.assertTrue(any("effect.rs declares EffectPrimitive" in item for item in failures))
            self.assertTrue(any("mode.rs declares ModeSpec" in item for item in failures))
            self.assertTrue(any("choice.rs declares ModeChoiceSpec" in item for item in failures))
            self.assertTrue(any("ability_spec.rs declares EffectSpec" in item for item in failures))
            self.assertTrue(any("copy.rs declares AbilityAst" in item for item in failures))
            self.assertTrue(any("forgotten.rs declares AbilityAst" in item for item in failures))
            self.assertTrue(any("copy.rs declares EffectSpec" in item for item in failures))
            self.assertTrue(
                any("hash_program_ir.rs declares hash_action_kind" in item for item in failures)
            )

    def test_program_hash_owners_allow_shared_code_and_test_references(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            declaration = "pub fn hash_programs() {}\n"
            for relative in [
                "vizier-rules/src/program_hash.rs",
                "vizier-content-magic/src/hash_program.rs",
                "vizier-content-magic-compiler/src/hash_operand_tests.rs",
                "vizier-content-magic-compiler/src/tests.rs",
            ]:
                path = root / "crates" / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(declaration)
            self.assertEqual(architecture.authoring_owner_failures(root), [])
            copy = root / "crates/vizier-content-magic-compiler/src/renamed_copy.rs"
            copy.write_text(declaration)
            self.assertEqual(len(architecture.authoring_owner_failures(root)), 1)
            copy.unlink()
            rogue = root / "crates/vizier-rules/src/ability_copy.rs"
            rogue.write_text("enum AbilityAst { Duplicate }\n")
            self.assertEqual(len(architecture.authoring_owner_failures(root)), 1)

    def test_generic_ability_envelope_keeps_its_variant_inventory(self) -> None:
        source = """pub enum AbilityAst<G: AbilityVocabulary> {
    ActivatedEffects { activation: G::Activation },
    SpellEffects(G::Spell),
    StaticGrantAbility {
        granted: Box<Self>,
    },
}
"""
        self.assertEqual(architecture.enum_variants(source, {"AbilityAst"}), [
            {"enum": "AbilityAst", "variant": name}
            for name in ["ActivatedEffects", "SpellEffects", "StaticGrantAbility"]
        ])

    def test_compliance_inventory_uses_typed_declarations_not_prose(self) -> None:
        source = '''compliance = 3;
id = "fixture.prose";
case = "spell without a trigger observation; actions { checkpoint; }";
rules = "mcr-test";
oracle = "oracle-test";
defaults = isolated_action_v3;
tags = ["activated fiction"];
covers = ["static fiction"];
# trigger comment; actions { pretend; }
definitions {
  card @example {
    name = "spell fake with an escaped \\"quote\\" and a # comment marker";
    # activated comment
    spell deal_damage 1;
    activated self_regenerate;
    static does_not_untap_during_untap_step;
    trigger upkeep { keyword flying; }
  }
}
state { player Alice { life = 20; } }
actions {
  checkpoint; first: Alice cast @example; Bob pass;
  # assert_replay;
  Alice choose label "trigger imaginary";
  assert_replay;
}
'''
        actions, directives, operations = architecture.compliance_declarations(source, "prose.mtg")
        self.assertEqual(actions, {"cast": 1, "pass": 1, "choose": 1})
        self.assertEqual(directives, {"checkpoint": 1, "assert_replay": 1})
        self.assertEqual(operations, {
            "spell deal_damage": 1, "activated self_regenerate": 1,
            "static does_not_untap_during_untap_step": 1,
            "trigger upkeep": 1, "keyword flying": 1,
        })

    def test_malformed_compliance_source_cannot_hide_a_declaration(self) -> None:
        with self.assertRaises(architecture.SyntaxFailure):
            architecture.compliance_declarations('compliance = 3; case = "unterminated', "bad.mtg")

    def test_candidate_options_require_a_pair_and_cannot_update_publication(self) -> None:
        for arguments in [
            ["check", "--candidate-source", "source.jsonl"],
            ["check", "--candidate-evidence", "source.evidence"],
            ["update", "--candidate-source", "source.jsonl", "--candidate-evidence", "source.evidence"],
            ["refresh-census", "--candidate-source", "source.jsonl", "--candidate-evidence", "source.evidence"],
        ]:
            with self.subTest(arguments=arguments), mock.patch("sys.stderr"), self.assertRaises(SystemExit):
                architecture.parse_args(arguments)
        args = architecture.parse_args([
            "check", "--candidate-source", "source.jsonl", "--candidate-evidence", "source.evidence"
        ])
        self.assertEqual(args.candidate_source, Path("source.jsonl"))

    def test_candidate_source_preserves_publication_and_requires_canonical_additions(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            published = root / architecture.SUPPORTED_SOURCE_PATH
            published.parent.mkdir(parents=True)
            old = {"oracle_id": "old", "name": "Existing"}
            new = {"oracle_id": "new", "name": "Added"}
            published.write_text(json.dumps(old) + "\n")
            collection = root / "fixtures/card-support/ARN/collection.json"
            collection.parent.mkdir(parents=True)
            collection.write_text("{}")
            canonical = root / "fixtures/cards/sets/ARN/candidates.jsonl"
            canonical.parent.mkdir(parents=True)
            canonical.write_text(json.dumps(new) + "\n")
            candidate = root / "candidate.jsonl"
            for rows, valid in [
                ([old], True),
                ([new, old], True),
                ([new], False),
                ([old, old, new], False),
                ([{**old, "name": "Changed"}, new], False),
                ([old, {**new, "name": "Unproved clone"}], False),
                ([old, {"oracle_id": "unknown", "name": "Unknown"}], False),
            ]:
                with self.subTest(rows=rows):
                    candidate.write_text("".join(json.dumps(row) + "\n" for row in rows))
                    if valid:
                        architecture.validate_candidate_source(root, candidate)
                    else:
                        with self.assertRaises(ValueError):
                            architecture.validate_candidate_source(root, candidate)
            self.assertEqual(published.read_text(), json.dumps(old) + "\n")

    def test_candidate_uses_fresh_census_and_the_same_architecture_gate(self) -> None:
        source, evidence = Path("candidate.jsonl"), Path("candidate.evidence")
        census = {"fresh": True}
        with (
            mock.patch.object(architecture, "validate_candidate_source") as validate,
            mock.patch.object(architecture, "compile_middle_tier_census", return_value=census) as compile_census,
            mock.patch.object(architecture, "check", return_value=1) as check,
        ):
            self.assertEqual(architecture.check_candidate(architecture.ROOT, source, evidence), 1)
        validate.assert_called_once_with(architecture.ROOT, source)
        compile_census.assert_called_once_with(architecture.ROOT, source, evidence)
        check.assert_called_once_with(architecture.ROOT, source, evidence, census)

    def test_full_clause_coverage_requires_an_identity_independent_test(self) -> None:
        source = '''
const COVERED_INLINE: &str = "This sufficiently long exact clause is covered inline.";
const COVERED_BY_NAME: &str = "This other sufficiently long exact clause is covered by name.";
const UNCOVERED: &str = "This sufficiently long exact clause has only canonical coverage.";

#[test]
fn clauses_compile_without_card_identity_dispatch() {
    compile("This sufficiently long exact clause is covered inline.");
    compile(COVERED_BY_NAME);
}

#[test]
fn canonical_card_compiles() {
    compile(UNCOVERED);
}
'''
        covered, uncovered = architecture.full_clause_test_coverage(source)
        self.assertEqual(covered, ["COVERED_INLINE", "COVERED_BY_NAME"])
        self.assertEqual(uncovered, ["UNCOVERED"])

    def test_full_clause_coverage_accepts_a_companion_test_module(self) -> None:
        source = '''
const COVERED: &str = "This sufficiently long exact clause has companion coverage.";
'''
        test_source = '''
#[test]
fn clause_compiles_without_card_identity_dispatch() {
    compile(COVERED);
}
'''
        covered, uncovered = architecture.full_clause_test_coverage(
            source, test_source
        )
        self.assertEqual(covered, ["COVERED"])
        self.assertEqual(uncovered, [])

    def test_inline_full_clause_match_count_tracks_production_comparisons(self) -> None:
        source = '''
fn parse(effect: &str) {
    if effect == "This sufficiently long inline sentence is matched as one complete clause." {}
    match effect {
        "This other sufficiently long inline sentence is one complete match arm." => (),
        "library.search_basic_land_to_battlefield_staged_that_card" => (),
        "short phrase" => (),
        _ => (),
    }
    parse_helper("A sufficiently long sentence passed to a parser is not itself a comparison.");
}

#[cfg(test)]
mod tests {
    const CLAUSE: &str = "This sufficiently long test sentence must not count as production.";
}
'''
        self.assertEqual(architecture.inline_full_clause_match_count(source), 2)

    def test_test_only_items_do_not_hide_later_production_matches(self) -> None:
        clause = '"This sufficiently long sentence must still count as a production clause."'
        source = f"""
#[cfg(test)]
pub(crate) fn helper() {{
    let ignored = "a brace }} inside a string";
    if value == {clause} {{}}
}}
fn production_one() {{ if value == {clause} {{}} }}
#[cfg(test)]
#[path = "fixture.rs"]
mod fixture;
fn production_two() {{ if value == {clause} {{}} }}
#[cfg(test)]
mod tests {{ fn check() {{ if value == {clause} {{}} }} }}
fn production_three() {{ if value == {clause} {{}} }}
"""
        masked = architecture.production_source(source)
        self.assertEqual(len(masked), len(source))
        self.assertEqual(architecture.inline_full_clause_match_count(source), 3)

    def test_census_fingerprint_tracks_extracted_text_framework(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for path in architecture.middle_tier_input_paths(root):
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text("fixture", encoding="utf-8")
            shared = root / "crates/vizier-content-text/src/cursor.rs"
            shared.parent.mkdir(parents=True)
            shared.write_text("before", encoding="utf-8")
            before = architecture.middle_tier_input_fingerprint(root)
            shared.write_text("after", encoding="utf-8")
            after = architecture.middle_tier_input_fingerprint(root)
            self.assertNotEqual(before, after)
            shared.with_name("tests.rs").write_text("tests only", encoding="utf-8")
            self.assertEqual(after, architecture.middle_tier_input_fingerprint(root))

    def test_census_fingerprint_tracks_shared_program_hashing(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for path in architecture.middle_tier_input_paths(root):
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text("fixture", encoding="utf-8")
            for package, name in [("vizier-rules", "program_hash.rs"),
                                  ("vizier-content-magic", "hash_program.rs")]:
                shared = root / "crates" / package / "src" / name
                shared.parent.mkdir(parents=True, exist_ok=True)
                shared.write_text("before", encoding="utf-8")
                before = architecture.middle_tier_input_fingerprint(root)
                shared.write_text("after", encoding="utf-8")
                after = architecture.middle_tier_input_fingerprint(root)
                self.assertNotEqual(before, after)
                shared.with_name(name.replace(".rs", "_tests.rs")).write_text("tests only", encoding="utf-8")
                self.assertEqual(after, architecture.middle_tier_input_fingerprint(root))

    def test_middle_tier_census_tracks_bundled_dungeon_actions(self) -> None:
        middle_tier = architecture.middle_tier_inventory(architecture.ROOT)
        self.assertFalse(middle_tier["errors"])
        bundle_ids = {
            json.loads(line)["oracle_id"]
            for path in architecture.BUNDLED_DUNGEON_SOURCES
            for line in (architecture.ROOT / path).read_text().splitlines()
            if line.strip()
        }
        self.assertEqual(middle_tier["bundled_card_count"], len(bundle_ids))
        action_consumers = {
            oracle_id
            for action in middle_tier["variant_usage"]["ActionKind"].values()
            for oracle_id in action["cards"]
        }
        self.assertTrue(bundle_ids <= action_consumers)

    def test_only_emblems_and_the_ring_are_bundled_without_a_source(self) -> None:
        def errors(name: str) -> list[str]:
            trace = {
                "schema_version": 2,
                "cards": [],
                "bundled_cards": [{"oracle_id": "", "name": name}],
            }
            found = architecture.middle_tier_inventory(architecture.ROOT, trace=trace)["errors"]
            return [error for error in found if "bundled identity" in error]

        self.assertEqual(errors("The Ring"), [])
        self.assertEqual(errors("Koth, Fire of Resistance Emblem"), [])
        self.assertEqual(len(errors("Undercity")), 1)

    def test_compiler_sources_include_nested_domain_modules(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "crates/vizier-content-magic-compiler/src"
            nested = source / "compiler_triggers"
            unrelated = source / "helpers"
            nested.mkdir(parents=True)
            unrelated.mkdir()
            (source / "compiler_top.rs").write_text("top", encoding="utf-8")
            (nested / "spell_cast.rs").write_text("nested", encoding="utf-8")
            (unrelated / "ignored.rs").write_text("ignored", encoding="utf-8")

            self.assertEqual(
                [
                    path.relative_to(root).as_posix()
                    for path in architecture.compiler_source_paths(root)
                ],
                [
                    "crates/vizier-content-magic-compiler/src/compiler_top.rs",
                    "crates/vizier-content-magic-compiler/src/compiler_triggers/spell_cast.rs",
                ],
            )

    def test_generic_control_module_is_not_a_control_magic_card_module(self) -> None:
        names = ("Control Magic", "Aladdin", "Llanowar Elves")
        keys = architecture.card_keys(names)
        prefixes = architecture.card_module_prefixes(names)

        self.assertFalse(architecture.compiler_module_is_card_shaped("control", prefixes, keys))
        self.assertTrue(architecture.compiler_module_is_card_shaped("aladdin", prefixes, keys))
        self.assertTrue(architecture.compiler_module_is_card_shaped("llanowar", prefixes, keys))
        self.assertFalse(architecture.compiler_module_is_card_shaped("llanow", prefixes, keys))

    def test_program_effect_dispatch_patterns_preserve_order_and_arity(self) -> None:
        source = '''
match effects {
    [
        ProgramEffect::DamageWithResult { result: first, .. },
        ProgramEffect::GainLifeEqualToDamageDealtBoundedByRecipient {
            result: second,
            ..
        },
    ] if first == second => resolve_drain(),
    [ProgramEffect::ControlPlayerToPlayChosenHandCard { .. }] => resolve_control(),
    _ => None,
}
'''
        self.assertEqual(
            architecture.program_effect_dispatch_patterns(source),
            [
                "resolution_dispatch::[ControlPlayerToPlayChosenHandCard]",
                "resolution_dispatch::[DamageWithResult, "
                "GainLifeEqualToDamageDealtBoundedByRecipient]",
            ],
        )

    def test_sibling_cluster_detection_finds_roots_and_parameter_axes(self) -> None:
        clusters = architecture.sibling_clusters(
            "AbilityAst",
            [
                "ActivatedTargetedDamage",
                "ActivatedSourceDamage",
                "ActivatedControllerDamage",
                "StaticTargetedDamage",
            ],
        )
        by_id = {value["id"]: value["members"] for value in clusters}
        self.assertEqual(
            by_id["AbilityAst::prefix:Activated"],
            [
                "ActivatedControllerDamage",
                "ActivatedSourceDamage",
                "ActivatedTargetedDamage",
            ],
        )
        self.assertEqual(
            by_id["AbilityAst::axes:Damage"],
            [
                "ActivatedControllerDamage",
                "ActivatedSourceDamage",
                "ActivatedTargetedDamage",
                "StaticTargetedDamage",
            ],
        )

    def test_registered_sibling_cluster_rejects_a_synthetic_variant(self) -> None:
        baseline = {
            "middle_tier": {
                "single_consumer_variants": [],
                "sibling_clusters": [
                    {
                        "id": "AbilityAst::prefix:Activated",
                        "members": ["ActivatedDraw", "ActivatedGain", "ActivatedTap"],
                    }
                ],
            }
        }
        actual = {
            "middle_tier": {
                "input_fingerprint": "same",
                "expected_input_fingerprint": "same",
                "errors": [],
                "single_consumer_variants": [],
                "sibling_clusters": [
                    {
                        "id": "AbilityAst::prefix:Activated",
                        "members": [
                            "ActivatedDraw",
                            "ActivatedGain",
                            "ActivatedSpecialCase",
                            "ActivatedTap",
                        ],
                    }
                ],
            }
        }
        failures = architecture.middle_tier_failures(baseline, actual)
        self.assertIn(
            "middle-tier sibling cluster AbilityAst::prefix:Activated gained variant "
            "ActivatedSpecialCase",
            failures,
        )

    def test_unregistered_single_consumer_variant_fails(self) -> None:
        baseline = {
            "middle_tier": {
                "single_consumer_variants": [],
                "sibling_clusters": [],
            }
        }
        actual = {
            "middle_tier": {
                "input_fingerprint": "same",
                "expected_input_fingerprint": "same",
                "errors": [],
                "single_consumer_variants": ["EffectSpec::OneCardEffect"],
                "sibling_clusters": [],
            }
        }
        failures = architecture.middle_tier_failures(baseline, actual)
        self.assertIn(
            "new single-consumer middle-tier variant EffectSpec::OneCardEffect",
            failures,
        )

    def test_candidate_defer_flag_names_only_the_generated_census_failure(self) -> None:
        self.assertEqual(
            architecture.architecture_failures(
                [architecture.STALE_MIDDLE_TIER_FAILURE, "new architecture debt"], True
            ),
            ["new architecture debt"],
        )

    def test_a_folded_variant_left_in_a_stale_census_is_deferred_with_it(self) -> None:
        """The first definition fold (2026-10-17) removed EffectSpec::EntersChooseCharacteristics and stopped at the
        census still naming it; with the census current, an unknown variant still fails."""
        unknown = "middle-tier census: census names unknown effect_spec variant EntersChooseCharacteristics"
        self.assertEqual(
            architecture.architecture_failures(
                [unknown, architecture.STALE_MIDDLE_TIER_FAILURE, "new architecture debt"], True
            ),
            ["new architecture debt"],
        )
        self.assertEqual(architecture.architecture_failures([unknown, "new architecture debt"], True),
                         [unknown, "new architecture debt"])
        self.assertEqual(architecture.architecture_failures([unknown, architecture.STALE_MIDDLE_TIER_FAILURE], False),
                         [unknown, architecture.STALE_MIDDLE_TIER_FAILURE])

    def test_card_named_native_operation_fails_even_with_descriptor(self) -> None:
        baseline = empty_inventory()
        actual = empty_inventory()
        actual["native_operations"] = [{"name": "NATIVE_BLACK_LOTUS_SPECIAL", "id": 900}]
        actual["runtime_card_debt"] = [
            {
                "kind": "native_operation",
                "card": "Black Lotus",
                "location": "crates/vizier-content-magic/src/native.rs::NATIVE_BLACK_LOTUS_SPECIAL",
            }
        ]
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            caller = root / "caller.rs"
            test = root / "test.rs"
            caller.write_text("NATIVE_BLACK_LOTUS_SPECIAL", encoding="utf-8")
            test.write_text("test", encoding="utf-8")
            descriptors = [
                {
                    "name": "NATIVE_BLACK_LOTUS_SPECIAL",
                    "id": 900,
                    "semantic_owner": "mana",
                    "rationale": "fixture",
                    "input_schema": "unit",
                    "output_schema": "unit",
                    "suspension_schema": "none",
                    "visibility": "public",
                    "item_bound": 1,
                    "callers": ["caller.rs"],
                    "tests": ["test.rs"],
                }
            ]
            failures = architecture.validate(root, baseline, actual, descriptors, [], [])
        self.assertTrue(any("new card-shaped runtime" in value for value in failures))
        self.assertFalse(any("no semantic descriptor" in value for value in failures))

    def test_new_native_requires_descriptor(self) -> None:
        baseline = empty_inventory()
        actual = empty_inventory()
        actual["native_operations"] = [{"name": "NATIVE_GENERIC_ACTION", "id": 900}]
        failures = architecture.validate(Path("."), baseline, actual, [], [], [])
        self.assertIn(
            "new native operation NATIVE_GENERIC_ACTION has no semantic descriptor",
            failures,
        )

    def test_a_new_native_operation_fails_even_with_a_complete_descriptor(self) -> None:
        """Cards are parsed into typed IR: a described native operation is still a native operation."""
        baseline, actual = empty_inventory(), empty_inventory()
        actual["native_operations"] = [{"name": "NATIVE_GENERIC_ACTION", "id": 900}]
        failures = architecture.validate(Path("."), baseline, actual, [], [], [])
        self.assertTrue(any(value.startswith("new native operation NATIVE_GENERIC_ACTION: add a typed action")
                            for value in failures), failures)
        # Registering it in the baseline is the owner's decision, and then it is not new.
        baseline["native_operations"] = list(actual["native_operations"])
        self.assertFalse([value for value in architecture.validate(Path("."), baseline, actual, [], [], [])
                          if "native operation" in value])

    def test_restricted_native_cannot_gain_caller(self) -> None:
        baseline = empty_inventory()
        actual = empty_inventory()
        baseline["restricted_native_callers"] = {"NATIVE_NARROW_THEN_ACTION": {}}
        actual["restricted_native_callers"] = {
            "NATIVE_NARROW_THEN_ACTION": {"compiler_second.rs": 1}
        }
        failures = architecture.validate(Path("."), baseline, actual, [], [], [])
        self.assertTrue(any("gained a caller occurrence" in value for value in failures))

    def test_new_composite_native_may_have_one_caller(self) -> None:
        baseline = empty_inventory()
        actual = empty_inventory()
        actual["restricted_native_callers"] = {
            "NATIVE_GENERIC_THEN_ACTION": {"caller.rs": 1}
        }
        failures = architecture.validate(Path("."), baseline, actual, [], [], [])
        self.assertFalse(any("definition caller" in value for value in failures))

    def test_inline_compiler_effect_tag_is_rejected(self) -> None:
        actual = empty_inventory()
        actual["inline_compiler_effect_tags"] = [
            {"path": "compiler_worker.rs", "line": 12, "tag": 111}
        ]
        failures = architecture.validate(
            Path("."), empty_inventory(), actual, [], [], []
        )
        self.assertIn(
            "compiler effect tag is allocated outside a domain registry: "
            "compiler_worker.rs:12 (111)",
            failures,
        )

    def test_card_named_compiler_metadata_key_is_rejected(self) -> None:
        actual = empty_inventory()
        actual["compiler"]["card_shaped_metadata_keys"] = [
            {
                "path": "compiler_combat.rs",
                "line": 12,
                "key": "combat.sirens_call",
                "card": "Siren's Call",
            }
        ]
        failures = architecture.validate(
            Path("."), empty_inventory(), actual, [], [], []
        )
        self.assertIn(
            "card-shaped compiler metadata key: compiler_combat.rs:12 "
            "(combat.sirens_call names Siren's Call)",
            failures,
        )

    def test_unregistered_program_effect_dispatch_pattern_is_rejected(self) -> None:
        baseline = empty_inventory()
        baseline["compiler"]["card_shaped_variants"] = {"ProgramEffect": []}
        actual = empty_inventory()
        actual["compiler"]["card_shaped_variants"] = {
            "ProgramEffect": ["resolution_dispatch::[OneOffEffect]"]
        }
        failures = architecture.validate(Path("."), baseline, actual, [], [], [])
        self.assertIn(
            "new card-shaped ProgramEffect compiler/runtime debt: "
            "resolution_dispatch::[OneOffEffect]",
            failures,
        )

    def test_full_clause_without_identity_test_is_rejected(self) -> None:
        actual = empty_inventory()
        actual["compiler"]["full_clause_constants_without_identity_test"] = [
            "compiler_example.rs::EXACT_CLAUSE"
        ]
        failures = architecture.validate(
            Path("."), empty_inventory(), actual, [], [], []
        )
        self.assertIn(
            "full compiler clause has no identity-independent sibling test: "
            "compiler_example.rs::EXACT_CLAUSE",
            failures,
        )

    def test_new_full_clause_constant_is_rejected(self) -> None:
        baseline = empty_inventory()
        baseline["compiler"]["full_clause_constants"] = []
        actual = empty_inventory()
        actual["compiler"]["full_clause_constants"] = [
            "compiler_example.rs::EXACT_CLAUSE"
        ]
        failures = architecture.validate(Path("."), baseline, actual, [], [], [])
        self.assertIn(
            "new full compiler clause constant: compiler_example.rs::EXACT_CLAUSE",
            failures,
        )

    def test_strip_prefix_growth_is_rejected(self) -> None:
        baseline = empty_inventory()
        baseline["compiler"]["strip_prefix_calls"] = 4
        actual = empty_inventory()
        actual["compiler"]["strip_prefix_calls"] = 5
        failures = architecture.validate(Path("."), baseline, actual, [], [], [])
        self.assertIn(
            "compiler strip_prefix call count grew from 4 to 5",
            failures,
        )

    def test_inline_full_clause_match_growth_is_rejected(self) -> None:
        baseline = empty_inventory()
        baseline["compiler"]["inline_full_clause_matches"] = 7
        actual = empty_inventory()
        actual["compiler"]["inline_full_clause_matches"] = 8
        failures = architecture.validate(Path("."), baseline, actual, [], [], [])
        self.assertIn(
            "inline full-clause compiler match count grew from 7 to 8",
            failures,
        )

    def test_rules_terms_are_not_card_named_metadata(self) -> None:
        keys = {"regeneration": "Regeneration", "sirenscall": "Siren's Call"}
        self.assertIsNone(
            architecture.metadata_key_card("replacement.regeneration", keys)
        )
        self.assertEqual(
            architecture.metadata_key_card("combat.sirens_call", keys),
            "Siren's Call",
        )

    def test_rules_terms_are_not_card_named_runtime_identifiers(self) -> None:
        keys = {
            "animatedead": "Animate Dead",
            "regeneration": "Regeneration",
            "sacrifice": "Sacrifice",
        }
        self.assertIsNone(architecture.runtime_card_match("SacrificeObject", keys))
        self.assertIsNone(architecture.runtime_card_match("RegenerationShield", keys))
        self.assertEqual(
            architecture.runtime_card_match("AnimateDeadReturn", keys),
            "Animate Dead",
        )

    def test_a_card_named_library_leaves_the_library_zone_generic(self) -> None:
        # Batch d8cabb37 assigned CLU's Library: every library-zone identifier became card-shaped.
        names = ("Library", "Library of Leng", "Animate Dead")
        keys = architecture.card_keys(names)
        for identifier in ("Library", "LibraryTopChoiceAfterDraw", "LibrarySelection"):
            self.assertIsNone(architecture.runtime_card_match(identifier, keys), identifier)
        for key in ("zone.library_top_reorder", "visibility.library_top", "replacement.library_selection_draw"):
            self.assertIsNone(architecture.metadata_key_card(key, keys), key)
        self.assertFalse(architecture.compiler_module_is_card_shaped(
            "library_top_permission", architecture.card_module_prefixes(names), keys
        ))
        self.assertEqual(architecture.runtime_card_match("LibraryOfLengDiscard", keys), "Library of Leng")
        self.assertEqual(architecture.metadata_key_card("zone.animate_dead", keys), "Animate Dead")

    def test_a_card_named_regenerate_leaves_regeneration_generic(self) -> None:
        # Batch 99850391 (2026-10-13) assigned the instant Regenerate: the existing regeneration
        # action, effect and compiler keys all became card-shaped debt.
        names = ("Regenerate", "Animate Dead")
        keys = architecture.card_keys(names)
        for identifier in ("Regenerate", "RegenerateObject"):
            self.assertIsNone(architecture.runtime_card_match(identifier, keys), identifier)
        for key in ("activated.regenerate_target", "spell.regenerate_target"):
            self.assertIsNone(architecture.metadata_key_card(key, keys), key)
        self.assertFalse(architecture.compiler_module_is_card_shaped(
            "regenerate_target", architecture.card_module_prefixes(names), keys
        ))
        self.assertEqual(architecture.metadata_key_card("zone.animate_dead", keys), "Animate Dead")

    def test_a_card_named_remove_leaves_removal_generic(self) -> None:
        # Batch 018cab52 (2026-10-22) assigned a card named Remove: the existing keyword, designation and
        # suspected-object removal and the remove_* compiler keys all became card-shaped debt.
        names = ("Remove", "Animate Dead")
        keys = architecture.card_keys(names)
        for identifier in ("RemoveKeyword", "RemoveKeywordFromAttachedWhileSource", "RemoveDesignation",
                           "RemoveSuspectedObject"):
            self.assertIsNone(architecture.runtime_card_match(identifier, keys), identifier)
        for key in ("continuous.remove_all_abilities", "counter.remove_paralyzation",
                    "activated.remove_source_counters_add_mana"):
            self.assertIsNone(architecture.metadata_key_card(key, keys), key)
        self.assertFalse(architecture.compiler_module_is_card_shaped(
            "remove_keyword", architecture.card_module_prefixes(names), keys
        ))
        self.assertEqual(architecture.metadata_key_card("zone.animate_dead", keys), "Animate Dead")

    def test_rule_term_card_names_come_from_policy(self) -> None:
        # The integrator may add a rules-term card name without changing the checker (owner, 2026-10-23).
        policy = json.loads((architecture.ROOT / architecture.GENERIC_RULE_TERM_CARD_NAMES_PATH).read_text())
        self.assertEqual(architecture.GENERIC_RULE_TERM_CARD_NAMES, frozenset(policy["names"]))
        self.assertTrue(all(isinstance(reason, str) and reason.strip() for reason in policy["names"].values()))
        self.assertIn("Remove", architecture.GENERIC_RULE_TERM_CARD_NAMES)

    def test_a_card_name_matches_only_whole_leading_words(self) -> None:
        """Batch 442cb1dd (2026-09-30) verified Sear, and a bare prefix match named SearchLibrary after it."""
        keys = architecture.card_keys(["Sear", "Llanowar Elves", "Sage's Row Savant", "Blackmail"])
        for identifier in ("SearchLibrary", "SearchRegion", "library.search_card", "search_library"):
            self.assertIsNone(architecture.card_match(identifier, keys), identifier)
        for identifier, card in (("SearSpell", "Sear"), ("sear_effect", "Sear"), ("Sear", "Sear"),
                                 ("LlanowarElvesMana", "Llanowar Elves"), ("llanowar_elves", "Llanowar Elves"),
                                 ("SagesRowSavant", "Sage's Row Savant"), ("BlackMail", "Blackmail")):
            self.assertEqual(architecture.card_match(identifier, keys), card, identifier)

    def test_version_change_requires_migration(self) -> None:
        baseline = empty_inventory()
        actual = empty_inventory()
        baseline["versions"] = [
            {"path": "codec.rs", "constant": "CODEC_VERSION", "value": 1}
        ]
        actual["versions"] = [
            {"path": "codec.rs", "constant": "CODEC_VERSION", "value": 2}
        ]
        boundaries = [
            {
                "id": "codec",
                "path": "codec.rs",
                "constant": "CODEC_VERSION",
                "baseline": 1,
                "owner": "codec",
                "decision": "serialized shape changes",
            }
        ]
        with mock.patch.object(architecture.lowering_reset, "open_at", return_value=False):
            failures = architecture.validate(
                Path("."), baseline, actual, [], boundaries, []
            )
        self.assertTrue(any("migration chain ends at 1" in value for value in failures))

    def test_hexadecimal_checkpoint_versions_require_compatibility_owners(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "crates/example/src/checkpoint.rs"
            source.parent.mkdir(parents=True)
            source.write_text(
                "const EDITOR_CODEC_VERSION: u32 = 0x8000_0001;\n"
                "const STATE_CODEC_VERSION: u32 = 18;\n"
            )
            actual = {"versions": architecture.version_inventory(root)}
        self.assertEqual(
            {item["constant"]: item["value"] for item in actual["versions"]},
            {"EDITOR_CODEC_VERSION": 2147483649, "STATE_CODEC_VERSION": 18},
        )
        self.assertIn(
            "version declaration has no compatibility owner: "
            "crates/example/src/checkpoint.rs::EDITOR_CODEC_VERSION",
            architecture.version_failures(actual, [], []),
        )

    def test_open_reset_lets_a_boundary_pass_its_migration_chain(self) -> None:
        actual = empty_inventory()
        actual["versions"] = [{"path": "codec.rs", "constant": "CODEC_VERSION", "value": 5}]
        boundaries = [
            {
                "id": "codec",
                "path": "codec.rs",
                "constant": "CODEC_VERSION",
                "baseline": 3,
                "owner": "codec",
                "decision": "serialized shape changes",
            }
        ]
        failure = "compatibility boundary codec is 5; migration chain ends at 3"
        self.assertIn(failure, architecture.version_failures(actual, boundaries, []))
        self.assertNotIn(
            failure, architecture.version_failures(actual, boundaries, [], reset=True)
        )
        actual["versions"][0]["value"] = 2
        self.assertIn(
            "compatibility boundary codec is 2; migration chain ends at 3",
            architecture.version_failures(actual, boundaries, [], reset=True),
        )

    def test_version_constant_name_must_be_stable(self) -> None:
        actual = empty_inventory()
        actual["versions"] = [
            {"path": "codec.rs", "constant": "CODEC_VERSION_2", "value": 2}
        ]
        boundaries = [
            {
                "id": "codec",
                "path": "codec.rs",
                "constant": "CODEC_VERSION_2",
                "baseline": 2,
                "owner": "codec",
                "decision": "serialized shape changes",
            }
        ]
        failures = architecture.validate(
            Path("."), empty_inventory(), actual, [], boundaries, []
        )
        self.assertTrue(any("encodes its value" in value for value in failures))

    def test_publication_membership_is_a_plain_check_option(self) -> None:
        for arguments in [
            ["update", "--publication-membership"],
            ["report", "--publication-membership"],
            ["check", "--publication-membership", "--candidate-source", "s.jsonl", "--candidate-evidence", "s.evidence"],
        ]:
            with self.subTest(arguments=arguments), mock.patch("sys.stderr"), self.assertRaises(SystemExit):
                architecture.parse_args(arguments)
        args = architecture.parse_args(["check", "--defer-middle-tier-refresh", "--publication-membership"])
        self.assertTrue(args.publication_membership and args.defer_middle_tier_refresh)

    def test_publication_membership_names_a_verified_card_the_checked_in_source_lacks(self) -> None:
        """Batch 04cb4ce2 (2026-09-26): the batch tree carried a verified support record for M10's Lifelink
        and the checked-in supported source, which only publication rewrites, did not. The check on the batch
        tree passed; the gate's check on the normalized tree named crates/vizier-magic/src/game/lifelink.rs."""
        import card_set
        import card_support

        oracle_id = "4fe8316a-9cff-43e9-a1d5-993a0c9daf3a"
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            context = card_set.set_context("M10", root)
            context.collection.parent.mkdir(parents=True)
            context.collection.write_text(json.dumps({
                "schema": 2, "coverage_version": 1, "set_code": "M10", "set_name": "Magic 2010",
                "released_at": "2009-07-17", "rules_release": "mcr-test", "oracle_release": "oracle-test",
                "oracle_sha256": "0" * 64, "source": "test", "source_retrieved_on": "2026-01-01",
                "set_api_uri": "https://example.invalid/set", "membership_uri": "https://example.invalid/cards",
                "baseline_audited_on": "2026-01-01", "membership_source_sha256": "5" * 64,
                "printing_count": 1, "oracle_card_count": 1,
            }), encoding="utf-8")
            support = card_support.shard_path(oracle_id, context.cards)
            support.parent.mkdir(parents=True)
            support.write_text(json.dumps({
                "schema": 2, "name": "Lifelink", "oracle_id": oracle_id, "collector_numbers": ["18"],
                "import_status": "compiled", "verification_status": "verified",
                "foundation_cases": [], "set_cases": ["set.M10.lifelink"],
            }), encoding="utf-8")
            context.candidates.parent.mkdir(parents=True)
            context.candidates.write_text(
                json.dumps({"name": "Lifelink", "oracle_id": oracle_id, "set": "M10"}) + "\n", encoding="utf-8")
            published = root / architecture.SUPPORTED_SOURCE_PATH
            published.parent.mkdir(parents=True, exist_ok=True)
            published.write_text(json.dumps({"name": "Sensory Deprivation", "oracle_id": "0" * 8}) + "\n")
            game = root / "crates/vizier-magic/src/game"
            game.mkdir(parents=True)
            (game / "lifelink.rs").write_text("pub fn gain_life() {}\n", encoding="utf-8")

            checked_in = architecture.card_names(root)
            predicted = architecture.publication_card_names(root)
            self.assertEqual((checked_in, predicted), (("Sensory Deprivation",), ("Lifelink",)))
            context.candidates.write_text("", encoding="utf-8")
            self.assertEqual(architecture.publication_card_names(root), ("Lifelink",))
            self.assertEqual(architecture.runtime_card_debt(root, checked_in, architecture.card_keys(checked_in), []), [])
            self.assertEqual(
                architecture.runtime_card_debt(root, predicted, architecture.card_keys(predicted), []),
                [{"kind": "engine_module", "card": "Lifelink", "location": "crates/vizier-magic/src/game/lifelink.rs"}],
            )

    def test_stale_fingerprint_defers_but_growth_and_invalid_census_still_fail(self):
        baseline = {"middle_tier": {"single_consumer_variants": [], "sibling_clusters": []}}
        actual = {"middle_tier": {"input_fingerprint": "old", "expected_input_fingerprint": "new",
                                  "errors": [], "single_consumer_variants": [], "sibling_clusters": []}}
        failures = architecture.middle_tier_failures(baseline, actual)
        self.assertEqual(architecture.architecture_failures(failures, True), [])
        self.assertEqual(architecture.architecture_failures(failures, False), [architecture.STALE_MIDDLE_TIER_FAILURE])
        actual["middle_tier"]["single_consumer_variants"] = ["EffectSpec::CardSpecificGrowth"]
        actual["middle_tier"]["errors"] = ["invalid census identity"]
        failures = architecture.middle_tier_failures(baseline, actual)
        self.assertEqual(architecture.architecture_failures(failures, True), [
            "middle-tier census: invalid census identity",
            "new single-consumer middle-tier variant EffectSpec::CardSpecificGrowth",
        ])

    def test_publication_refreshes_and_production_gate_remains_strict(self):
        spec = importlib.util.spec_from_file_location("candidate_census_verify", SCRIPT.parent / "verify.py")
        verify = importlib.util.module_from_spec(spec)
        sys.modules[spec.name] = verify
        spec.loader.exec_module(verify)
        stage = next(stage for stage in verify.stages() if stage.name == "card-scale-architecture")
        self.assertEqual(stage.command[-1], "check")
        self.assertNotIn("--defer-middle-tier-refresh", stage.command)
        publication = (SCRIPT.parent / "update-publication-artifacts.sh").read_text()
        self.assertIn('"$repository_root/scripts/check-card-scale-architecture.py" refresh-census', publication)


if __name__ == "__main__":
    unittest.main()
