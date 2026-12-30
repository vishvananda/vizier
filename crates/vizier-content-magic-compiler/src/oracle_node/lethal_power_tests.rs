//! Adversarial tests for the selected lethal-damage rule.
use super::{CompilePath, NodeAbility, context::Lowering, frame};
use oracle_ir_grammar::model::ir;
use serde_json::{Value, json};
use vizier_content_magic::{
    StaticControllerScope, StaticObjectRelation, StaticOperation, decode_static_operations,
};

const TEXT: &str = "Trample\nLethal damage dealt to creatures you control is determined by their power rather than their toughness.";

fn source() -> crate::CardSource {
    serde_json::from_value(json!({
        "oracle_id": "2dba8d8d-891e-482e-8014-879f701d0619",
        "name": "Zilortha, Strength Incarnate", "layout": "normal",
        "mana_cost": "{3}{R}{G}", "type_line": "Legendary Creature — Dinosaur",
        "colors": ["R", "G"], "power": "7", "toughness": "3",
        "keywords": ["Trample"], "oracle_text": TEXT
    }))
    .unwrap()
}

fn subject() -> Value {
    json!({"Objects": {"kind": "Zone", "args": {
        "scope": {"Shared": "Battlefield"}, "kind": "Permanent",
        "filter": {"kind": "AllOf", "args": [
            {"kind": "CardType", "args": "Creature"},
            {"kind": "ControlledBy", "args": {"kind": "One", "args": {"kind": "AbilityController"}}}
        ]}
    }}})
}

fn rule(subject: &Value) -> ir::Ability {
    serde_json::from_value(json!({"kind": "Static", "args": {
        "kind": "Ordinary", "affected": subject,
        "changes": [{"kind": "Rule", "args": {"Unique": "LethalDamageUsesPower"}}]
    }}))
    .unwrap()
}

#[test]
fn printed_rule_keeps_the_live_selector_and_renders_its_meaning() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source(), &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            decode_static_operations(&ability.program)
                .is_ok_and(|operations| operations == [StaticOperation::LethalDamageUsesPower])
        })
        .expect("selected lethal-damage restriction");
    let selector = ability.static_selector.as_ref().expect("live selector");
    assert_eq!(selector.permanent_types, [crate::PermanentType::Creature]);
    assert_eq!(selector.type_match, crate::StaticTypeMatch::Any);
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
    assert_eq!(selector.object_relation, StaticObjectRelation::Any);
    assert!(selector.excluded_permanent_types.is_empty());
    assert!(selector.subtypes.is_empty());
    assert_eq!(selector.supertype, None);
    assert_eq!(selector.color, None);
    assert!(!selector.color_negated);
    assert_eq!(selector.tapped, None);
    assert_eq!(selector.source_tapped, None);
    assert_eq!(selector.object_filter, None);
    assert!(!selector.attacking && !selector.blocking);
    assert_eq!(selector.predicate, None);

    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let contributions: Vec<_> = catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions)
        .filter(|contribution| {
            decode_static_operations(catalog.program(contribution.program).unwrap())
                .is_ok_and(|operations| operations == [StaticOperation::LethalDamageUsesPower])
        })
        .collect();
    let [contribution] = contributions.as_slice() else {
        panic!("one lethal rule: {contributions:?}")
    };
    let selector = &contribution.selector;
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
    assert_eq!(selector.object_relation, StaticObjectRelation::Any);
    assert_eq!(selector.permanent_types.len(), 1);
    assert!(selector.matches_permanent_types(&catalog.faces[0].type_line.card_types));
    assert!(!selector.matches_permanent_types(&[]));
    assert!(selector.excluded_permanent_types.is_empty());
    assert!(selector.subtypes.is_empty());
    assert_eq!(selector.supertype, None);
    assert_eq!(selector.color, None);
    assert!(!selector.color_negated);
    assert_eq!(selector.tapped, None);
    assert_eq!(selector.source_tapped, None);
    assert_eq!(selector.object_filter, None);
    assert!(!selector.attacking && !selector.blocking);
    assert_eq!(selector.predicate, None);
    assert_eq!(contribution.condition, None);
    assert_eq!(contribution.value, None);
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), TEXT);
}

#[test]
fn lethal_rule_refuses_subjects_outside_its_represented_form() {
    let mut without_controller = subject();
    without_controller["Objects"]["args"]["filter"]["args"]
        .as_array_mut()
        .unwrap()
        .pop();
    let mut artifact = subject();
    artifact["Objects"]["args"]["filter"]["args"][0]["args"] = json!("Artifact");
    let mut extra_filter = subject();
    extra_filter["Objects"]["args"]["filter"]["args"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind": "CardType", "args": "Creature"}));
    let mut stack = subject();
    stack["Objects"]["args"]["scope"] = json!({"Shared": "Stack"});
    let source_only = json!({"Objects": {"kind": "One", "args": {"kind": "Source"}}});
    for affected in [
        without_controller,
        artifact,
        extra_filter,
        stack,
        source_only,
    ] {
        let ability = rule(&affected);
        let mut lowering = Lowering::default();
        let result = frame::lower_ability(&mut lowering, &ability);
        assert!(result.is_err(), "accepted {affected}: {result:?}");
        let refusals = lowering.into_refusals();
        assert!(
            refusals.iter().any(|refusal| {
                refusal.form.starts_with("EffectSubjects")
                    && refusal.capability == super::NodeCapability::Slot("lethal damage subject")
            }),
            "{affected}: {refusals:?}"
        );
    }
}

#[test]
fn printed_ast_directly_lowers_to_one_unit_restriction() {
    let mut lowering = Lowering::default();
    let result = frame::lower_ability(&mut lowering, &rule(&subject())).unwrap();
    let NodeAbility::Static(node) = result else {
        panic!("expected static node")
    };
    assert!(node.contribution.is_some());
    assert_eq!(
        decode_static_operations(&node.program).unwrap(),
        [StaticOperation::LethalDamageUsesPower]
    );
    assert!(lowering.into_refusals().is_empty());
}
