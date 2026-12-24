use oracle_ir_grammar::model::ir;
use serde_json::{Value, json};
use vizier_rules::IntegerComparison;

use super::lower;
use crate::{ActivationConditionValue as ValueKind, oracle_node::CompilePath};

fn condition(qualifier: &Value) -> Value {
    json!({"kind":"Compare", "args":{
        "left":{"kind":"CountObjects","args":{"kind":"Zone","args":{
            "kind":"Permanent", "scope":{"Players":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"zone":"Battlefield"}},
            "filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},qualifier]}
        }}},
        "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}
    }})
}

fn parsed(value: Value) -> ir::Condition {
    serde_json::from_value(value).unwrap()
}

fn power(value: i64) -> Value {
    json!({"kind":"Property","args":{"property":"Power","test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":value}}}}})
}

#[test]
fn controlled_creature_gates_preserve_operands_and_scope() {
    for threshold in [-2, 0, 4, 9] {
        let result = lower(&parsed(condition(&power(threshold)))).unwrap();
        assert_eq!(
            result.value,
            ValueKind::ActivatorControlsCreaturePowerAtLeast(threshold)
        );
        assert_eq!(
            (result.comparison, result.operand),
            (IntegerComparison::GreaterThanOrEqual, 1)
        );
    }
    let flying = json!({"kind":"HasKeyword","args":{"kind":"Flying"}});
    let result = lower(&parsed(condition(&flying))).unwrap();
    assert_eq!(result.value, ValueKind::ActivatorControlsCreatureWithFlying);

    let mut shared = condition(&flying);
    let zone = &mut shared["args"]["left"]["args"]["args"];
    zone["scope"] = json!({"Shared":"Battlefield"});
    zone["filter"]["args"].as_array_mut().unwrap().push(
        json!({"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}),
    );
    assert_eq!(
        lower(&parsed(shared)).unwrap().value,
        ValueKind::ActivatorControlsCreatureWithFlying
    );
}

#[test]
fn controlled_creature_gates_refuse_unrepresentable_operands() {
    let base = condition(&power(4));
    let mut cases = Vec::new();
    let mut value = base.clone();
    value["args"]["test"]["args"]["value"]["args"] = json!(2);
    cases.push(value);
    let mut value = base.clone();
    value["args"]["left"]["args"]["args"]["scope"]["Players"]["zone"] = json!("Graveyard");
    cases.push(value);
    let mut value = base.clone();
    value["args"]["left"]["args"]["args"]["scope"]["Players"]["players"]["args"]["kind"] =
        json!("Active");
    cases.push(value);
    let mut value = base.clone();
    value["args"]["left"]["args"]["args"]["filter"]["args"][1] =
        json!({"kind":"HasKeyword","args":{"kind":"Trample"}});
    cases.push(value);
    let mut value = base;
    value["args"]["left"]["args"]["args"]["filter"]["args"][1]["args"]["test"]["args"]["comparison"] =
        json!("LessOrEqual");
    cases.push(value);
    for value in cases {
        assert!(lower(&parsed(value)).is_none());
    }
}

#[test]
fn creature_power_mana_activation_compiles_through_normal_node_path() {
    let source: crate::CardSource = serde_json::from_value(json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f898", "name":"Power Mana Test",
        "layout":"normal", "type_line":"Creature — Elf Druid", "mana_cost":"{1}{G}",
        "power":"1", "toughness":"2", "keywords":["Ferocious"],
        "oracle_text":"Ferocious — {T}: Add {G}{G}. Activate only if you control a creature with power 4 or greater."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let node = result.unwrap();
    assert!(
        node.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::AddResource,
                    ..
                }
            ))
    );
    let activation = node.abilities[0].spec.activation.as_ref().unwrap();
    assert!(activation.mana_ability && activation.taps_source);
    assert_eq!(
        activation.conditions[0].value,
        ValueKind::ActivatorControlsCreaturePowerAtLeast(4)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn controlled_flying_activation_compiles_through_normal_node_path() {
    let source: crate::CardSource = serde_json::from_value(json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f899", "name":"Flying Gate Test",
        "layout":"normal", "type_line":"Creature — Goblin", "mana_cost":"{1}{R}",
        "power":"2", "toughness":"2", "keywords":[],
        "oracle_text":"{R}: This creature gains flying until end of turn. Activate only if you control a creature with flying."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let node = result.unwrap();
    assert!(!node.abilities[0].continuous_programs.is_empty());
    let activation = node.abilities[0].spec.activation.as_ref().unwrap();
    assert!(!activation.mana_ability);
    assert_eq!(
        activation.conditions[0].value,
        ValueKind::ActivatorControlsCreatureWithFlying
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn controller_condition_refuses_other_activation_authorities() {
    let limits = ir::ActivationLimits {
        once: false,
        once_each_turn: false,
        sorcery: false,
        condition: Some(parsed(condition(&power(4)))),
        activators: Some(ir::PlayerSet::All),
        keyword: None,
        modifiers: Vec::new(),
    };
    let mut lowering = crate::oracle_node::context::Lowering::default();
    assert!(
        crate::oracle_node::activation::lower_activation(
            &mut lowering,
            &ir::ActivationOrigin::Ordinary,
            &ir::Cost {
                parts: vec![ir::CostPart::TapSymbol]
            },
            &limits,
        )
        .is_err()
    );
}

#[test]
fn controller_condition_preserves_timing_and_tracking() {
    let limits = ir::ActivationLimits {
        once: false,
        once_each_turn: true,
        sorcery: true,
        condition: Some(parsed(condition(&power(6)))),
        activators: None,
        keyword: None,
        modifiers: Vec::new(),
    };
    let mut lowering = crate::oracle_node::context::Lowering::default();
    let activation = crate::oracle_node::activation::lower_activation(
        &mut lowering,
        &ir::ActivationOrigin::Ordinary,
        &ir::Cost {
            parts: vec![ir::CostPart::TapSymbol],
        },
        &limits,
    )
    .unwrap();
    assert_eq!(activation.timing, crate::ActivationTiming::Sorcery);
    assert_eq!(activation.tracking, crate::ActivationTracking::OnceEachTurn);
    assert_eq!(
        activation.conditions[0].value,
        ValueKind::ActivatorControlsCreaturePowerAtLeast(6)
    );
}

fn limits(condition: &Value, sorcery: bool, activators: &Value) -> ir::ActivationLimits {
    serde_json::from_value(json!({
        "once":false,"once_each_turn":false,"sorcery":sorcery,"activators":activators,
        "keyword":null,"modifiers":[],"condition":condition
    }))
    .unwrap()
}

fn controls(players: &str, zone: &str, subtype: &str) -> Value {
    json!({"kind":"Compare","args":{
        "left":{"kind":"CountObjects","args":{"kind":"Zone","args":{
            "kind":"Permanent",
            "scope":{"Players":{"players":{"kind":"One","args":{"kind":players}},"zone":zone}},
            "filter":{"kind":"Subtype","args":subtype}
        }}},
        "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}
    }})
}

fn lowered(limits: &ir::ActivationLimits) -> Option<crate::oracle_node::limits::NodeLimits> {
    crate::oracle_node::limits::lower_limits(
        &mut crate::oracle_node::context::Lowering::default(),
        limits,
    )
    .ok()
}

#[test]
fn a_condition_without_a_fixed_form_becomes_the_ability_program() {
    let dragon = controls("AbilityController", "Battlefield", "Dragon");
    for activators in [Value::Null, json!({"kind":"All"})] {
        let result = lowered(&limits(&dragon, true, &activators)).unwrap();
        assert_eq!(result.timing, crate::ActivationTiming::Sorcery);
        assert!(result.condition_program.is_some());
        assert_eq!(result.conditions.len(), 1);
        assert_eq!(
            result.conditions[0].value,
            ValueKind::AbilityConditionProgram
        );
    }
}

#[test]
fn a_window_and_a_condition_keep_both_restrictions() {
    let upkeep = json!({"kind":"PlayerState","args":{
        "player":{"kind":"AbilityController"},"state":"InTheirUpkeep"}});
    let both = json!({"kind":"AllOf","args":[
        upkeep, controls("AbilityController", "Battlefield", "Dragon")]});
    let result = lowered(&limits(&both, false, &Value::Null)).unwrap();
    assert_eq!(
        result.timing,
        crate::ActivationTiming::during_step(crate::TriggerStep::Upkeep, true)
    );
    assert_eq!(
        result.conditions[0].value,
        ValueKind::AbilityConditionProgram
    );
    // Two timings cannot combine.
    assert!(lowered(&limits(&both, true, &Value::Null)).is_none());
}

#[test]
fn unsupported_windows_and_hidden_cards_stay_refused() {
    let dragon = controls("AbilityController", "Battlefield", "Dragon");
    // The first end step of a turn is a fact of the turn that a condition
    // reads (rule 513.1).
    let first_end_step = json!({"kind":"Window","args":"FirstEndStep"});
    assert!(lowered(&limits(&first_end_step, false, &Value::Null)).is_some());
    for window in ["BeforeEndStep", "ExtraTurn"] {
        let window = json!({"kind":"Window","args":window});
        assert!(lowered(&limits(&window, false, &Value::Null)).is_none());
        let both = json!({"kind":"AllOf","args":[window, dragon]});
        assert!(lowered(&limits(&both, false, &Value::Null)).is_none());
    }
    // The activator may not look through a library.
    let hidden = controls("AbilityController", "Library", "Dragon");
    assert!(lowered(&limits(&hidden, false, &Value::Null)).is_none());
}

#[test]
fn a_conditional_mana_ability_links_its_program_and_validates() {
    let source: crate::CardSource = serde_json::from_value(json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f89a", "name":"Dragon Gate Test",
        "layout":"normal", "type_line":"Artifact", "mana_cost":"{0}", "keywords":[],
        "oracle_text":"{T}: Add {G}. Activate only if you control a Dragon."
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let node = result.unwrap();
    assert!(node.abilities[0].condition_program.is_some());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert!(
        catalog
            .abilities
            .iter()
            .any(|ability| ability.activation.is_some() && ability.programs.condition.is_some())
    );
}
