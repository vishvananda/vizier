use super::*;

fn operation() -> ir::Operation {
    serde_json::from_value(serde_json::json!({
        "kind":"CreateContinuousEffect", "args": {
            "source":{"kind":"Source"},
            "affected":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},
            "changes":[{"kind":"PlayerRule","args":{"Decides":"WhichCreaturesBlock"}}],
            "duration":"EndOfCombat", "evaluation":"LiveObjects"
        }
    }))
    .unwrap()
}

#[test]
fn block_controller_rule_binds_player_and_combat_duration() {
    let mut scope = Scope {
        resolution: Resolution::Spell,
        ..Scope::default()
    };
    scope.emitter.begin_body();
    super::super::operation::lower_operation(&mut Lowering::default(), &mut scope, &operation())
        .unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    let [controller] = program.parameters.as_slice() else {
        panic!("controller parameter")
    };
    assert_eq!(controller.value_type, ValueType::Player);
    assert!(matches!(program.operations.as_slice(), [
        Operation::AsTarget { out: target, input },
        Operation::ConstDuration { out: duration, value: DurationKind::UntilEndOfCombat },
        Operation::ConstCapturedRule { out: rule, value: CapturedRuleKind::ControlBlockers },
        Operation::ApplyAction { kind: ActionKind::CreateRuleEffect, inputs, continuation_slot: None, item_bound: 1 },
        Operation::Return,
    ] if input == controller && inputs.as_slice() == [*rule, *target, *duration]));
}

#[test]
fn block_controller_rule_refuses_other_subjects_and_lifetimes() {
    let original = serde_json::to_value(operation()).unwrap();
    for (field, value) in [
        ("affected", serde_json::json!({"Players":{"kind":"All"}})),
        ("duration", serde_json::json!("Indefinite")),
        ("evaluation", serde_json::json!("Snapshot")),
        ("source", serde_json::json!({"kind":"EventSubject"})),
    ] {
        let mut changed = original.clone();
        changed["args"][field] = value;
        let operation: ir::Operation = serde_json::from_value(changed).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Spell,
            ..Scope::default()
        };
        assert!(
            super::super::operation::lower_operation(
                &mut Lowering::default(),
                &mut scope,
                &operation
            )
            .is_err(),
            "{field}"
        );
    }
}

#[test]
fn block_controller_melee_normal_catalog() {
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"93fc1ff8-6ef0-42a2-b090-ba95b6f3c98e","name":"Melee","layout":"normal","mana_cost":"{4}{R}","type_line":"Instant","oracle_text":"Cast this spell only during combat on your turn before blockers are declared.\nYou choose which creatures block this combat and how those creatures block.\nWhenever a creature attacks and isn't blocked this combat, untap it and remove it from combat."}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    assert_eq!(
        path,
        crate::oracle_node::CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let observer = card
        .abilities
        .iter()
        .find(|ability| ability.spec.trigger.is_some())
        .expect("combat observer");
    assert!(observer.intrinsic && observer.link.is_none());
    let trigger = observer.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::AttackerUnblocked);
    assert_eq!(trigger.subject, crate::TriggerSubject::CombatAttacker);
    assert_eq!(trigger.controller_scope, crate::TriggerControllerScope::Any);
    assert_eq!(
        observer.program,
        crate::compiler_triggers::lowering::unblocked_attacker_program()
    );
    assert!(
        card.abilities
            .iter()
            .any(|ability| ability.mechanic_id == "casting.condition")
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let observer = catalog
        .abilities
        .iter()
        .find(|ability| ability.trigger.is_some())
        .unwrap();
    let vizier_content_magic::AbilityOwner::Face(face) = observer.owner else {
        panic!("printed observer")
    };
    assert!(catalog.face(face).unwrap().abilities.contains(&observer.id));
    assert!(
        catalog
            .abilities
            .iter()
            .filter_map(|ability| ability.programs.resolution)
            .filter_map(|id| catalog.program(id))
            .any(|program| program.operations.iter().any(|op| matches!(
                op,
                Operation::ConstCapturedRule {
                    value: CapturedRuleKind::ControlBlockers,
                    ..
                }
            )))
    );
}

#[test]
fn block_controller_melee_observer_requires_the_event_object_and_combat_duration() {
    let valid = serde_json::json!({"kind":"CreateTrigger","args":{
        "announcement":{"modes":null,"targets":[]},
        "duration":"EndOfCombat","once":false,"intervening_if":null,
        "event":{"Object":{"event":"AttacksAndIsNotBlocked","objects":{"kind":"CardType","args":"Creature"}}},
        "body":{"instructions":[
          {"kind":"Effect","args":{"result":2,"operation":{"kind":"SetTapped","args":{"objects":{"kind":"One","args":{"kind":"EventSubject"}},"tapped":false}}}},
          {"kind":"Effect","args":{"result":3,"operation":{"kind":"Keyword","args":{"actor":{"kind":"One","args":{"kind":"AbilityController"}},"action":{"RemoveFromCombat":{"object":{"kind":"EventSubject"}}}}}}}
        ]}
    }});
    let lower = |value| {
        let mut scope = Scope {
            resolution: Resolution::Spell,
            whole_step: true,
            final_step: true,
            ..Scope::default()
        };
        scope.emitter.begin_body();
        super::super::operation::lower_operation(
            &mut Lowering::default(),
            &mut scope,
            &serde_json::from_value(value).unwrap(),
        )
    };
    lower(valid.clone()).unwrap();
    for (path, value) in [
        ("/args/once", serde_json::json!(true)),
        ("/args/duration", serde_json::json!("EndOfTurn")),
        (
            "/args/body/instructions/0/args/operation/args/tapped",
            serde_json::json!(true),
        ),
        (
            "/args/body/instructions/0/args/operation/args/objects/args/kind",
            serde_json::json!("Source"),
        ),
        (
            "/args/body/instructions/1/args/operation/args/action/RemoveFromCombat/object/kind",
            serde_json::json!("Source"),
        ),
    ] {
        let mut changed = valid.clone();
        *changed.pointer_mut(path).unwrap() = value;
        assert!(lower(changed).is_err(), "{path}");
    }
}

#[test]
fn a_choice_for_opposing_creatures_covers_no_other_blockers() {
    let mut value = serde_json::to_value(operation()).unwrap();
    value["args"]["changes"][0]["args"] = serde_json::to_value(ir::PlayerRule::Decides(
        ir::GameDecision::HowCreaturesBlock(ir::ObjectFilter::AllOf(vec![
            ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature),
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(
                ir::PlayerRef::AbilityController,
            )),
        ])),
    ))
    .unwrap();
    let operation: ir::Operation = serde_json::from_value(value).unwrap();
    let mut scope = Scope {
        resolution: Resolution::Spell,
        ..Scope::default()
    };
    scope.emitter.begin_body();
    super::super::operation::lower_operation(&mut Lowering::default(), &mut scope, &operation)
        .unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ConstCapturedRule {
            value: CapturedRuleKind::ControlOpposingBlockers,
            ..
        }
    )));
}
