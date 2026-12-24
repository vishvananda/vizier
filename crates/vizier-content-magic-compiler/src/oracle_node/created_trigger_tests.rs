use super::*;
use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

#[test]
fn goblin_flotilla_pair_keyword_compiles_and_links() {
    use super::super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "014ca38f-d4ac-4417-bfa8-785a7d6fce43",
        "name": "Goblin Flotilla", "layout": "normal", "mana_cost": "{1}{U}{U}",
        "type_line": "Creature — Goblin Warrior", "power": "2", "toughness": "2",
        "keywords": ["Islandwalk"],
        "oracle_text": "Islandwalk\nAt the beginning of each combat, unless you pay {R}, whenever this creature blocks or becomes blocked by a creature this combat, that creature gains first strike until end of turn."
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
    let primary =
        card.abilities
            .iter()
            .find(|ability| {
                ability.spec.trigger.as_ref().is_some_and(|trigger| {
                    trigger.step == Some(crate::TriggerStep::BeginningOfCombat)
                })
            })
            .unwrap();
    let payment = primary
        .spec
        .trigger
        .as_ref()
        .unwrap()
        .resolution_payment
        .as_ref()
        .unwrap();
    assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    assert!(
        matches!(&payment.cost, crate::ResolutionPaymentCostSpec::Fixed(cost)
        if cost.symbols == [crate::ManaSymbol::Kind(crate::ManaKind::Red)])
    );
    assert!(matches!(primary.program.operations.as_slice(), [
        Operation::ConstDuration { out: duration, value: vizier_rules::DurationKind::UntilEndOfCombat },
        Operation::AsTarget { out: target, input: source },
        Operation::ApplyAction { kind: ActionKind::CreateDelayedTriggeredAbility, inputs, continuation_slot: None, item_bound: 1 },
        Operation::Return,
    ] if primary.program.parameters.len() == 2
        && *source == primary.program.parameters[0]
        && inputs.as_slice() == [primary.program.parameters[1], *target, *duration]));
    assert_eq!(primary.continuous_programs.len(), 1);
    assert_eq!(
        vizier_content_magic::decode_static_operation(&primary.continuous_programs[0]).unwrap(),
        vizier_content_magic::StaticOperation::GrantCapturedKeyword {
            target_capture: 0,
            keyword_capture: 1
        }
    );
    let companion = card
        .abilities
        .iter()
        .find(|ability| {
            vizier_content_magic::combat_pair_keyword::keyword(&ability.program).is_some()
        })
        .unwrap();
    assert_eq!(
        vizier_content_magic::combat_pair_keyword::keyword(&companion.program),
        Some(crate::GrantedKeyword::FirstStrike.runtime_tag())
    );
    let observed = companion.spec.trigger.as_ref().unwrap();
    assert_eq!(observed.event, crate::TriggerEventKind::BecomesBlocking);
    assert_eq!(
        observed.additional_events,
        [crate::TriggerEventKind::BecomesBlocked]
    );
    assert_eq!(observed.subject, crate::TriggerSubject::Source);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    crate::catalog_ability_shapes(&catalog).unwrap();
}

#[test]
fn created_combat_pair_keyword_refuses_unbound_and_mismatched_operands() {
    let original = serde_json::json!({"kind":"CreateTrigger","args":{
        "event":{"AnyOf":[
            {"Pair":{"event":"BecomesBlockedBy","objects":{"kind":"SameObject","args":{"kind":"Source"}},"others":{"kind":"CardType","args":"Creature"}}},
            {"Pair":{"event":"Blocks","objects":{"kind":"SameObject","args":{"kind":"Source"}},"others":{"kind":"CardType","args":"Creature"}}}
        ]},
        "announcement":{"modes":null,"targets":[]}, "duration":"EndOfCombat", "once":false, "intervening_if":null,
        "body":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{
            "kind":"CreateContinuousEffect","args":{"source":{"kind":"Source"},
                "affected":{"Objects":{"kind":"One","args":{"kind":"BlockPair","args":"Other"}}},
                "changes":[{"kind":"GrantKeyword","args":{"kind":"FirstStrike"}}],
                "duration":"EndOfTurn","evaluation":"Snapshot"}}}}]}
    }});
    for (pointer, value) in [
        ("/args/duration", serde_json::json!("EndOfTurn")),
        ("/args/once", serde_json::json!(true)),
        (
            "/args/event/AnyOf/0/Pair/others/args",
            serde_json::json!("Artifact"),
        ),
        (
            "/args/event/AnyOf/0/Pair/event",
            serde_json::json!("Blocks"),
        ),
        (
            "/args/body/instructions/0/args/operation/args/affected/Objects/args/args",
            serde_json::json!("Attacker"),
        ),
        (
            "/args/body/instructions/0/args/operation/args/duration",
            serde_json::json!("EndOfCombat"),
        ),
        (
            "/args/body/instructions/0/args/operation/args/evaluation",
            serde_json::json!("LiveObjects"),
        ),
    ] {
        let mut changed = original.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        let operation: ir::Operation = serde_json::from_value(changed).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            final_step: true,
            beginning_combat: true,
            declined_combat_payment: true,
            bindings: super::super::super::bindings::Bindings::with_source(),
            ..Scope::default()
        };
        scope.emitter.open_block();
        assert!(
            lower(&mut Lowering::default(), &mut scope, &operation).is_err(),
            "{pointer}"
        );
    }
    let operation: ir::Operation = serde_json::from_value(original).unwrap();
    let mut supported = Scope {
        resolution: Resolution::Triggered,
        final_step: true,
        beginning_combat: true,
        declined_combat_payment: true,
        bindings: super::super::super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    supported.emitter.open_block();
    lower(&mut Lowering::default(), &mut supported, &operation).unwrap();
    assert!(supported.scheduled.is_some());
    assert_eq!(supported.continuous.len(), 1);

    let payment_body = serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{
            "cost":{"parts":[{"Mana":[{"Color":"Red"}]}]}, "optional":true,
            "player":{"kind":"AbilityController"}}}}},
        {"kind":"If","args":{"condition":{"kind":"Not","args":{"kind":"PaymentChosen","args":0}},
            "then":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":operation}}]},
            "otherwise":{"instructions":[]}}}
    ]});
    let lower_payment = |value: serde_json::Value| {
        let program: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            beginning_combat: true,
            bindings: super::super::super::bindings::Bindings::with_source(),
            ..Scope::default()
        };
        scope.emitter.begin_body();
        super::super::super::body::lower_program(&mut Lowering::default(), &mut scope, &program)
    };
    assert!(lower_payment(payment_body.clone()).is_ok());
    let mut wrong_receipt = payment_body.clone();
    *wrong_receipt
        .pointer_mut("/instructions/1/args/condition/args/args")
        .unwrap() = serde_json::json!(1);
    assert!(lower_payment(wrong_receipt).is_err());
    let mut paid_branch = payment_body;
    *paid_branch
        .pointer_mut("/instructions/1/args/condition")
        .unwrap() = serde_json::json!({"kind":"PaymentChosen","args":0});
    assert!(lower_payment(paid_branch).is_err());

    let mut scope = Scope {
        resolution: Resolution::Triggered,
        final_step: true,
        ..Scope::default()
    };
    scope.emitter.open_block();
    assert!(lower(&mut Lowering::default(), &mut scope, &operation).is_err());
}

