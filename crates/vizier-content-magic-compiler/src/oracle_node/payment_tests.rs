use super::*;

#[test]
fn target_mana_payment_schedules_captured_nonattacker() {
    use crate::oracle_node::{CompilePath, tests::probe_source};
    use vizier_rules::{ActionKind, Operation, QueryKind};
    let source = probe_source(
        "Artifact",
        "{3}, {T}: Choose target non-Wall creature the active player has controlled continuously since the beginning of the turn. That player may pay {X}, where X is that creature's mana value. If they don't pay, the creature attacks this turn if able, and at the beginning of the next end step, destroy it if it didn't attack this turn. Activate only before attackers are declared.",
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let [ability, delayed] = card.abilities.as_slice() else {
        panic!("scheduled pair")
    };
    let payment = ability.spec.resolution_payment.as_ref().unwrap();
    assert_eq!(payment.payer, crate::TriggerPlayer::ActivePlayer);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    assert_eq!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::DynamicGeneric(
            crate::ResolutionNumberExpression::ObjectManaValue { object_index: 0 }
        )
    );
    assert_eq!(
        ability.spec.resolution_objects,
        vec![crate::ResolutionObjectSpec::TargetGroup(1)]
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreateRuleEffect,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            ..
        }
    )));
    assert!(delayed.program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::ObjectAttackedThisTurn,
            ..
        }
    )));
    assert!(delayed.program.operations.iter().any(|op| matches!(op, Operation::If { else_operations, .. } if else_operations.iter().any(|nested| matches!(nested, Operation::ApplyAction { kind: ActionKind::DestroyObject, .. })))));
    let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
    let payment = catalog.abilities[0].resolution_payment.as_ref().unwrap();
    assert_eq!(
        payment.cost,
        vizier_content_magic::ResolutionPaymentCost::DynamicGeneric(
            vizier_content_magic::ResolutionNumberExpression::ObjectManaValue { object_index: 0 }
        )
    );
}

#[test]
fn target_mana_payment_refuses_wrong_receipt_and_branch() {
    use crate::oracle_node::bindings::Scope;
    let mut lowering = Lowering::default();
    for condition in [
        serde_json::json!({"kind":"Not","args":{"kind":"PaymentChosen","args":8}}),
        serde_json::json!({"kind":"PaymentChosen","args":7}),
    ] {
        let instruction: ir::Instruction = serde_json::from_value(serde_json::json!({
            "kind":"If", "args":{"condition":condition,"then":{"instructions":[]},"otherwise":{"instructions":[]}}
        })).unwrap();
        let mut scope = Scope {
            target_mana_payment: Some((7, 0)),
            final_step: true,
            ..Scope::default()
        };
        assert!(
            target_mana_value(&mut lowering, &mut scope, &instruction)
                .unwrap()
                .is_err()
        );
    }
}

#[test]
fn opponent_payment_control_compiles_to_node_program_and_catalog() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"7fcc8aab-6f7b-4474-b4e4-58cf4a119b22","name":"Scarwood Bandits","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"Creature — Human Rogue","oracle_text":"Forestwalk (This creature can't be blocked as long as defending player controls a Forest.)\n{2}{G}, {T}: Unless an opponent pays {2}, gain control of target artifact for as long as this creature remains on the battlefield.","power":"2","toughness":"2","keywords":["Forestwalk"]}"#).unwrap();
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
        card.abilities
            .iter()
            .all(|ability| ability.spec.resolution_payment.is_none())
    );
    let ability = card
        .abilities
        .iter()
        .find(|ability| !ability.continuous_programs.is_empty())
        .unwrap();
    // The program offers the payment to each opponent and reads the payers
    // once, after the last offer.
    assert_eq!(
        format!("{:?}", ability.program)
            .matches("PlayerSetSize")
            .count(),
        1
    );
    assert_eq!(
        vizier_content_magic::decode_static_operation(&ability.continuous_programs[0]).unwrap(),
        vizier_content_magic::StaticOperation::SetCapturedController {
            target_capture: 0,
            controller_capture: 1,
        },
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn step_host_payment_compiles_and_retains_observed_attachment() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"e26f7a58-18ae-432b-bc3f-c410512eb6bf","name":"Mind Whip","layout":"normal","mana_cost":"{2}{B}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAt the beginning of the upkeep of enchanted creature's controller, that player may pay {3}. If they don't, this Aura deals 2 damage to that player and you tap that creature.","keywords":["Enchant"]}"#).unwrap();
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
    let ability = &card.abilities[1];
    assert!(step_host_damage_and_tap(&ability.program));
    let payment = ability
        .spec
        .trigger
        .as_ref()
        .unwrap()
        .resolution_payment
        .as_ref()
        .unwrap();
    assert_eq!(payment.payer, crate::TriggerPlayer::ActivePlayer);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    if let crate::ResolutionPaymentCostSpec::Fixed(cost) = &payment.cost {
        assert_eq!(cost.symbols, [crate::ManaSymbol::Generic(3)]);
    } else {
        panic!("expected fixed mana");
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = &catalog.abilities[1];
    assert_eq!(
        ability.trigger.as_ref().unwrap().captures,
        [crate::TriggerCapture::StepAttachedObject]
    );
    assert!(step_host_damage_and_tap(
        catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap()
    ));
}

