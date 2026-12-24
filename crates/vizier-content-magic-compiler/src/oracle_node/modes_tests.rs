use oracle_ir_grammar::model::ir;
use serde_json::json;

use crate::oracle_node::CompilePath;

#[test]
fn vannifar_cloak_and_colorless_counters_lower_as_modes() {
    use vizier_rules::{CloakProcedure, Operation, ProposalKind};
    let source: crate::CardSource = serde_json::from_value(json!({
        "oracle_id":"e8aa0d7d-e5f6-4d66-bdc1-315483e1b256", "name":"Vannifar, Evolved Enigma",
        "layout":"normal", "mana_cost":"{2}{G}{U}", "type_line":"Legendary Creature — Phyrexian Elf Ooze",
        "power":"3", "toughness":"4", "keywords":["Cloak"],
        "oracle_text":"At the beginning of combat on your turn, choose one —\n• Cloak a card from your hand. (Put it onto the battlefield face down as a 2/2 creature with ward {2}. Turn it face up any time for its mana cost if it's a creature card.)\n• Put a +1/+1 counter on each colorless creature you control."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(ability.modes.len(), 2);
    let cloak = vizier_content_magic::cloak_program::decode(&ability.modes[0].program).unwrap();
    assert_eq!(cloak.procedure, CloakProcedure::Hand);
    assert_eq!(cloak.amount, 1);
    assert_eq!(cloak.bound, 1);
    assert!(
        ability
            .spec
            .mode_choice
            .as_ref()
            .unwrap()
            .extension
            .object_choices
            .is_empty()
    );
    assert!(ability.modes[1].program.operations.iter().any(|op| matches!(op,
        Operation::Simultaneous { operations, .. } if operations.iter().any(|op| matches!(op,
            Operation::ForEach { operations, .. } if operations.iter().any(|op| matches!(op,
                Operation::ProposeEvent { kind: ProposalKind::CounterChange, .. }))
        ))
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn face_down_selection_refuses_a_different_prepared_binding() {
    let operation: ir::Operation = serde_json::from_value(json!({"kind":"WithSelections","args":{
        "steps":[{"binding":0,"chooser":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},"objects":{"kind":"Zone","args":{"scope":{"Players":{"zone":"Hand","players":{"kind":"One","args":{"kind":"AbilityController"}}}},"kind":"Card","filter":{"kind":"Any"}}}}],
        "action":{"kind":"Manifest","args":{"actor":{"kind":"One","args":{"kind":"AbilityController"}},"cloak":true,"source":{"Cards":{"kind":"Prepared","args":1}},"entry":{"controller":null,"counters":[],"states":[],"tapped":false}}}
    }})).unwrap();
    assert!(
        crate::oracle_node::operation::lower_operation(
            &mut crate::oracle_node::context::Lowering::default(),
            &mut crate::oracle_node::bindings::Scope {
                triggered_mode: true,
                ..Default::default()
            },
            &operation
        )
        .is_err()
    );
}

#[test]
fn triggered_mode_reads_attachment_at_resolution() {
    use vizier_rules::{ActionKind, Operation, QueryKind, ValueType};
    let source: crate::CardSource = serde_json::from_value(json!({
        "oracle_id":"311666bf-705b-4f78-a0b3-0d5bf46db205",
        "name":"Quiet Disrepair", "layout":"normal", "type_line":"Enchantment — Aura",
        "mana_cost":"{1}{G}", "keywords":["Enchant"],
        "oracle_text":"Enchant artifact or enchantment\nAt the beginning of your upkeep, choose one —\n• Destroy enchanted permanent.\n• You gain 2 life."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[1];
    assert!(ability.uses_attached_object);
    assert_eq!(ability.modes.len(), 2);
    let destroy = &ability.modes[0].program;
    assert!(
        destroy
            .parameters
            .iter()
            .any(|p| p.value_type == ValueType::Object)
    );
    assert!(destroy.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::AttachedObject,
            ..
        }
    )));
    assert!(destroy.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn triggered_mode_does_not_bind_an_unrelated_attachment() {
    use crate::oracle_node::bindings::{Bindings, Scope};
    let mut scope = Scope {
        triggered_mode: true,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    let object = ir::ObjectRef::AttachedTo(Box::new(ir::ObjectRef::Candidate));
    assert!(
        crate::oracle_node::objects::lower_object(
            &mut crate::oracle_node::context::Lowering::default(),
            &mut scope,
            &object
        )
        .is_err()
    );
}

#[test]
fn attached_target_host_reads_the_validated_target_and_refuses_other_bindings() {
    use crate::oracle_node::bindings::{Extent, Scope};
    use crate::oracle_node::context::Lowering;
    use vizier_rules::{Operation, ProgramKind, QueryKind, ValueType};
    let object = ir::ObjectRef::AttachedTo(Box::new(ir::ObjectRef::Target {
        slot: ir::TargetSlot(0),
        index: 0,
    }));
    let mut scope = Scope::default();
    let target = scope.emitter.parameter(ValueType::Target);
    scope.bindings.bind_target(0, 0, target, true);
    let host =
        crate::oracle_node::objects::lower_object(&mut Lowering::default(), &mut scope, &object)
            .unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(matches!(program.operations.as_slice(), [
        Operation::Query { out: attachment, kind: QueryKind::TargetObject, inputs },
        Operation::Query { out: current_host, kind: QueryKind::AttachedObject, inputs: host_inputs },
        Operation::AsTarget { out, input }, Operation::Return,
    ] if inputs.as_slice() == [target] && host_inputs.as_slice() == [*attachment]
        && *out == host && *input == *current_host));
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    let mut later = Scope {
        extent: Extent::Step,
        ..Scope::default()
    };
    let target = later.emitter.parameter(ValueType::Target);
    later.bindings.bind_target(0, 0, target, true);
    assert!(
        crate::oracle_node::objects::lower_object(&mut Lowering::default(), &mut later, &object)
            .is_err()
    );
    let source = ir::ObjectRef::AttachedTo(Box::new(ir::ObjectRef::Source));
    assert!(
        crate::oracle_node::objects::lower_object(
            &mut Lowering::default(),
            &mut Scope::default(),
            &source
        )
        .is_err()
    );
}

#[test]
fn normal_target_program_and_catalog_remain_admissible() {
    let source = crate::oracle_node::tests::probe_source("Instant", "Destroy target creature.");
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(ability.spec.targets.len(), 1);
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::DestroyObject,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn commander_count_lowers_modes_and_preserves_announcement_metadata() {
    let text = "Choose one. If you control a commander as you cast this spell, you may choose both instead.\n• Target player draws X cards.\n• Target player mills twice X cards.";
    let card = serde_json::from_value(json!({
        "oracle_id":"00000000-0000-4000-8000-000000009033",
        "name":"Conditional Choice", "layout":"normal", "type_line":"Instant",
        "mana_cost":"{X}{2}{U}", "oracle_text":text
    }))
    .unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let compiled = result.unwrap();
    let ability = &compiled.abilities[0];
    let choice = ability.spec.mode_choice.as_ref().unwrap();
    assert!(choice.extension.commander_both);
    assert_eq!(
        (choice.minimum, choice.maximum, ability.modes.len()),
        (1, 2, 2)
    );
    assert_eq!(ability.modes[0].targets.len(), 1);
    assert_eq!(ability.modes[1].targets.len(), 1);
    assert_ne!(ability.modes[0].program, ability.modes[1].program);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}

#[test]
fn commander_count_rejects_other_thresholds_and_players() {
    let mut count = json!({
        "minimum":{"kind":"Constant","args":1},
        "maximum":{"kind":"Conditional","args":{
            "condition":{"kind":"Compare","args":{
                "left":{"kind":"CountObjects","args":{"kind":"Zone","args":{
                    "scope":{"Players":{"zone":"Battlefield","players":{"kind":"One","args":{"kind":"AbilityController"}}}},
                    "kind":"Permanent","filter":{"kind":"State","args":"Commander"}}}},
                "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}}},
            "then":{"kind":"Constant","args":2},"otherwise":{"kind":"Constant","args":1}}}
    });
    let accepts = |value: &serde_json::Value| {
        let count: ir::ModeCount = serde_json::from_value(value.clone()).unwrap();
        super::commander_both(&count)
    };
    assert!(accepts(&count));
    count["maximum"]["args"]["condition"]["args"]["test"]["args"]["value"]["args"] = json!(2);
    assert!(!accepts(&count));
    count["maximum"]["args"]["condition"]["args"]["test"]["args"]["value"]["args"] = json!(1);
    count["maximum"]["args"]["condition"]["args"]["left"]["args"]["args"]["scope"]["Players"]["zone"] =
        json!("Hand");
    assert!(!accepts(&count));
}