#[test]
fn battle_cry_block_subscription_compiles_with_typed_programs() {
    use super::super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"b92afdba-5aea-42c8-bdd8-6ba5ff6cba4f", "name":"Battle Cry",
        "layout":"normal", "mana_cost":"{2}{W}", "type_line":"Instant", "keywords":[],
        "oracle_text":"Untap all white creatures you control.\nWhenever a creature blocks this turn, it gets +0/+1 until end of turn."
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
    let primary = card
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Spell)
        .unwrap();
    let [source, ability, controller] = primary.program.parameters.as_slice() else {
        panic!("scheduler parameters");
    };
    assert_eq!(
        (source.value_type, ability.value_type, controller.value_type),
        (ValueType::Object, ValueType::Ability, ValueType::Player)
    );
    let [
        Operation::ResolveRegion {
            out: region,
            kind: vizier_rules::RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt {
            out: type_mask,
            value: creature,
        },
        Operation::Select {
            out: typed,
            selector: vizier_rules::SelectorKind::ObjectsInRegionByCardType,
            inputs: type_inputs,
            ..
        },
        Operation::Select {
            out: subset,
            selector: vizier_rules::SelectorKind::ObjectsInSetControlledByPlayer,
            inputs: controller_inputs,
            ..
        },
        Operation::ConstInt {
            out: color,
            value: white,
        },
        Operation::Select {
            selector: vizier_rules::SelectorKind::ObjectsInSetWithColor,
            inputs: color_inputs,
            ..
        },
        ..,
    ] = primary.program.operations.as_slice()
    else {
        panic!("typed untap selection");
    };
    assert_eq!(
        *creature,
        i64::from(crate::PermanentType::Creature.runtime_bit())
    );
    assert_eq!(*white, i64::from(crate::ManaColor::White.runtime_bit()));
    assert_eq!(type_inputs.as_slice(), &[*region, *type_mask]);
    assert_eq!(controller_inputs.as_slice(), &[*typed, *controller]);
    assert_eq!(color_inputs.as_slice(), &[*subset, *color]);
    assert!(primary.program.operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::CreateDelayedTriggeredAbility, inputs, .. } if inputs.len() == 3)));
    assert!(primary.program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: vizier_rules::DurationKind::UntilEndOfTurn,
            ..
        }
    )));
    assert!(!primary.continuous_programs.is_empty());
    let child =
        card.abilities
            .iter()
            .find(|ability| {
                ability.spec.trigger.as_ref().is_some_and(|trigger| {
                    trigger.event == crate::TriggerEventKind::BecomesBlocking
                })
            })
            .unwrap();
    assert_eq!(
        child.spec.trigger.as_ref().unwrap().subject,
        crate::TriggerSubject::Source
    );
    assert!(
        child
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { value: 1, .. }))
    );
    assert!(child.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn block_payload_refuses_wrong_lifetime_or_subject() {
    let effect: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"CreateContinuousEffect", "args":{
            "source":{"kind":"Source"}, "affected":{"Objects":{"kind":"One","args":{"kind":"EventSubject"}}},
            "changes":[{"kind":"Pump","args":{"power":{"kind":"Constant","args":0},"toughness":{"kind":"Constant","args":1}}}],
            "duration":"EndOfTurn", "evaluation":"Snapshot"
        }
    })).unwrap();
    for (field, value) in [
        ("duration", serde_json::json!("EndOfCombat")),
        (
            "affected",
            serde_json::json!({"Objects":{"kind":"One","args":{"kind":"Source"}}}),
        ),
    ] {
        let mut changed = serde_json::to_value(&effect).unwrap();
        changed["args"][field] = value;
        let changed: ir::Operation = serde_json::from_value(changed).unwrap();
        let mut context = Scope {
            resolution: Resolution::Triggered,
            block_pump: Some(false),
            ..Scope::default()
        };
        assert!(
            super::super::super::operation::lower_operation(
                &mut Lowering::default(),
                &mut context,
                &changed
            )
            .is_err()
        );
    }
}

fn unblocked_counter() -> ir::Operation {
    serde_json::from_value(serde_json::json!({
        "kind":"CreateTrigger", "args": {
            "event":{"Object":{"event":"AttacksAndIsNotBlocked","objects":{"kind":"SameObject","args":{"kind":"Target","args":{"slot":0,"index":0}}}}},
            "duration":"EndOfTurn", "announcement":{"modes":null,"targets":[]},
            "intervening_if":null, "once":false,
            "body":{"instructions":[
                {"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"CreateContinuousEffect","args":{"source":{"kind":"Source"},"affected":{"Objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},"changes":[{"kind":"Rule","args":{"CombatDamage":"NoAssignment"}}],"duration":"EndOfTurn","evaluation":"LiveObjects"}}}},
                {"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"PutCounters","args":{"placements":[{"kind":{"Named":"CubeCounter"},"amount":{"kind":"Constant","args":1},"recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}},"selection":null}]}}}}
            ]}
        }
    })).unwrap()
}

