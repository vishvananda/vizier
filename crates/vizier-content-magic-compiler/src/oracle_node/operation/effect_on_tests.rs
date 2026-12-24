use super::*;

#[test]
fn creature_damage_protection_compiles_to_deployed_action() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000dc11",
        "name":"Damage Probe", "layout":"normal", "mana_cost":"{X}{R}",
        "type_line":"Sorcery", "keywords":[],
        "oracle_text":"Damage Probe deals X damage to any target. If Damage Probe would deal damage to a creature, that damage can't be prevented or dealt instead to another permanent or player."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let program = &card.abilities[0].program;
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::DealTargetDamageUnpreventableIfCreature, inputs, .. }
            if inputs.len() == 2 && inputs[0].value_type == ValueType::Target && inputs[1].value_type == ValueType::Int)));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn creature_damage_protection_refuses_other_operand_and_damage() {
    let mut operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"EffectOn","args":{"subject":{"Objects":{"kind":"One","args":{"kind":"Source"}}},
        "effects":[{"kind":"Term","args":{"family":"SpellEffect","form":"DamageToPermanentsCantBePreventedOrRedirected",
        "operands":[{"kind":"Objects","args":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"CardType","args":"Creature"}}}}]}}],"until":null}
    })).unwrap();
    let mut scope = Scope {
        resolution: super::super::bindings::Resolution::Spell,
        ..Scope::default()
    };
    lower_operation(&mut Lowering::default(), &mut scope, &operation).unwrap();
    let damage: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"DealDamage","args":{"source":{"kind":"Source"},"recipients":{"kind":"Targets","args":0},
        "amount":{"kind":"Constant","args":2},"preventable":true,"rider":null,"additional":[]}
    })).unwrap();
    assert!(lower_operation(&mut Lowering::default(), &mut scope, &damage).is_err());
    if let ir::Operation::EffectOn { until, .. } = &mut operation {
        *until = Some(ir::Duration::EndOfTurn);
    }
    assert!(lower_operation(&mut Lowering::default(), &mut Scope::default(), &operation).is_err());
}

#[test]
fn phasing_refuses_unbound_subject_and_wrong_duration() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"EffectOn", "args": {
            "subject":{"Objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
            "effects":[{"kind":"Vocabulary","args":{"family":"PhasedOutEffect","form":"TapAsPhasesIn"}}],
            "until":{"WhileOnBattlefield":{"kind":"Source"}}
        }
    })).unwrap();
    assert!(lower_operation(&mut Lowering::default(), &mut Scope::default(), &operation).is_err());
    let mut wrong = operation.clone();
    if let ir::Operation::EffectOn { until, .. } = &mut wrong {
        *until = Some(ir::Duration::EndOfTurn);
    } else {
        panic!("expected effect on");
    }
    assert!(lower_operation(&mut Lowering::default(), &mut Scope::default(), &wrong).is_err());
}
