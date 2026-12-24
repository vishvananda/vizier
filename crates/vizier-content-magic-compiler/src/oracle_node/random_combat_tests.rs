use super::*;
use crate::gather::Gather as _;
use crate::oracle_node::CompilePath;
use vizier_rules::ProgramKind;

#[test]
fn random_combat_requirement_compiles_and_enters_catalog() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "82d109ea-3421-46eb-9bbf-f7f28b548ea6",
        "name": "Ruhan of the Fomori", "layout": "normal", "mana_cost": "{1}{U}{R}{W}",
        "type_line": "Legendary Creature — Giant Warrior", "power": "7", "toughness": "7",
        "oracle_text": "At the beginning of combat on your turn, choose an opponent at random. Ruhan of the Fomori attacks that player this combat if able."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let program = card.abilities[0].program.clone();
    assert_eq!(
        program,
        vizier_content_magic::attack_player::random_opponent_program()
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = &catalog.abilities[0];
    assert_eq!(
        catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap(),
        &program
    );
}

#[test]
fn random_missing_counter_emits_bounded_typed_action_and_refuses_bad_operands() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"PutChosenCounters", "args": {
            "objects":{"kind":"One", "args":{"kind":"Source"}},
            "choice":{"RandomMissing":[{"Named":"FlyingCounter"},{"PowerToughness":[1,1]}]}
        }
    }))
    .unwrap();
    let mut scope = Scope {
        resolution: super::super::bindings::Resolution::Triggered,
        bindings: super::super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    lower_operation(&mut Lowering::default(), &mut scope, &operation).unwrap();
    let program = scope.emitter.finish(ProgramKind::TriggerResolution);
    let kinds = vizier_rules::RandomMissingCounterKinds::new([
        vizier_rules::CounterKind::Flying,
        vizier_rules::CounterKind::PlusOnePlusOne,
    ])
    .unwrap();
    assert_eq!(
        program,
        vizier_content_magic::random_missing_counter_placement::program(kinds)
    );
    let mut bad = operation.clone();
    if let ir::Operation::PutChosenCounters { objects, .. } = &mut bad {
        *objects = ir::ObjectSet::One(ir::ObjectRef::EventSubject);
    } else {
        panic!("expected counter operation")
    }
    let mut scope = Scope {
        resolution: super::super::bindings::Resolution::Triggered,
        bindings: super::super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    assert!(lower_operation(&mut Lowering::default(), &mut scope, &bad).is_err());
}

/// Rule 706.5: a choice at random needs no later instruction.
#[test]
fn a_random_player_choice_needs_no_combat_consumer() {
    let choice = ir::Operation::ChooseAtRandom {
        kind: ir::ValueKind::Player,
        options: vec![ir::Operand::Players(ir::PlayerSet::OpponentsOf(
            ir::PlayerRef::AbilityController,
        ))],
    };
    let program = ir::Program {
        instructions: vec![ir::Instruction::Effect {
            operation: choice,
            result: ir::ResultId(0),
        }],
    };
    let mut scope = Scope {
        resolution: super::super::bindings::Resolution::Triggered,
        bindings: super::super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    super::super::body::lower_program(&mut Lowering::default(), &mut scope, &program)
        .expect("the general random choice");
    let program = scope
        .emitter
        .finish(vizier_rules::ProgramKind::TriggerResolution);
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
}

#[test]
fn unblocked_source_target_keeps_defender_capture_and_destroy_program() {
    let source = super::super::tests::probe_source(
        "Creature — Thrull",
        "Whenever this creature attacks and isn't blocked, you may sacrifice it. If you do, destroy target creature defending player controls. It can't be regenerated.",
    );
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(
        ability.spec.targets[0].predicate,
        crate::TargetSpecPredicate::DefendingPlayerCreature
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = &catalog.abilities[0];
    let trigger = ability.source_attack_defender_target_trigger().unwrap();
    assert_eq!(trigger.captures, [crate::TriggerCapture::DefendingPlayer]);
    assert!(
        catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap()
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::DestroyObject,
                    ..
                }
            ))
    );
}