#[test]
fn step_sacrifice_keeps_player_host_and_graveyard_successor_distinct() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_str(
        r#"{"oracle_id":"151388a4-a24b-4089-a323-e7c1d5e6490a","name":"Slow Motion","layout":"normal","mana_cost":"{2}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAt the beginning of the upkeep of enchanted creature's controller, that player sacrifices that creature unless they pay {2}.\nWhen this Aura is put into a graveyard from the battlefield, return it to its owner's hand.","power":null,"toughness":null,"keywords":["Enchant"],"colors":["U"],"color_identity":["U"],"produced_mana":null}"#,
    )
    .unwrap();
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
    let upkeep = card.abilities[1].spec.trigger.as_ref().unwrap();
    let cost = &upkeep.resolution_payment.as_ref().unwrap().cost;
    assert!(matches!(cost, crate::ResolutionPaymentCostSpec::Fixed(mana)
        if mana.symbols == [crate::ManaSymbol::Generic(2)]));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert_eq!(
        catalog.abilities.len(),
        3,
        "enchant and two independent triggers"
    );
    let mut abilities = catalog.abilities.iter();
    let upkeep = abilities.nth(1).unwrap();
    let departure = abilities.next().unwrap();
    let trigger = upkeep.trigger.as_ref().unwrap();
    assert_eq!(trigger.step, Some(crate::TriggerStep::Upkeep));
    // The Aura's controller controls this trigger. Its attached host
    // restricts the active player, who can pay for the host (CR 603.3a).
    assert_eq!(trigger.controller_scope, crate::TriggerControllerScope::Any);
    assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
    assert!(
        upkeep
            .traits
            .contains(&vizier_content_magic::AbilityTrait::UsesAttachedObject)
    );
    assert_eq!(
        trigger.captures,
        [crate::TriggerCapture::StepAttachedObject]
    );
    let payment = upkeep.resolution_payment.as_ref().unwrap();
    assert_eq!(payment.payer, crate::TriggerPlayer::ActivePlayer);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    let program = catalog
        .program(upkeep.programs.resolution.unwrap())
        .unwrap();
    let [player, host] = program.parameters.as_slice() else {
        panic!("observed player and host")
    };
    assert!(step_host_sacrifice(program, *player, *host));
    assert_eq!(
        departure.trigger.as_ref().unwrap().captures,
        [crate::TriggerCapture::ZoneChangeSuccessor]
    );
    assert!(departure.resolution_payment.is_none());
}

