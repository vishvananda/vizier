//! Selector and layer contributions for Curse of Conformity (rules 613.1, 613.6).

use super::{CompilePath, context::NodeCapability};
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{
    CardTypeChangeMode, StaticControllerScope, StaticObjectRelation, StaticOperation, Supertype,
};
use vizier_rules::ObjectPredicate;

fn printed_source() -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "71de5f9a-73e4-4a93-b199-b280687f71eb",
        "name": "Curse of Conformity",
        "layout": "normal",
        "mana_cost": "{4}{W}",
        "type_line": "Enchantment — Aura Curse",
        "oracle_text": "Enchant player\nNonlegendary creatures enchanted player controls have base power and toughness 3/3 and lose all creature types.",
        "keywords": ["Enchant"]
    }))
    .unwrap()
}

#[test]
fn printed_conformity_retains_the_selector_and_both_changes() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = printed_source();
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        grammar.audit_nodes(&source)
    );
    let card = result.expect("printed ability lowers");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

    let contributions: Vec<_> = catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions)
        .collect();
    let [contribution] = contributions.as_slice() else {
        panic!("expected one selector for both changes: {contributions:?}");
    };
    let selector = &contribution.selector;
    assert_eq!(selector.controller, StaticControllerScope::EnchantedPlayer);
    assert_eq!(selector.object_relation, StaticObjectRelation::Any);
    assert_eq!(
        selector.permanent_types,
        [catalog.registries.card_types.id_for("Creature").unwrap()]
    );
    assert_eq!(
        selector.type_match,
        vizier_content_magic::StaticTypeMatch::Any
    );
    assert!(selector.excluded_permanent_types.is_empty());
    assert!(selector.subtypes.is_empty());
    assert_eq!(selector.supertype, None);
    assert_eq!(selector.color, None);
    assert!(!selector.color_negated);
    assert_eq!(selector.tapped, None);
    assert_eq!(selector.source_tapped, None);
    assert_eq!(selector.object_filter, None);
    assert!(!selector.attacking);
    assert!(!selector.blocking);
    assert!(contribution.condition.is_none());
    assert!(contribution.value.is_none());
    let predicate = selector.predicate.as_ref().expect("nonlegendary test");
    assert_eq!(
        predicate.predicate,
        ObjectPredicate::Not(Box::new(ObjectPredicate::Supertype(
            Supertype::Legendary.runtime_tag()
        )))
    );
    assert!(predicate.inputs.is_empty());
    let operations = vizier_content_magic::decode_static_operations(
        catalog.program(contribution.program).unwrap(),
    )
    .unwrap();
    assert_eq!(
        operations,
        [
            StaticOperation::ChangeSelectedCardTypes {
                card_types: [None, None, None, None],
                subtype: None,
                type_change: CardTypeChangeMode::ClearCreatureSubtypes,
            },
            StaticOperation::SetConstantBasePowerToughness {
                power: 3,
                toughness: 3,
            },
        ]
    );
}

/// Mutations of the printed ability's AST deliberately alter a fact the
/// selector reads. They isolate admission from the grammar's English parse.
#[test]
fn changing_a_tested_type_fact_still_refuses_the_whole_ability() {
    let enchant: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind": "Enchant", "args": {"hosts": {"Players": {"kind": "All"}}}
    }))
    .unwrap();
    let original_changes = serde_json::json!([
        {"kind": "SetBasePowerToughness", "args": {
            "power": {"kind": "Constant", "args": 3},
            "toughness": {"kind": "Constant", "args": 3}
        }},
        {"kind": "Subtypes", "args": {"Replace": {"Creature": []}}}
    ]);
    let cases = [
        (
            "add legendary",
            serde_json::json!({"kind":"Supertype", "args":"Legendary"}),
            serde_json::json!({"kind":"AddSupertype", "args":"Legendary"}),
        ),
        (
            "remove legendary",
            serde_json::json!({"kind":"Supertype", "args":"Legendary"}),
            serde_json::json!({"kind":"RemoveSupertype", "args":"Legendary"}),
        ),
        (
            "remove artifact card type",
            serde_json::json!({"kind":"CardType", "args":"Artifact"}),
            serde_json::json!({"kind":"RemoveCardType", "args":"Artifact"}),
        ),
        (
            "remove creature subtype",
            serde_json::json!({"kind":"Subtype", "args":"Human"}),
            serde_json::json!({"kind":"Subtypes", "args":{"Remove":["Human"]}}),
        ),
    ];
    for (label, tested, mutation) in cases {
        let mut changes = original_changes.clone();
        changes.as_array_mut().unwrap().push(mutation);
        let ability: ir::Ability = serde_json::from_value(serde_json::json!({
            "kind":"Static", "args": {
                "kind":"Ordinary",
                "affected":{"Objects":{"kind":"Zone", "args":{
                    "scope":{"Shared":"Battlefield"}, "kind":"Permanent",
                    "filter":{"kind":"AllOf", "args":[
                        {"kind":"CardType", "args":"Creature"},
                        {"kind":"Not", "args":{"kind":"Supertype", "args":"Legendary"}},
                        {"kind":"Not", "args":tested},
                        {"kind":"ControlledBy", "args":{"kind":"One", "args":{
                            "kind":"EnchantedBy", "args":{"kind":"Source"}
                        }}}
                    ]}
                }}},
                "changes":changes
            }
        }))
        .unwrap();
        let card = [enchant.clone(), ability.clone()];
        let refusals = super::lower(1, &ability, &card).expect_err(label);
        assert!(
            refusals.iter().any(|refusal| {
                refusal.capability
                    == NodeCapability::Engine(
                        "static selector that reads a fact which its own layer changes",
                    )
            }),
            "{label}: {refusals:?}"
        );
    }
}