#[test]
fn captured_unblocked_counter_binds_both_payload_operands() {
    let operation = unblocked_counter();
    let mut context = unblocked_scope();
    lower(&mut Lowering::default(), &mut context, &operation).unwrap();
    let child = context.scheduled.take().unwrap();
    if let super::super::super::NodeAbility::Triggered(child) = child.ability {
        assert_eq!(
            child.trigger.spec.event,
            crate::TriggerEventKind::AttackerUnblocked
        );
        assert_eq!(
            child.trigger.spec.subject,
            crate::TriggerSubject::CombatAttacker
        );
        assert!(child.body.program.operations.iter().any(|op| matches!(
            op,
            Operation::ConstCapturedRule {
                value: vizier_rules::CapturedRuleKind::AssignsNoCombatDamage,
                ..
            }
        )));
        assert!(
            child.body.program.operations.iter().any(|op| matches!(op,
            Operation::ConstInt { value, .. } if *value == crate::CounterKind::Cube.runtime_tag()))
        );
        assert!(child.body.program.operations.iter().any(|op| matches!(
            op,
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::CounterChange,
                ..
            }
        )));
    } else {
        panic!("expected triggered ability")
    }

    let mut value = serde_json::to_value(operation).unwrap();
    value["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["placements"][0]["amount"]
        ["args"] = serde_json::json!(2);
    let changed = serde_json::from_value(value).unwrap();
    assert!(lower(&mut Lowering::default(), &mut unblocked_scope(), &changed).is_err());
}

#[test]
fn delifs_cube_compiles_from_nodes_and_builds_catalog() {
    use super::super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"3106ba15-08d7-474c-a384-6848b713ba8d", "name":"Delif's Cube",
        "layout":"normal", "mana_cost":"{1}", "type_line":"Artifact",
        "oracle_text":"{2}, {T}: This turn, when target creature you control attacks and isn't blocked, it assigns no combat damage this turn and you put a cube counter on this artifact.\n{2}, Remove a cube counter from this artifact: Regenerate target creature."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(
        card.abilities.iter().any(
            |ability| ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::CreateDelayedTriggeredAbility,
                    ..
                }
            ))
        )
    );
    assert!(
        card.abilities.iter().any(
            |ability| ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::ConstCapturedRule {
                    value: vizier_rules::CapturedRuleKind::AssignsNoCombatDamage,
                    ..
                }
            )) && ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::CounterChange,
                    ..
                }
            ))
        )
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

fn watcher() -> ir::Operation {
    serde_json::from_value(serde_json::json!({
        "kind":"CreateTrigger", "args":{
            "event":{"Damage":{"source_kind":"Permanent", "sources":{"kind":"SameObject","args":{"kind":"Target","args":{"slot":0,"index":0}}},"recipients":"Any","kind":"Any","grouping":"Source","subject":"Source"}},
            "duration":"EndOfTurn", "announcement":{"modes":null,"targets":[]},
            "intervening_if":null, "once":false,
            "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"GainLife","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"EventAmount"}}}}}]}
        }
    })).unwrap()
}

fn scope() -> Scope {
    let mut scope = Scope {
        resolution: Resolution::Activated,
        final_step: true,
        ..Scope::default()
    };
    let target = scope.emitter.target(ValueType::Target);
    scope.bindings.bind_target(0, 0, target, true);
    scope.emitter.begin_body();
    scope
}

fn unblocked_life_watcher() -> ir::Operation {
    serde_json::from_str(r#"{
        "kind":"CreateTrigger", "args":{
            "event":{"Object":{"event":"AttacksAndIsNotBlocked","objects":{"kind":"SameObject","args":{"kind":"Target","args":{"slot":0,"index":0}}}}},
            "duration":"EndOfTurn", "announcement":{"modes":null,"targets":[]}, "intervening_if":null, "once":false,
            "body":{"instructions":[
                {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{"player":{"kind":"AbilityController"},"optional":true,"cost":{"parts":[{"PlayerAction":{"player":{"kind":"AbilityController"},"body":{"instructions":[{"kind":"Effect","args":{"result":4294967295,"operation":{"kind":"GainLife","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"ObjectProperty","args":{"object":{"kind":"Target","args":{"slot":0,"index":0}},"property":"Power","information":"CurrentOrLastKnown"}}}}}}]}}}]}}}}},
                {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":0},"otherwise":{"instructions":[]},"then":{"instructions":[{"kind":"Effect","args":{"result":4294967294,"operation":{"kind":"CreateContinuousEffect","args":{"source":{"kind":"Source"},"affected":{"Objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},"changes":[{"kind":"Rule","args":{"CombatDamage":"NoAssignment"}}],"duration":"EndOfTurn","evaluation":"LiveObjects"}}}}]}}}
            ]}
        }
    }"#).unwrap()
}

fn unblocked_scope() -> Scope {
    let mut scope = Scope {
        resolution: Resolution::Activated,
        final_step: true,
        ..Scope::default()
    };
    let target = scope.emitter.target(ValueType::Target);
    scope.bindings.bind_target(0, 0, target, true);
    scope.emitter.push(Operation::ValidateTarget {
        target,
        target_spec: 1,
    });
    scope.emitter.begin_body();
    scope
}

#[test]
fn unblocked_life_watcher_checks_event_receipt_and_object_bindings() {
    let operation = unblocked_life_watcher();
    let mut context = unblocked_scope();
    lower(&mut Lowering::default(), &mut context, &operation).unwrap();
    let child = context.scheduled.take().unwrap();
    if let super::super::super::NodeAbility::Triggered(child) = child.ability {
        assert_eq!(
            child.body.program,
            crate::compiler_delayed_life_gain::trigger_program()
        );
        assert!(child.trigger.optional_resolution);
        assert_eq!(
            child.trigger.spec.controller_scope,
            crate::TriggerControllerScope::Any
        );
    } else {
        panic!("trigger");
    }
    let mut value = serde_json::to_value(&operation).unwrap();
    value["args"]["body"]["instructions"][1]["args"]["condition"]["args"] = serde_json::json!(1);
    assert!(
        lower(
            &mut Lowering::default(),
            &mut unblocked_scope(),
            &serde_json::from_value(value).unwrap()
        )
        .is_err()
    );
    let mut value = serde_json::to_value(&operation).unwrap();
    value["args"]["body"]["instructions"][1]["args"]["then"]["instructions"][0]["args"]["operation"]
        ["args"]["affected"]["Objects"]["args"]["args"]["index"] = serde_json::json!(1);
    assert!(
        lower(
            &mut Lowering::default(),
            &mut unblocked_scope(),
            &serde_json::from_value(value).unwrap()
        )
        .is_err()
    );
}

fn departure_watcher(watch_source: bool) -> ir::Operation {
    let watched = if watch_source {
        serde_json::json!({"kind":"Source"})
    } else {
        serde_json::json!({"kind":"Target","args":{"slot":0,"index":0}})
    };
    let recipient = if watch_source {
        serde_json::json!({"kind":"Target","args":{"slot":0,"index":0}})
    } else {
        serde_json::json!({"kind":"Source"})
    };
    let event = if watch_source {
        serde_json::json!({"Object":{"event":"LeavesBattlefield","objects":{"kind":"SameObject","args":watched}}})
    } else {
        serde_json::json!({"ZoneChange":{"from":"Battlefield","to":"Graveyard","objects":{"kind":"SameObject","args":watched}}})
    };
    serde_json::from_value(serde_json::json!({
        "kind":"CreateTrigger", "args":{
            "event":event, "duration":"EndOfTurn",
            "announcement":{"modes":null,"targets":[]}, "intervening_if":null,"once":false,
            "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Destroy","args":{"objects":{"kind":"One","args":recipient},"regeneration":!watch_source}}}}]}
        }
    })).unwrap()
}

