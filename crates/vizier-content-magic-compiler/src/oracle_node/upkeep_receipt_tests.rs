use crate::oracle_node::CompilePath;
use vizier_rules::{ActionKind, Operation, ProposalKind};

#[test]
fn opponent_sacrifice_after_declined_payment_has_staged_tap() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = crate::oracle_node::tests::probe_source(
        "Creature — Demon",
        "At the beginning of your upkeep, unless you pay {B}{B}{B}, tap this creature and sacrifice a land of an opponent's choice.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    let payment = trigger.resolution_payment.as_ref().unwrap();
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    let sacrifice = trigger.resolution_sacrifice.as_ref().unwrap();
    assert_eq!(
        sacrifice.chooser,
        crate::ResolutionSacrificeChooser::OpponentChosenByAbilityController
    );
    assert_eq!(
        sacrifice.predicate,
        crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Land])
    );
    assert_eq!(sacrifice.minimum, 1);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = &catalog.abilities[0];
    assert!(ability.resolution_payment.is_some());
    assert!(ability.resolution_sacrifice.is_some());
    let program = catalog
        .program(ability.programs.resolution.unwrap())
        .unwrap();
    assert!(matches!(program.operations.as_slice(), [
        Operation::ValidateTarget { target, target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC },
        Operation::ConstBool { out, value: true },
        Operation::ApplyAction { kind: ActionKind::SetObjectTapped, inputs, continuation_slot: None, item_bound: 1 },
        Operation::Return,
    ] if inputs.as_slice() == [*target, *out]));
}

#[test]
fn opponent_sacrifice_requires_matching_prepared_binding() {
    use super::super::{
        bindings::{Bindings, Resolution, Scope},
        context::Lowering,
    };
    use oracle_ir_grammar::model::ir;
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({"kind":"WithSelections","args":{
        "steps":[{"binding":0,"chooser":{"Players":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}}},"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},"objects":{"kind":"Matching","args":{"filter":{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}},"objects":{"kind":"Zone","args":{"filter":{"kind":"CardType","args":"Land"},"kind":"Permanent","scope":{"Shared":"Battlefield"}}}}}}],
        "action":{"kind":"Sacrifice","args":{"choose":null,"objects":{"kind":"Prepared","args":1},"players":{"kind":"One","args":{"kind":"AbilityController"}}}}
    }})).unwrap();
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    let mut lowering = Lowering::default();
    assert!(
        super::super::operation::lower_operation(&mut lowering, &mut scope, &operation).is_err()
    );
    assert!(scope.controller_sacrifice.is_none());
}

#[test]
fn normal_upkeep_payment_damage_receipt_and_tap() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "At the beginning of your upkeep, this creature deals 3 damage to you unless you discard a card. If it deals damage to you this way, tap it.",
        "At the beginning of your upkeep, this creature deals 5 damage to you unless you sacrifice a creature other than this creature. If this creature deals damage to you this way, tap it.",
    ] {
        let source = crate::oracle_node::tests::probe_source("Creature — Demon", text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let ability = &card.abilities[0];
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert!(trigger.resolution_payment.is_some() || trigger.resolution_sacrifice.is_some());
        let ops = &ability.program.operations;
        let damage = ops
            .iter()
            .position(|op| {
                matches!(
                    op,
                    Operation::ProposeEventWithResult {
                        kind: ProposalKind::Damage,
                        ..
                    }
                )
            })
            .unwrap();
        let tap = ops
            .iter()
            .position(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::SetObjectTappedIfDamageDealtToTarget,
                        ..
                    }
                )
            })
            .unwrap();
        assert!(damage < tap);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let executable = catalog
            .program(catalog.abilities[0].programs.resolution.unwrap())
            .unwrap();
        assert!(executable.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTappedIfDamageDealtToTarget,
                ..
            }
        )));
    }
}

#[test]
fn upkeep_mill_payment_preserves_declined_branch() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = crate::oracle_node::tests::probe_source(
        "Creature — Beast",
        "At the beginning of your upkeep, sacrifice this creature unless you mill two cards.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let payment = card.abilities[0]
        .spec
        .trigger
        .as_ref()
        .unwrap()
        .resolution_payment
        .as_ref()
        .unwrap();
    assert!(matches!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::MillCards { count: 2 }
    ));
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let program = catalog
        .program(catalog.abilities[0].programs.resolution.unwrap())
        .unwrap();
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::SacrificeObject,
            ..
        }
    )));
}

#[test]
fn receipt_binding_rejects_different_damage_result() {
    use super::super::bindings::{Bindings, Resolution, Scope};
    let mut program: oracle_ir_grammar::model::ir::Program = serde_json::from_value(serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":1,"operation":{"kind":"DealDamage","args":{"source":{"kind":"Source"},"recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"AbilityController"}}},"amount":{"kind":"Constant","args":3},"preventable":true,"rider":null,"additional":[]}}}},
        {"kind":"If","args":{"condition":{"kind":"Compare","args":{"left":{"kind":"CountPlayers","args":{"kind":"Intersection","args":[{"kind":"DamagedBy","args":2},{"kind":"One","args":{"kind":"AbilityController"}}]}},"test":{"kind":"Compare","args":{"comparison":"Greater","value":{"kind":"Constant","args":0}}}}},"then":{"instructions":[{"kind":"Effect","args":{"result":3,"operation":{"kind":"SetTapped","args":{"objects":{"kind":"One","args":{"kind":"Source"}},"tapped":true}}}}]},"otherwise":{"instructions":[]}}}
    ]})).unwrap();
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    assert!(
        super::super::operation::damage_receipt_tap(&mut scope, &program.instructions).is_none()
    );
    if let oracle_ir_grammar::model::ir::Instruction::Effect { result, .. } =
        &mut program.instructions[0]
    {
        result.0 = 2;
    }
    assert!(
        super::super::operation::damage_receipt_tap(&mut scope, &program.instructions)
            .unwrap()
            .is_ok()
    );
}
