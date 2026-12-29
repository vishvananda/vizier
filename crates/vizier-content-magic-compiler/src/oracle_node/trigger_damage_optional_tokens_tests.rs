//! An optional token count keeps the damage recipient's actual amount.
use super::*;
use crate::oracle_node::{CompilePath, NodeAbility, NodeBody};
use vizier_rules::{Operation, ProposalKind, ValueType};

const TEXT: &str =
    "Whenever you're dealt damage, you may create that many 1/1 white Soldier creature tokens.";

fn observed() -> (NodeTrigger, NodeBody) {
    let mut audits = super::super::tests::audit("Legendary Creature — Human Soldier", TEXT);
    let Some(NodeAbility::Triggered(ability)) = audits[0].lowered.take() else {
        panic!("damage trigger did not lower: {audits:?}")
    };
    (ability.trigger, ability.body)
}

#[test]
fn optional_creation_uses_the_controller_and_the_recorded_damage_amount() {
    let (trigger, body) = observed();
    assert_eq!(trigger.spec.event, TriggerEventKind::Damage);
    assert_eq!(
        trigger.spec.subject,
        TriggerSubject::DamageRecipientController
    );
    assert!(trigger.alternatives.is_empty());
    assert!(trigger.captures.is_none());
    assert!(body.optional_resolution);
    assert!(optional_damage_tokens(&body));
    let [definition, controller, amount] = body.program.parameters.as_slice() else {
        panic!("parameters")
    };
    assert_eq!(
        [
            definition.value_type,
            controller.value_type,
            amount.value_type
        ],
        [ValueType::Definition, ValueType::Player, ValueType::Int]
    );
    assert!(matches!(body.program.operations.as_slice(), [
        Operation::ProposeEvent { kind: ProposalKind::CreateToken, inputs }, Operation::Return,
    ] if inputs.as_slice() == [*definition, *controller, *amount]));
    let [token] = body.tokens.as_slice() else {
        panic!("one token definition")
    };
    assert_eq!(token.colors, vec![crate::ManaColor::White]);
    assert_eq!(token.permanent_types, vec![crate::PermanentType::Creature]);
    assert_eq!(token.subtypes, vec!["Soldier".to_owned()]);
    assert_eq!((token.power, token.toughness), (1, 1));
}

#[test]
fn event_contract_refuses_other_inputs_and_nested_effects() {
    let (_, body) = observed();
    let mut changed = body.clone();
    changed.optional_resolution = false;
    assert!(!optional_damage_tokens(&changed));
    let mut changed = body.clone();
    changed.event_amount_read = false;
    assert!(!optional_damage_tokens(&changed));
    let mut changed = body.clone();
    changed.program.parameters.swap(1, 2);
    assert!(!optional_damage_tokens(&changed));
    let mut changed = body.clone();
    let Operation::ProposeEvent { inputs, .. } = &mut changed.program.operations[0] else {
        panic!("proposal")
    };
    inputs.swap(1, 2);
    assert!(!optional_damage_tokens(&changed));
    let mut changed = body.clone();
    changed.program.operations.insert(1, Operation::Return);
    assert!(!optional_damage_tokens(&changed));
    let mut changed = body.clone();
    changed.tokens.clear();
    assert!(!optional_damage_tokens(&changed));
}

#[test]
fn printed_darien_compiles_through_the_node_path() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"d05336cb-6157-47e7-942f-43becd67a5bf", "name":"Darien, King of Kjeldor",
        "layout":"normal", "mana_cost":"{4}{W}{W}", "type_line":"Legendary Creature — Human Soldier",
        "power":"3", "toughness":"3", "keywords":[], "oracle_text":TEXT
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| ability.spec.trigger.is_some())
        .unwrap();
    assert_eq!(
        ability.spec.trigger.as_ref().unwrap().subject,
        TriggerSubject::DamageRecipientController
    );
    assert_eq!(
        ability
            .program
            .parameters
            .iter()
            .map(|p| p.value_type)
            .collect::<Vec<_>>(),
        [ValueType::Definition, ValueType::Player, ValueType::Int]
    );
}