fn departure_scope() -> Scope {
    let mut context = Scope {
        resolution: Resolution::Activated,
        final_step: true,
        bindings: super::super::super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    let target = context.emitter.target(ValueType::Target);
    context.bindings.bind_target(0, 0, target, true);
    context.emitter.begin_body();
    context
}

#[test]
fn departure_sacrifice_binds_original_controller_and_incarnation() {
    let mut value = serde_json::to_value(departure_watcher(true)).unwrap();
    value["args"]["event"] = serde_json::json!({"Object":{
        "event":"LeavesBattlefield","objects":{"kind":"SameObject","args":{"kind":"Source"}}
    }});
    value["args"]["body"]["instructions"][0]["args"]["operation"] = serde_json::json!({
        "kind":"Sacrifice","args":{
            "objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}},
            "players":{"kind":"One","args":{"kind":"AbilityController"}},"choose":null}
    });
    let operation: ir::Operation = serde_json::from_value(value.clone()).unwrap();
    let mut context = departure_scope();
    lower(&mut Lowering::default(), &mut context, &operation).unwrap();
    let child = context.scheduled.take().unwrap();
    if let super::super::super::NodeAbility::Triggered(child) = child.ability {
        assert_eq!(
            child.body.program,
            crate::compiler_schedule::linked_controlled_sacrifice_program()
        );
        assert_eq!(
            child.trigger.spec.from_zone,
            Some(crate::AbilityZone::Battlefield)
        );
        assert_eq!(child.trigger.spec.to_zone, None);
    } else {
        panic!("trigger")
    }
    value["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["players"] =
        serde_json::json!({"kind":"One","args":{"kind":"EventSubject"}});
    let changed = serde_json::from_value(value).unwrap();
    assert!(lower(&mut Lowering::default(), &mut departure_scope(), &changed).is_err());
}

#[test]
fn target_pump_departure_sacrifice_compiles_with_combat_limits() {
    use super::super::super::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "{T}: Target creature gets +2/+2 until end of turn. When that creature leaves the battlefield this turn, sacrifice this creature. Activate only during combat.",
        "{T}: Target creature gets +1/+1 until end of turn. When that creature leaves the battlefield this turn, sacrifice this creature. Activate only during combat and only if defending player controls no snow lands.",
    ] {
        let source = probe_source("Creature", text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        assert_eq!(card.abilities.len(), 2);
        let parent = &card.abilities[0];
        let child = &card.abilities[1];
        assert_eq!(
            parent.spec.activation.as_ref().unwrap().timing,
            crate::ActivationTiming::Combat
        );
        if text.contains("snow lands") {
            assert_eq!(
                parent.spec.activation.as_ref().unwrap().conditions,
                [crate::ActivationCondition {
                    value: crate::ActivationConditionValue::DefendingPlayerControlsSnowLand,
                    comparison: vizier_rules::IntegerComparison::Equal,
                    operand: 0,
                }]
            );
        }
        assert_eq!(
            parent.link.as_ref().unwrap().group,
            child.link.as_ref().unwrap().group
        );
        assert_eq!(
            child.link.as_ref().unwrap().role,
            vizier_content_magic::CREATED_WATCH_LINK_ROLE
        );
        assert!(parent.program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::CreateDelayedTriggeredAbility,
                ..
            }
        )));
        assert_eq!(
            child.spec.trigger.as_ref().unwrap().from_zone,
            Some(crate::AbilityZone::Battlefield)
        );
        assert_eq!(child.spec.trigger.as_ref().unwrap().to_zone, None);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn departure_watcher_retains_other_incarnation_and_zone_filter() {
    let mut context = departure_scope();
    lower(
        &mut Lowering::default(),
        &mut context,
        &departure_watcher(true),
    )
    .unwrap();
    let child = context.scheduled.take().unwrap();
    let super::super::super::NodeAbility::Triggered(child) = child.ability else {
        panic!("trigger")
    };
    assert_eq!(
        child.trigger.spec.event,
        crate::TriggerEventKind::ZoneChange
    );
    assert_eq!(
        child.trigger.spec.from_zone,
        Some(crate::AbilityZone::Battlefield)
    );
    assert_eq!(child.trigger.spec.to_zone, None);
    assert_eq!(
        child.body.program,
        crate::compiler_schedule::linked_destroy_program(None, false)
    );
    let program = context.emitter.finish(ProgramKind::Resolution);
    assert_eq!(program.captures.len(), 1);
    assert_eq!(
        program.captures[0].kind,
        vizier_rules::CaptureKind::LockedTarget
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            ..
        }
    )));
}

