//! Combat damage based on toughness is a source-local static rule.
use super::*;
use crate::oracle_node::CompilePath;

fn source(text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000cba1","name":"Toughness Damage Witness","layout":"normal","type_line":"Creature — Bear","power":"1","toughness":"4","oracle_text":text})).unwrap()
}

#[test]
fn source_uses_typed_toughness_damage_restriction_without_bridge() {
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(
            &source(
                "This creature assigns combat damage equal to its toughness rather than its power.",
            ),
            &rules,
        );
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert!(card.abilities[0].spec.effects.is_empty());
    assert_eq!(
        vizier_content_magic::decode_static_restriction(&card.abilities[0].program),
        Ok(vizier_content_magic::StaticRestriction::AssignCombatDamageUsingToughness)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn optional_assignment_as_unblocked_is_a_source_permission() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let input =
        source("You may have this creature assign its combat damage as though it weren't blocked.");
    let (path, card) = grammar.compile_with_path(&input, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert!(card.abilities[0].spec.effects.is_empty());
    assert_eq!(
        vizier_content_magic::decode_static_restriction(&card.abilities[0].program),
        Ok(vizier_content_magic::StaticRestriction::MayAssignCombatDamageAsUnblocked)
    );
    let rule = ir::RuleChange::CombatDamage(ir::CombatDamageRule::AsUnblocked { optional: true });
    assert!(temporary(&mut Lowering::default(), &rule).is_err());
}

#[test]
fn other_combat_damage_rules_and_temporary_use_remain_refused() {
    let rule = ir::CombatDamageRule::AsUnblocked { optional: false };
    assert!(
        lower(
            &mut Lowering::default(),
            &ir::RuleChange::CombatDamage(rule)
        )
        .is_err()
    );
    let rule = ir::RuleChange::CombatDamage(ir::CombatDamageRule::UseToughness);
    assert!(temporary(&mut Lowering::default(), &rule).is_err());
}

#[test]
fn no_assignment_is_a_temporary_captured_rule() {
    let rule = ir::RuleChange::CombatDamage(ir::CombatDamageRule::NoAssignment);
    assert!(matches!(
        temporary(&mut Lowering::default(), &rule),
        Ok(Temporary::NoCombatDamageAssignment)
    ));
}

#[test]
fn selected_creatures_hold_toughness_as_their_own_contribution() {
    let text = "Other creatures you control assign combat damage equal to their toughness rather than their power.";
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = grammar.compile_with_path(&source(text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
    let card = card.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let [contribution] = catalog.abilities[0].static_contributions.as_slice() else {
        panic!("{:?}", catalog.abilities);
    };
    assert_eq!(
        vizier_content_magic::decode_static_operations(
            catalog.program(contribution.program).unwrap()
        ),
        Ok(vec![
            vizier_content_magic::StaticOperation::AssignCombatDamageUsingToughness
        ])
    );
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