#[test]
fn step_sacrifice_refuses_a_different_receipt_actor_or_object() {
    use crate::oracle_node::bindings::{Bindings, EventPlayer, Resolution, Scope};
    use crate::oracle_node::event_subject::ObservedPermanent;
    let body = serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{
            "cost":{"parts":[{"Mana":[{"Generic":2}]}]},
            "optional":true,"player":{"kind":"EventSubject"}
        }}}},
        {"kind":"If","args":{
            "condition":{"kind":"Not","args":{"kind":"PaymentChosen","args":0}},
            "otherwise":{"instructions":[]},
            "then":{"instructions":[
                {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Sacrifice","args":{
                    "choose":null,
                    "objects":{"kind":"One","args":{"kind":"EventSubject"}},
                    "players":{"kind":"One","args":{"kind":"EventSubject"}}
                }}}}
            ]}
        }}
    ]});
    let lower = |value: serde_json::Value| {
        let program: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            event_player: EventPlayer::TurnPlayer,
            observed_permanent: Some(ObservedPermanent::StepHost),
            bindings: Bindings::with_source(),
            ..Scope::default()
        };
        crate::oracle_node::body::lower_program(&mut Lowering::default(), &mut scope, &program)
            .is_ok()
    };
    assert!(lower(body.clone()));
    for (pointer, replacement) in [
        (
            "/instructions/1/args/condition/args/args",
            serde_json::json!(8),
        ),
        (
            "/instructions/1/args/then/instructions/0/args/operation/args/players/args/kind",
            serde_json::json!("AbilityController"),
        ),
        (
            "/instructions/1/args/then/instructions/0/args/operation/args/objects/args/kind",
            serde_json::json!("Source"),
        ),
    ] {
        let mut changed = body.clone();
        *changed.pointer_mut(pointer).unwrap() = replacement;
        assert!(!lower(changed), "accepted {pointer}");
    }
    let mut extra = body;
    let op = extra["instructions"][1]["args"]["then"]["instructions"][0].clone();
    extra["instructions"].as_array_mut().unwrap().push(op);
    assert!(!lower(extra));
}

#[test]
fn step_payment_receipt_and_continuation_are_required() {
    use crate::oracle_node::bindings::{EventPlayer, Resolution, Scope};
    use crate::oracle_node::event_subject::ObservedPermanent;
    let base = serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{"player":{"kind":"EventSubject"},"optional":true,"cost":{"parts":[{"Mana":[{"Generic":3}]}]}}}}},
        {"kind":"If","args":{"condition":{"kind":"Not","args":{"kind":"PaymentChosen","args":0}},"otherwise":{"instructions":[]},"then":{"instructions":[
            {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"DealDamage","args":{"source":{"kind":"Source"},"recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"EventSubject"}}},"amount":{"kind":"Constant","args":2},"preventable":true,"rider":null,"additional":[]}}}},
            {"kind":"Effect","args":{"result":u32::MAX - 1,"operation":{"kind":"SetTapped","args":{"objects":{"kind":"One","args":{"kind":"EventSubject"}},"tapped":true}}}}
        ]}}}
    ]});
    let lower = |value: serde_json::Value| {
        let program: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            event_player: EventPlayer::TurnPlayer,
            observed_permanent: Some(ObservedPermanent::StepHost),
            ..Scope::default()
        };
        super::super::super::body::lower_program(&mut Lowering::default(), &mut scope, &program)
            .is_ok()
    };
    assert!(lower(base.clone()));
    for (pointer, replacement) in [
        (
            "/instructions/1/args/condition/args/args",
            serde_json::json!(1),
        ),
        (
            "/instructions/1/args/then/instructions/1/args/operation/args/tapped",
            serde_json::json!(false),
        ),
        (
            "/instructions/1/args/then/instructions/0/args/operation/args/recipients/args/args/kind",
            serde_json::json!("AbilityController"),
        ),
    ] {
        let mut changed = base.clone();
        *changed.pointer_mut(pointer).unwrap() = replacement;
        assert!(!lower(changed), "accepted {pointer}");
    }
    let mut missing = base;
    missing["instructions"].as_array_mut().unwrap().pop();
    assert!(!lower(missing));
}

#[test]
fn fixed_mana_preserves_symbols_and_refuses_unsupported_costs() {
    let operation = ir::Operation::PayCost {
        player: ir::PlayerRef::AbilityController,
        cost: ir::Cost { parts: vec![] },
        optional: false,
    };
    let symbols: Vec<ir::ManaSymbol> = serde_json::from_value(serde_json::json!([
        {"Generic": 2}, {"Color": "Red"}
    ]))
    .unwrap();
    let result = fixed_mana(&mut Lowering::default(), &operation, &symbols).unwrap();
    assert_eq!(
        result.symbols,
        vec![
            crate::ManaSymbol::Generic(2),
            crate::ManaSymbol::Kind(crate::ManaKind::Red),
        ]
    );
    assert!(fixed_mana(&mut Lowering::default(), &operation, &[]).is_err());
    assert!(
        fixed_mana(
            &mut Lowering::default(),
            &operation,
            &[ir::ManaSymbol::Generic(0)]
        )
        .is_err()
    );
}