#[test]
fn watched_target_uses_the_created_trigger_form() {
    let mut context = departure_scope();
    lower(
        &mut Lowering::default(),
        &mut context,
        &departure_watcher(false),
    )
    .unwrap();
    let part = context.scheduled.take().unwrap();
    assert_eq!(
        part.role,
        super::super::super::group::PartRole::CreatedWatch(
            vizier_content_magic::CREATED_WATCH_LINK_ROLE
        )
    );
}

#[test]
fn departure_watcher_refuses_wrong_lifetime_and_reference() {
    let original = serde_json::to_value(departure_watcher(true)).unwrap();
    for (field, value) in [
        ("duration", serde_json::json!("EndOfCombat")),
        ("once", serde_json::json!(true)),
        (
            "intervening_if",
            serde_json::json!({"kind":"PaymentChosen","args":0}),
        ),
    ] {
        let mut changed = original.clone();
        changed["args"][field] = value;
        assert!(
            lower(
                &mut Lowering::default(),
                &mut departure_scope(),
                &serde_json::from_value(changed).unwrap()
            )
            .is_err()
        );
    }
    let mut changed = original;
    changed["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["objects"]["args"]["args"]
        ["index"] = serde_json::json!(1);
    assert!(
        lower(
            &mut Lowering::default(),
            &mut departure_scope(),
            &serde_json::from_value(changed).unwrap()
        )
        .is_err()
    );
    let mut unsafe_prefix = departure_scope();
    unsafe_prefix.emitter.push(Operation::Query {
        out: vizier_rules::Register::new(20, ValueType::Int),
        kind: vizier_rules::QueryKind::ObjectPower,
        inputs: vec![vizier_rules::Register::new(21, ValueType::Object)],
    });
    assert!(
        lower(
            &mut Lowering::default(),
            &mut unsafe_prefix,
            &departure_watcher(true)
        )
        .is_err()
    );
    assert!(
        lower(
            &mut Lowering::default(),
            &mut Scope::default(),
            &departure_watcher(true)
        )
        .is_err()
    );
}

#[test]
fn normal_compilation_uses_source_departure_watcher() {
    use super::super::super::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Artifact",
        "{3}: Target creature gains islandwalk until end of turn. When this artifact leaves the battlefield this turn, destroy that creature. A creature destroyed this way can't be regenerated.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 2);
    assert_eq!(
        card.abilities[0].link.as_ref().unwrap().group,
        card.abilities[1].link.as_ref().unwrap().group
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn normal_compilation_uses_target_death_watcher() {
    use super::super::super::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Artifact",
        "{2}, {T}: Target creature gains islandwalk until end of turn. When that creature dies this turn, destroy this artifact.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 2);
    assert_eq!(
        card.abilities[1].spec.trigger.as_ref().unwrap().to_zone,
        Some(crate::AbilityZone::Graveyard)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

fn control_watcher() -> ir::Operation {
    serde_json::from_value(serde_json::json!({
        "kind":"CreateTrigger", "args":{
            "event":{"Player":{"event":"LosesControl","players":{"kind":"One","args":{"kind":"AbilityController"}},"objects":{"kind":"SameObject","args":{"kind":"Target","args":{"slot":0,"index":0}}}}},
            "duration":"Indefinite", "announcement":{"modes":null,"targets":[]},
            "intervening_if":null, "once":true,
            "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"SetTapped","args":{"objects":{"kind":"One","args":{"kind":"EventSubject"}},"tapped":true}}}}]}
        }
    })).unwrap()
}

#[test]
fn control_loss_watcher_captures_the_announced_incarnation() {
    let mut context = scope();
    lower(&mut Lowering::default(), &mut context, &control_watcher()).unwrap();
    let child = context.scheduled.take().unwrap();
    let super::super::super::NodeAbility::Triggered(child) = child.ability else {
        panic!("trigger")
    };
    assert_eq!(
        child.trigger.spec.event,
        crate::TriggerEventKind::ControllerChanged
    );
    assert_eq!(child.trigger.spec.subject, crate::TriggerSubject::Any);
    assert_eq!(child.body.program.parameters.len(), 1);
    assert!(child.body.program.operations.iter().any(|op| matches!(op,
        Operation::ProposeEvent { kind: vizier_rules::ProposalKind::TapState, inputs }
        if inputs.first() == child.body.program.parameters.first())));
    let program = context.emitter.finish(ProgramKind::Resolution);
    assert!(program.captures.iter().any(|capture| capture.tag
        == crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE
        && capture.kind == vizier_rules::CaptureKind::LockedTarget));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: DurationKind::Permanent,
            ..
        }
    )));
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::CreateDelayedTriggeredAbility, inputs, .. }
        if inputs[1] == program.parameters[0])));
}