/// Every operation of a program, with those of its branches.
fn nested(operations: &[Operation]) -> Vec<&Operation> {
    operations
        .iter()
        .flat_map(|operation| {
            std::iter::once(operation).chain(
                vizier_rules::register_flow::blocks(operation)
                    .into_iter()
                    .flat_map(nested),
            )
        })
        .gather()
}

#[test]
fn unblocked_control_payment_emits_typed_effects_and_defender_capture() {
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"ce936736-915f-44bb-a709-b3bdcf90a3be","name":"Orcish Squatters","layout":"normal","mana_cost":"{4}{R}","type_line":"Creature — Orc","oracle_text":"Whenever this creature attacks and isn't blocked, you may gain control of target land defending player controls for as long as you control this creature. If you do, this creature assigns no combat damage this turn.","power":"2","toughness":"3"}"#).unwrap();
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
    assert_eq!(
        ability.spec.targets[0].predicate,
        crate::TargetSpecPredicate::DefendingPlayerPermanentTypes(vec![crate::PermanentType::Land])
    );
    let operations = nested(&ability.program.operations);
    assert!(operations.iter().any(|op| matches!(op,
    Operation::ConstDuration { value: vizier_rules::DurationKind::WhileConditions(conditions), .. }
        if conditions.as_slice() == [vizier_rules::DurationCondition::ObjectControlledBy {
            object: vizier_rules::DurationObject::Source,
            player: vizier_rules::DurationPlayer::EffectController,
        }])));
    assert!(operations.iter().any(|op| matches!(
        op,
        Operation::ConstCapturedRule {
            value: vizier_rules::CapturedRuleKind::AssignsNoCombatDamage,
            ..
        }
    )));
    assert!(vizier_content_magic::trigger_controller_parameter(&ability.program).is_some());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = &catalog.abilities[0];
    assert_eq!(
        ability
            .source_attack_defender_target_trigger()
            .unwrap()
            .captures,
        [crate::TriggerCapture::DefendingPlayer]
    );
    // The program asks, so the ability has no optional resolution as a whole.
    assert!(
        !ability
            .traits
            .contains(&crate::AbilityTrait::OptionalResolution)
    );
}

#[test]
fn random_missing_counter_card_compiles_with_catalog_program() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"49a46cfa-f2e9-4718-a6cb-47dbb0792b56",
        "name":"Crystalline Giant", "layout":"normal", "mana_cost":"{3}",
        "type_line":"Artifact Creature — Giant", "power":"3", "toughness":"3",
        "oracle_text":"At the beginning of combat on your turn, choose a kind of counter at random that this creature doesn't have on it from among flying, first strike, deathtouch, hexproof, lifelink, menace, reach, trample, vigilance, and +1/+1. Put a counter of that kind on this creature."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let program = card.abilities[0].program.clone();
    assert!(
        vizier_content_magic::random_missing_counter_placement::source_parameter(&program)
            .is_some()
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = &catalog.abilities[0];
    assert_eq!(
        catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap(),
        &program
    );
}

#[test]
fn random_opponent_rejects_wrong_duration() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"CreateContinuousEffect", "args":{
            "source":{"kind":"Source"},
            "affected":{"Objects":{"kind":"One","args":{"kind":"Source"}}},
            "changes":[{"kind":"Rule","args":{"RequireCombat":{
                "action":{"Attack":{"Players":{"kind":"One","args":{"kind":"Chosen"}}}},
                "amount":{"AtLeast":{"kind":"Constant","args":1}}
            }}}],
            "duration":"EndOfTurn", "evaluation":"LiveObjects"
        }
    }))
    .unwrap();
    let mut scope = Scope {
        random_opponent: true,
        final_step: true,
        resolution: super::super::bindings::Resolution::Triggered,
        bindings: super::super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    assert!(lower_operation(&mut Lowering::default(), &mut scope, &operation).is_err());
}