#[test]
fn normal_compile_keeps_fixed_payment_metadata() {
    use crate::oracle_node::CompilePath;

    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = crate::oracle_node::tests::probe_source(
        "Enchantment",
        "Whenever an opponent casts a spell, you may draw a card unless that player pays {1}.",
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
    assert_eq!(payment.payer, crate::TriggerPlayer::SubjectController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    assert_eq!(payment.repetition, crate::ResolutionPaymentRepetition::Once);
    assert!(matches!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::Fixed(_)
    ));
}

#[test]
fn source_power_payment_on_qualified_cast_has_caster_capture() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{Operation, ProposalKind};

    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = crate::oracle_node::tests::probe_source(
        "Artifact Creature — Human Soldier",
        "Whenever an opponent casts their first noncreature spell each turn, draw a card unless that player pays {X}, where X is this creature's power.",
    );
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
    let payment = trigger.resolution_payment.as_ref().unwrap();
    assert_eq!(payment.payer, crate::TriggerPlayer::SubjectController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    assert!(matches!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::DynamicGeneric(
            crate::ResolutionNumberExpressionSpec::SourcePower
        )
    ));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = &catalog.abilities[0];
    assert_eq!(
        ability.trigger.as_ref().unwrap().captures,
        [vizier_content_magic::TriggerCapture::SpellCaster]
    );
    assert!(
        ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some()
    );
}

#[test]
fn payment_branch_requires_the_producing_result() {
    let result = ir::ResultId(4);
    let condition = ir::Condition::Not(Box::new(ir::Condition::PaymentChosen(ir::ResultId(4))));
    assert_eq!(
        crate::oracle_node::flow::tests_payment(&condition, &result),
        Some(true)
    );
    assert_eq!(
        crate::oracle_node::flow::tests_payment(&condition, &ir::ResultId(5)),
        None
    );
}

#[test]
fn dynamic_payment_rejects_other_values_and_result_references() {
    use crate::oracle_node::bindings::{EventPlayer, Resolution, Scope};
    let base = serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{
            "player":{"kind":"EventSubject"}, "optional":true,
            "cost":{"parts":[{"ManaWithX":{"mana":["X"],"x":{"kind":"ObjectProperty","args":{
                "object":{"kind":"Source"},"property":"Power","information":"CurrentOrLastKnown"}}}}]}}}}},
        {"kind":"If","args":{"condition":{"kind":"Not","args":{"kind":"PaymentChosen","args":0}},
            "otherwise":{"instructions":[]},"then":{"instructions":[{"kind":"Effect","args":{
                "result":u32::MAX,"operation":{"kind":"Draw","args":{"amount":{"kind":"Constant","args":1},
                "players":{"kind":"One","args":{"kind":"AbilityController"}}}}}}]}}}
    ]});
    for change in 0..3 {
        let mut json = base.clone();
        if change == 0 {
            json["instructions"][0]["args"]["operation"]["args"]["cost"]["parts"][0]["ManaWithX"]
                ["x"]["args"]["property"] = "Toughness".into();
        } else if change == 1 {
            json["instructions"][1]["args"]["condition"]["args"]["args"] = 1.into();
        } else {
            json["instructions"][0]["args"]["operation"]["args"]["cost"]["parts"][0]["ManaWithX"]
                ["mana"] = serde_json::json!(["X", {"Generic": 1}]);
        }
        let program: ir::Program = serde_json::from_value(json).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            event_player: EventPlayer::SpellCaster(crate::ResolutionPaymentOutcome::Declined),
            ..Scope::default()
        };
        assert!(
            crate::oracle_node::body::lower_program(&mut Lowering::default(), &mut scope, &program)
                .is_err()
        );
    }
}