#[test]
fn control_loss_watcher_refuses_other_lifetimes_and_bindings() {
    let original = serde_json::to_value(control_watcher()).unwrap();
    for (field, value) in [
        ("duration", serde_json::json!("EndOfTurn")),
        ("once", serde_json::json!(false)),
        (
            "intervening_if",
            serde_json::json!({"kind":"PaymentChosen","args":0}),
        ),
    ] {
        let mut changed = original.clone();
        changed["args"][field] = value;
        let changed = serde_json::from_value(changed).unwrap();
        assert!(lower(&mut Lowering::default(), &mut scope(), &changed).is_err());
    }
    let mut changed = original.clone();
    changed["args"]["event"]["Player"]["objects"]["args"]["args"]["index"] = serde_json::json!(1);
    let changed = serde_json::from_value(changed).unwrap();
    assert!(lower(&mut Lowering::default(), &mut scope(), &changed).is_err());
    let mut changed = original;
    changed["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["objects"]["args"] =
        serde_json::json!({"kind":"Source"});
    let changed = serde_json::from_value(changed).unwrap();
    assert!(lower(&mut Lowering::default(), &mut scope(), &changed).is_err());
    let mut context = scope();
    context.emitter.push(Operation::ConstBool {
        out: vizier_rules::Register::new(20, ValueType::Bool),
        value: true,
    });
    assert!(lower(&mut Lowering::default(), &mut context, &control_watcher()).is_err());
}

#[test]
fn control_loss_subscription_shares_public_target_and_controller() {
    use super::super::super::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (kind, text) in [
        (
            "Instant",
            "Untap target creature an opponent controls and gain control of it until end of turn. That creature gains haste until end of turn. When you lose control of the creature, tap it.",
        ),
        (
            "Artifact",
            "{1}{U}, {T}: Untap target artifact an opponent controls and gain control of it until end of turn. It gains haste until end of turn. When you lose control of the artifact, tap it.",
        ),
    ] {
        let source = probe_source(kind, text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        assert_eq!(card.abilities.len(), 2);
        let source = &card.abilities[0];
        let followup = &card.abilities[1];
        assert_eq!(
            source.link.as_ref().unwrap().group,
            followup.link.as_ref().unwrap().group
        );
        assert_eq!(
            followup.spec.trigger.as_ref().unwrap().event,
            crate::TriggerEventKind::ControllerChanged
        );
        assert_eq!(source.continuous_programs.len(), 2);
        assert!(source.spec.effects.is_empty());
        let writes: Vec<_> = source
            .program
            .operations
            .iter()
            .filter_map(|op| {
                if let Operation::Capture { capture_tag, value } = op {
                    Some((*capture_tag, *value))
                } else {
                    None
                }
            })
            .collect();
        let [(0, target), (1, player)] = writes.as_slice() else {
            panic!("unexpected public captures {writes:?}");
        };
        assert_eq!(target, &source.program.parameters[0]);
        assert!(source.program.operations.iter().any(|op| matches!(op,
            Operation::AsTarget { out, input } if out == player && input.value_type == ValueType::Player
        )));
        assert!(source.program.operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::CreateDelayedTriggeredAbility, inputs, .. }
                if inputs[1] == *target
        )));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn damage_watcher_binds_target_and_linked_amount() {
    let mut scope = scope();
    lower(&mut Lowering::default(), &mut scope, &watcher()).unwrap();
    let child = scope.scheduled.take().unwrap();
    let super::super::super::NodeAbility::Triggered(child) = child.ability else {
        panic!("trigger")
    };
    assert_eq!(child.trigger.spec.event, crate::TriggerEventKind::Damage);
    let crate::TriggerSubject::MatchingDamage(watch) = child.trigger.spec.subject else {
        panic!("general damage watch")
    };
    assert_eq!(watch.recorded, vizier_content_magic::DamageRecorded::Dealer);
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(program.operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::CreateDelayedTriggeredAbility, inputs, .. } if inputs[1] == program.parameters[0])));
}

#[test]
fn watcher_refuses_intervention_once_and_missing_binding() {
    let operation = watcher();
    let mut changed = operation.clone();
    if let ir::Operation::CreateTrigger { once, .. } = &mut changed {
        *once = true;
    } else {
        panic!("trigger")
    }
    assert!(lower(&mut Lowering::default(), &mut scope(), &changed).is_err());
    let mut json = serde_json::to_value(&operation).unwrap();
    json["args"]["intervening_if"] = serde_json::json!({"kind":"PaymentChosen","args":0});
    let changed = serde_json::from_value(json).unwrap();
    assert!(lower(&mut Lowering::default(), &mut scope(), &changed).is_err());
    assert!(lower(&mut Lowering::default(), &mut Scope::default(), &operation).is_err());
    let mut json = serde_json::to_value(&operation).unwrap();
    json["args"]["duration"] = serde_json::json!("EndOfCombat");
    let changed = serde_json::from_value(json).unwrap();
    assert!(lower(&mut Lowering::default(), &mut scope(), &changed).is_err());
    let mut json = serde_json::to_value(&operation).unwrap();
    json["args"]["event"]["Damage"]["sources"]["args"]["args"]["index"] = serde_json::json!(1);
    let changed = serde_json::from_value(json).unwrap();
    assert!(lower(&mut Lowering::default(), &mut scope(), &changed).is_err());
}

#[test]
fn normal_compilation_uses_created_damage_watcher() {
    use super::super::super::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Creature",
        "{T}: Whenever target creature deals damage this turn, you gain that much life.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 2);
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::CreateDelayedTriggeredAbility,
                    ..
                }
            ))
    );
    assert_eq!(
        card.abilities[0].link.as_ref().unwrap().group,
        card.abilities[1].link.as_ref().unwrap().group
    );
}

fn cast_counter_watcher() -> ir::Operation {
    serde_json::from_value(serde_json::json!({
        "kind":"CreateTrigger", "args":{
            "event":{"Spell":{"event":"Cast","players":{"kind":"One","args":{"kind":"AbilityController"}},"spells":{"kind":"Color","args":"Black"}}},
            "duration":"EndOfTurn", "announcement":{"modes":null,"targets":[]},
            "intervening_if":null, "once":false,
            "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"PutCounters","args":{"placements":[{"kind":{"PowerToughness":[1,1]},"amount":{"kind":"Constant","args":1},"recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}},"selection":null}]}}}}]}
        }
    })).unwrap()
}

fn cast_scope() -> Scope {
    let mut scope = Scope {
        resolution: Resolution::Activated,
        bindings: super::super::super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    scope.emitter.begin_body();
    scope
}

#[test]
fn spell_cast_watcher_preserves_color_controller_and_source_payload() {
    let mut context = cast_scope();
    lower(
        &mut Lowering::default(),
        &mut context,
        &cast_counter_watcher(),
    )
    .unwrap();
    let child = context.scheduled.take().unwrap();
    let super::super::super::NodeAbility::Triggered(child) = child.ability else {
        panic!("trigger")
    };
    assert_eq!(child.trigger.spec.event, crate::TriggerEventKind::SpellCast);
    assert_eq!(child.trigger.spec.subject, crate::TriggerSubject::Any);
    assert_eq!(
        child.trigger.spec.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert_eq!(
        child.trigger.spec.object_filter,
        Some(crate::TargetSpecPredicate::spell_color(
            crate::ManaColor::Black
        ))
    );
    assert_eq!(child.body.program.parameters.len(), 1);
    assert_eq!(
        child.body.program.parameters[0].value_type,
        ValueType::Target
    );
    assert!(child.body.program.operations.iter().any(|op| matches!(op, Operation::ProposeEvent { kind: vizier_rules::ProposalKind::CounterChange, inputs } if inputs[0] == child.body.program.parameters[0])));
    assert_eq!(
        context.emitter.finish(ProgramKind::Resolution),
        crate::compiler_schedule::lower_delayed_spell_cast(DurationKind::UntilEndOfTurn)
    );
}

#[test]
fn spell_cast_watcher_refuses_other_bindings_and_lifetimes() {
    let original = serde_json::to_value(cast_counter_watcher()).unwrap();
    for (path, replacement) in [
        ("duration", serde_json::json!("EndOfCombat")),
        (
            "intervening_if",
            serde_json::json!({"kind":"PaymentChosen","args":0}),
        ),
    ] {
        let mut changed = original.clone();
        changed["args"][path] = replacement;
        let changed = serde_json::from_value(changed).unwrap();
        assert!(lower(&mut Lowering::default(), &mut cast_scope(), &changed).is_err());
    }
    let mut changed = original.clone();
    changed["args"]["event"]["Spell"]["players"] = serde_json::json!({"kind":"All"});
    let changed = serde_json::from_value(changed).unwrap();
    let mut context = cast_scope();
    lower(&mut Lowering::default(), &mut context, &changed).unwrap();
    let super::super::super::NodeAbility::Triggered(child) =
        context.scheduled.take().unwrap().ability
    else {
        panic!("trigger")
    };
    assert_eq!(
        child.trigger.spec.controller_scope,
        crate::TriggerControllerScope::Any
    );
    let mut changed = original;
    changed["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["placements"][0]["recipients"]
        ["args"]["args"] = serde_json::json!({"kind":"EventSubject"});
    // The spell that was cast can take the counters too.
    let changed = serde_json::from_value(changed).unwrap();
    assert!(lower(&mut Lowering::default(), &mut cast_scope(), &changed).is_ok());
}

/// The engine holds a watcher of casts that fires for the next cast only
/// (rule 603.7b). It follows any body that has cast nothing.
#[test]
fn a_next_cast_watcher_is_created_once() {
    let mut json = serde_json::to_value(cast_counter_watcher()).unwrap();
    json["args"]["once"] = serde_json::json!(true);
    let once = serde_json::from_value(json).unwrap();
    let mut context = cast_scope();
    lower(&mut Lowering::default(), &mut context, &once).unwrap();
    let child = context.scheduled.take().unwrap();
    assert_eq!(
        child.role,
        super::super::super::group::PartRole::CreatedWatch(
            vizier_content_magic::CREATED_NEXT_LINK_ROLE
        )
    );
    let super::super::super::NodeAbility::Triggered(child) = child.ability else {
        panic!("trigger")
    };
    assert_eq!(child.trigger.spec.event, crate::TriggerEventKind::SpellCast);
    let program = context.emitter.finish(ProgramKind::Resolution);
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ConstDuration {
            value: vizier_rules::DurationKind::UntilEndOfTurn,
            ..
        }
    )));
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            ..
        }
    )));
}

#[test]
fn normal_compilation_uses_spell_cast_source_watcher() {
    use super::super::super::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Creature",
        "{1}{R}{R}: Until end of turn, whenever you cast a black spell, put a +1/+1 counter on this creature.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 2);
    assert_eq!(
        card.abilities[0].link.as_ref().unwrap().group,
        card.abilities[1].link.as_ref().unwrap().group
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn unblocked_life_watcher_compiles_with_sacrificed_source() {
    use super::super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"8af33199-d3ad-44fe-8ee0-abbe36a2278b", "name":"Delif's Cone",
        "layout":"normal", "mana_cost":"{0}", "type_line":"Artifact",
        "oracle_text":"{T}, Sacrifice this artifact: This turn, when target creature you control attacks and isn't blocked, you may gain life equal to its power. If you do, it assigns no combat damage this turn."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(
        card.abilities
            .iter()
            .any(|ability| ability.program == crate::compiler_delayed_life_gain::trigger_program())
    );
}

fn controlled_unblocked_damage() -> ir::Operation {
    serde_json::from_str(r#"{
        "kind":"CreateTrigger", "args":{
            "event":{"Object":{"event":"AttacksAndIsNotBlocked","objects":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}]}}},
            "duration":"EndOfTurn", "announcement":{"modes":null,"targets":[{"chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},"distribute":null,"filter":{"kind":"CardType","args":"Creature"},"kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},"players":null,"slot":0}]},
            "intervening_if":null,"once":false,
            "body":{"instructions":[
                {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{"player":{"kind":"AbilityController"},"optional":true,"cost":{"parts":[{"PlayerAction":{"player":{"kind":"AbilityController"},"body":{"instructions":[{"kind":"Effect","args":{"result":4294967295,"operation":{"kind":"DealDamage","args":{"source":{"kind":"EventSubject"},"recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},"amount":{"kind":"ObjectProperty","args":{"object":{"kind":"EventSubject"},"property":"Power","information":"CurrentOrLastKnown"}},"preventable":true,"rider":null,"additional":[]}}}}]}}}]}}}}},
                {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":0},"otherwise":{"instructions":[]},"then":{"instructions":[{"kind":"Effect","args":{"result":4294967294,"operation":{"kind":"CreateContinuousEffect","args":{"source":{"kind":"Source"},"affected":{"Objects":{"kind":"One","args":{"kind":"EventSubject"}}},"changes":[{"kind":"Rule","args":{"CombatDamage":"NoAssignment"}}],"duration":"EndOfTurn","evaluation":"LiveObjects"}}}}]}}}
            ]}
        }
    }"#).unwrap()
}

#[test]
fn controlled_unblocked_damage_checks_subject_target_and_payment_receipt() {
    let op = controlled_unblocked_damage();
    let make_scope = || Scope {
        resolution: Resolution::Spell,
        final_step: true,
        ..Scope::default()
    };
    let mut scope = make_scope();
    lower(&mut Lowering::default(), &mut scope, &op).unwrap();
    let child = scope.scheduled.unwrap();
    if let super::super::super::NodeAbility::Triggered(child) = child.ability {
        assert_eq!(
            child.trigger.spec.event,
            crate::TriggerEventKind::AttackerUnblocked
        );
        assert_eq!(
            child.trigger.spec.controller_scope,
            crate::TriggerControllerScope::SourceController
        );
        assert!(child.trigger.optional_resolution);
        assert_eq!(
            child.body.program,
            vizier_content_magic::attached_combat_power_damage_program()
        );
        assert_eq!(
            child.body.targets,
            vec![crate::ability_spec::one(
                crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
            )]
        );
    } else {
        panic!("expected triggered child");
    }
    let value = serde_json::to_value(op).unwrap();
    for (path, replacement) in [
        (
            "/args/body/instructions/1/args/condition/args",
            serde_json::json!(1),
        ),
        (
            "/args/body/instructions/0/args/operation/args/cost/parts/0/PlayerAction/body/instructions/0/args/operation/args/source/kind",
            serde_json::json!("Source"),
        ),
        (
            "/args/announcement/targets/0/filter/args",
            serde_json::json!("Artifact"),
        ),
    ] {
        let mut changed = value.clone();
        *changed.pointer_mut(path).unwrap() = replacement;
        let changed = serde_json::from_value(changed).unwrap();
        assert!(
            lower(&mut Lowering::default(), &mut make_scope(), &changed).is_err(),
            "{path}"
        );
    }
}

#[test]
fn gaze_of_pain_compiles_created_controlled_unblocked_trigger() {
    use super::super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"b3a479d4-3e36-496b-abf8-b83231628d76", "name":"Gaze of Pain", "layout":"normal",
        "mana_cost":"{1}{B}", "type_line":"Sorcery",
        "oracle_text":"Until end of turn, whenever a creature you control attacks and isn't blocked, you may choose to have it deal damage equal to its power to a target creature. If you do, it assigns no combat damage this turn."
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    assert!(
        card.abilities.iter().any(|ability| ability.program
            == vizier_content_magic::attached_combat_power_damage_program())
    );
    assert!(card.abilities.iter().any(|ability| ability.program
        == crate::compiler_combat_partition::delayed_unblocked_program(
            &crate::EffectDuration::UntilEndOfTurn,
        )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn reciprocal_departures_compile_as_one_paired_observer() {
    use super::super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"8c7723a5-04c7-4241-b0ba-6a821449ca43", "name":"Phantasmal Mount",
        "layout":"normal", "mana_cost":"{2}{U}", "type_line":"Creature — Horse",
        "power":"1", "toughness":"1", "keywords":["Flying"],
        "oracle_text":"Flying\n{T}: Target creature you control with toughness 2 or less gets +1/+1 and gains flying until end of turn. When this creature leaves the battlefield this turn, sacrifice that creature. When the creature leaves the battlefield this turn, sacrifice this creature."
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
    let primary = card
        .abilities
        .iter()
        .find(|a| a.spec.kind == crate::AbilityKind::Activated)
        .unwrap();
    assert_eq!(
        primary
            .program
            .operations
            .iter()
            .filter(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::CreateDelayedTriggeredAbility,
                    ..
                }
            ))
            .count(),
        2
    );
    assert!(
        primary
            .program
            .captures
            .iter()
            .any(|capture| capture.tag == 0
                && capture.kind == vizier_rules::CaptureKind::SourceAtCreation)
    );
    assert!(
        primary
            .program
            .captures
            .iter()
            .any(|capture| capture.tag == 1
                && capture.kind == vizier_rules::CaptureKind::LockedTarget)
    );
    assert_eq!(primary.continuous_programs.len(), 2);
    assert!(
        primary
            .continuous_programs
            .iter()
            .all(|program| program.captures.iter().any(|capture| capture.tag == 1))
    );
    let child = card
        .abilities
        .iter()
        .find(|a| {
            a.spec.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == crate::TriggerEventKind::ZoneChange
                    && trigger.from_zone == Some(crate::AbilityZone::Battlefield)
            })
        })
        .unwrap();
    let [first, second, controller] = child.program.parameters.as_slice() else {
        panic!("two captured objects and the ability controller");
    };
    assert_eq!(
        (first.value_type, second.value_type, controller.value_type),
        (ValueType::Object, ValueType::Object, ValueType::Player)
    );
    assert!(child.program.operations.iter().any(|op| matches!(op,
        Operation::Select { selector: vizier_rules::SelectorKind::ObjectsFromPair, inputs, maximum: 2, .. }
        if inputs.as_slice() == [*first, *second])));
    assert!(child.program.operations.iter().any(|op| matches!(op,
        Operation::Select { selector: vizier_rules::SelectorKind::ObjectsInSetControlledByPlayer, inputs, maximum: 2, .. }
        if inputs.last() == Some(controller))));
    assert!(child.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::BatchSacrifice,
            item_bound: 2,
            ..
        }
    )));
    assert_eq!(
        child.spec.trigger.as_ref().unwrap().from_zone,
        Some(crate::AbilityZone::Battlefield)
    );
    assert_eq!(
        primary.link.as_ref().unwrap().group,
        child.link.as_ref().unwrap().group
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn reciprocal_departure_refuses_a_different_sacrificing_player() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"CreateTrigger", "args": {
            "announcement":{"modes":null,"targets":[]}, "duration":"EndOfTurn", "intervening_if":null,"once":false,
            "event":{"Object":{"event":"LeavesBattlefield","objects":{"kind":"SameObject","args":{"kind":"Source"}}}},
            "body":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{
                "kind":"Sacrifice","args":{"choose":null,"objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}},"players":{"kind":"One","args":{"kind":"Active"}}}
            }}}]}
        }
    })).unwrap();
    let mut scope = Scope {
        resolution: Resolution::Activated,
        extent: Extent::Step,
        bindings: super::super::super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    let target = scope.emitter.target(ValueType::Target);
    scope.bindings.bind_target(0, 0, target, true);
    scope.emitter.begin_body();
    assert!(
        reciprocal_departure(&mut Lowering::default(), &mut scope, &operation)
            .unwrap()
            .is_err()
    );
    assert!(scope.departure_pair.is_none());
}
