use super::*;
use crate::oracle_node::{CompilePath, tests::probe_source};

#[test]
fn suspected_source_condition_requires_a_live_bound_source() {
    let condition = ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter: ir::ObjectFilter::State(ir::ObjectState::Suspected),
    };
    assert!(lower_condition(&mut Lowering::default(), &mut Scope::default(), &condition).is_err());
    let mut scope = Scope {
        bindings: super::super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    assert!(lower_condition(&mut Lowering::default(), &mut scope, &condition).is_ok());
    let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::ObjectIsSuspected,
            ..
        }
    )));
    crate::default_ruleset().unwrap().verify(&program).unwrap();
}

#[test]
fn repeat_offender_normal_compilation_emits_conditional_actions() {
    let source: crate::CardSource = serde_json::from_str(
        include_str!("../../../vizier-magic/tests/printed_recipient_roots/eliminate-sources.jsonl")
            .lines()
            .find(|line| line.contains("4d1885d1-212e-47ae-865f-e6dc4148ddf2"))
            .unwrap(),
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
    let program = &card.abilities[0].program;
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::ObjectIsSuspected,
            ..
        }
    )));
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::If {
                then_operations, else_operations, ..
            } if then_operations.iter().any(|op| matches!(op, Operation::ProposeEvent {
                kind: ProposalKind::CounterChange, ..
            })) && else_operations.iter().any(|op| matches!(op, Operation::ApplyAction {
                kind: ActionKind::SuspectObject, ..
            }))))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn private_player_action_payment_takes_a_look() {
    let program: ir::Program = serde_json::from_str(r#"{
        "instructions": [
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{
                "player":{"kind":"AbilityController"},"optional":true,
                "cost":{"parts":[{"PlayerAction":{
                    "player":{"kind":"AbilityController"},
                    "body":{"instructions":[{"kind":"Effect","args":{"result":99,"operation":{
                        "kind":"LookAt","args":{"player":{"kind":"AbilityController"},
                        "objects":{"kind":"Take","args":{"count":{"kind":"Constant","args":1},"from":"Top",
                            "objects":{"kind":"Zone","args":{"kind":"Card","filter":{"kind":"Any"},
                            "scope":{"Players":{"zone":"Library","players":{"kind":"One","args":{"kind":"AbilityController"}}}}}}}}}
                    }}}]}
                }}]}
            }}}},
            {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":0},
                "then":{"instructions":[{"kind":"Effect","args":{"result":98,"operation":{
                    "kind":"Draw","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Constant","args":1}}
                }}}]},"otherwise":{"instructions":[]}}}
        ]
    }"#).unwrap();
    for extent in [Extent::Whole, Extent::Step, Extent::Branch] {
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            extent,
            ..Scope::default()
        };
        let mut lowering = Lowering::default();
        let (consumed, result) = lower_at(&mut lowering, &mut scope, &program.instructions, 0);
        assert_eq!(consumed, 2);
        assert_eq!(result.is_ok(), extent != Extent::Step, "{extent:?}");
        if extent == Extent::Step {
            assert!(scope.emitter.body_is_empty());
        }
    }
}

#[test]
fn private_library_payment_preserves_the_paid_reveal() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut source = probe_source(
        "Creature — Wizard",
        "Kinship — At the beginning of your upkeep, you may look at the top card of your library. If it shares a creature type with this creature, you may reveal it. If you do, you gain 4 life.",
    );
    source.keywords.push("Kinship".into());
    source.power = Some("1".into());
    source.toughness = Some("1".into());
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let program = &card.abilities[0].program;
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::InspectLibraryTop,
            ..
        }
    )));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::Reveal,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn payment_guard_must_read_the_actual_result() {
    let result = ir::ResultId(7);
    assert_eq!(
        tests_payment(&ir::Condition::PaymentChosen(ir::ResultId(7)), &result),
        Some(false)
    );
    assert_eq!(
        tests_payment(
            &ir::Condition::Not(Box::new(ir::Condition::PaymentChosen(ir::ResultId(7)))),
            &result
        ),
        Some(true)
    );
    assert_eq!(
        tests_payment(&ir::Condition::PaymentChosen(ir::ResultId(8)), &result),
        None
    );
    assert_eq!(
        tests_payment(
            &ir::Condition::Not(Box::new(ir::Condition::PaymentChosen(ir::ResultId(8)))),
            &result
        ),
        None
    );
}

#[test]
fn waterbend_payment_keeps_draw_cost_and_declined_discard() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut source = probe_source(
        "Sorcery",
        "Draw three cards. Then discard a card unless you waterbend {2}.",
    );
    source.keywords = vec!["Waterbend".into()];
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let program = &card.abilities[0].program;
    let Some((position, inputs)) = program.operations.iter().enumerate().find_map(|(i, op)| {
        if let Operation::ApplyAction {
            kind: ActionKind::WaterbendOrDiscard,
            inputs,
            ..
        } = op
        {
            Some((i, inputs))
        } else {
            None
        }
    }) else {
        panic!("waterbend continuation")
    };
    assert!(waterbend_staged(program));
    assert!(program.operations[..position].iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            ..
        }
    )));
    for (register, expected) in [(inputs[1], 2), (inputs[2], 1)] {
        assert!(program.operations[..position].iter().any(|op| matches!(op,
            Operation::ConstInt { out, value } if *out == register && *value == expected)));
    }
    assert!(card.abilities[0].spec.effects.is_empty());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).unwrap(),
        source.oracle_text.unwrap()
    );
}

#[test]
fn waterbend_payment_refuses_distinct_payers_and_continuations() {
    let cost = ir::Cost {
        parts: vec![ir::CostPart::Waterbend(vec![ir::ManaSymbol::Generic(2)])],
    };
    let controller = ir::PlayerRef::AbilityController;
    let target = ir::PlayerRef::Target {
        slot: ir::TargetSlot(0),
        index: 0,
    };
    let empty = ir::Program {
        instructions: vec![],
    };
    let discard = ir::Program {
        instructions: vec![ir::Instruction::Effect {
            result: ir::ResultId(7),
            operation: ir::Operation::Discard {
                players: ir::PlayerSet::One(controller.clone()),
                amount: ir::Expr::Constant(1),
                random: false,
            },
        }],
    };
    let mut scope = Scope::default();
    let mut pair = Payment {
        receipt: 0,
        player: &target,
        cost: &cost,
        optional: true,
        negated: true,
        then: &discard,
        otherwise: &empty,
        last: false,
    };
    assert!(!waterbend_discard(&mut scope, &pair));
    pair.player = &controller;
    pair.optional = false;
    assert!(!waterbend_discard(&mut scope, &pair));
    pair.optional = true;
    pair.otherwise = &discard;
    assert!(!waterbend_discard(&mut scope, &pair));
    pair.otherwise = &empty;
    assert!(waterbend_discard(&mut scope, &pair));
}

#[test]
fn target_controller_toughness_payment_uses_existing_action() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let input = probe_source(
        "Instant",
        "Destroy target creature unless its controller pays life equal to its toughness. A creature destroyed this way can't be regenerated.",
    );
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&input)
    );
    let card = result.unwrap();
    let program = &card.abilities[0].program;
    assert!(program.operations.iter().any(|op| matches!(op, Operation::ConstInt { value, .. } if *value == crate::CounterPaymentSpec::TARGET_TOUGHNESS_SENTINEL)));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CounterTargetUnlessControllerPays,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn observed_spell_caster_unless_payment_optional_draw_compiles() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Whenever an opponent casts a spell, you may draw a card unless that player pays {1}.",
        "Whenever an opponent casts a noncreature spell, you may draw a card unless that player pays {4}.",
    ] {
        let input = probe_source("Enchantment", text);
        let (path, result) = compiler.compile_with_path(&input, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&input)
        );
        let card = result.unwrap();
        let ability = &card.abilities[0];
        let payment = ability
            .spec
            .trigger
            .as_ref()
            .unwrap()
            .resolution_payment
            .as_ref()
            .unwrap();
        assert_eq!(payment.payer, crate::TriggerPlayer::SubjectController);
        assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
        assert!(matches!(
            payment.cost,
            crate::ResolutionPaymentCostSpec::Fixed(_)
        ));
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::MayDrawCards,
                ..
            }
        )));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn toughness_payment_rejects_different_target_and_regeneration() {
    let cost: ir::Cost = serde_json::from_value(serde_json::json!({"parts":[{"Life":{"kind":"ObjectProperty","args":{"object":{"kind":"Target","args":{"slot":0,"index":0}},"property":"Toughness","information":"CurrentOrLastKnown"}}}]})).unwrap();
    let player: ir::PlayerRef = serde_json::from_value(serde_json::json!({"kind":"ControllerOf","args":{"kind":"Target","args":{"slot":0,"index":0}}})).unwrap();
    let empty = ir::Program {
        instructions: vec![],
    };
    for (slot, regeneration) in [(1, false), (0, true)] {
        let then: ir::Program = serde_json::from_value(serde_json::json!({"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Destroy","args":{"objects":{"kind":"One","args":{"kind":"Target","args":{"slot":slot,"index":0}}},"regeneration":regeneration}}}}]})).unwrap();
        let pair = Payment {
            receipt: 0,
            player: &player,
            cost: &cost,
            optional: true,
            negated: true,
            then: &then,
            otherwise: &empty,
            last: false,
        };
        assert!(counter_unless_pays(&pair).is_none());
    }
}

#[test]
fn observed_caster_payment_then_optional_draw() {
    let cost: ir::Cost =
        serde_json::from_value(serde_json::json!({"parts":[{"Mana":[{"Generic":4}]}]})).unwrap();
    let player = ir::PlayerRef::EventSubject;
    let then: ir::Program = serde_json::from_value(serde_json::json!({"instructions":[{"kind":"Optional","args":{"decider":{"kind":"AbilityController"},"body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Draw","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Constant","args":1}}}}}]}}}]})).unwrap();
    let empty = ir::Program {
        instructions: vec![],
    };
    let operation = ir::Operation::PayCost {
        player: player.clone(),
        cost: cost.clone(),
        optional: true,
    };
    let pair = Payment {
        receipt: 0,
        player: &player,
        cost: &cost,
        optional: true,
        negated: true,
        then: &then,
        otherwise: &empty,
        last: false,
    };
    let mut lowering = Lowering::default();
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        event_player: super::super::bindings::EventPlayer::SpellCaster(
            crate::ResolutionPaymentOutcome::Declined,
        ),
        ..Scope::default()
    };
    payment(&mut lowering, &mut scope, &operation, &pair, true).unwrap();
    let spec = scope.payment.as_ref().unwrap();
    assert_eq!(spec.payer, crate::TriggerPlayer::SubjectController);
    assert_eq!(spec.effect_on, crate::ResolutionPaymentOutcome::Declined);
    assert!(matches!(
        spec.cost,
        crate::ResolutionPaymentCostSpec::Fixed(_)
    ));
    let program = scope
        .emitter
        .finish(vizier_rules::ProgramKind::TriggerResolution);
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::MayDrawCards,
            ..
        }
    )));
    let mut unavailable = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    assert!(payment(&mut lowering, &mut unavailable, &operation, &pair, true).is_err());
}

#[test]
fn source_sacrifice_preserves_discard_and_announced_target() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (kind, text, action, targets) in [
        (
            "Creature — Thrull",
            "Whenever this creature attacks and isn't blocked, you may sacrifice it. If you do, defending player discards three cards.",
            ActionKind::TargetHandDiscardByChooser,
            0,
        ),
        (
            "Enchantment — Aura",
            "Enchant creature\nWhenever enchanted creature deals combat damage to a player, you may sacrifice this Aura. If you do, destroy target artifact.",
            ActionKind::DestroyObject,
            1,
        ),
    ] {
        let mut input = probe_source(kind, text);
        if targets > 0 {
            input.keywords.push("Enchant".into());
        }
        let (path, card) = compiler.compile_with_path(&input, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&input)
        );
        let card = card.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|a| a.spec.trigger.is_some())
            .unwrap();
        let sacrifice = ability
            .spec
            .trigger
            .as_ref()
            .unwrap()
            .resolution_sacrifice
            .as_ref()
            .unwrap();
        assert_eq!(
            sacrifice.controller,
            crate::TriggerPlayer::AbilityController
        );
        assert_eq!(
            sacrifice.chooser,
            crate::ResolutionSacrificeChooser::Controller
        );
        assert!(sacrifice.source_only);
        assert_eq!(sacrifice.predicate, crate::TargetSpecPredicate::Permanent);
        assert_eq!(sacrifice.minimum, 0);
        assert_eq!(
            sacrifice.effect_on,
            crate::ResolutionSacrificeOutcome::Sacrificed
        );
        assert_eq!(ability.spec.targets.len(), targets);
        assert!(
            ability
                .program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ApplyAction { kind, .. } if *kind == action))
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn a_source_sacrifice_keeps_the_damaged_player_beside_the_payer() {
    let audit = crate::oracle_node::tests::audit(
        "Creature — Zombie",
        "Whenever this creature deals combat damage to a player, you may sacrifice it. If you do, that player discards three cards.",
    );
    assert!(audit[0].admitted(), "{:?}", audit[0].refusals);
}

#[test]
fn source_sacrifice_rejects_nonempty_otherwise_and_foreign_payer() {
    let cost: ir::Cost = serde_json::from_value(serde_json::json!({"parts":[{"Sacrifice":{"objects":{"kind":"One","args":{"kind":"Source"}},"choose":null}}]})).unwrap();
    let operation = ir::Operation::PayCost {
        player: ir::PlayerRef::AbilityController,
        cost: cost.clone(),
        optional: true,
    };
    let effect: ir::Program = serde_json::from_value(serde_json::json!({"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Draw","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Constant","args":1}}}}}]})).unwrap();
    let empty = ir::Program {
        instructions: vec![],
    };
    let pair = Payment {
        receipt: 0,
        player: &ir::PlayerRef::AbilityController,
        cost: &cost,
        optional: true,
        negated: false,
        then: &effect,
        otherwise: &effect,
        last: false,
    };
    let mut lowering = Lowering::default();
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    assert!(optional_payment(&mut lowering, &mut scope, &operation, &pair).is_err());
    assert!(scope.controller_sacrifice.is_none());
    let foreign = Payment {
        player: &ir::PlayerRef::EventSubject,
        otherwise: &empty,
        ..pair
    };
    assert!(payment(&mut lowering, &mut scope, &operation, &foreign, true).is_err());
    assert!(scope.controller_sacrifice.is_none());
}

#[test]
fn mandatory_sacrifice_binds_unavailable_continuation() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "At the beginning of your upkeep, sacrifice a creature other than this creature. If you can't, this creature deals 7 damage to you.";
    let input = probe_source("Creature — Demon", text);
    let (path, node) = compiler.compile_with_path(&input, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&input)
    );
    let node = node.unwrap();
    let ability = &node.abilities[0];
    let trigger = ability.spec.trigger.as_ref().unwrap();
    let sacrifice = trigger.resolution_sacrifice.as_ref().unwrap();
    assert_eq!(
        sacrifice.controller,
        crate::TriggerPlayer::AbilityController
    );
    assert_eq!(sacrifice.minimum, 1);
    assert!(sacrifice.exclude_source);
    assert_eq!(
        sacrifice.effect_on,
        crate::ResolutionSacrificeOutcome::Unavailable
    );
    assert!(trigger.resolution_payment.is_none());
    assert!(
        sacrifice
            .effect_on
            .matches(crate::ResolutionSacrificeOutcome::Unavailable)
    );
    assert!(
        !sacrifice
            .effect_on
            .matches(crate::ResolutionSacrificeOutcome::Sacrificed)
    );
    assert!(
        !sacrifice
            .effect_on
            .matches(crate::ResolutionSacrificeOutcome::Declined)
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn mandatory_sacrifice_group_requires_full_payment() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "At the beginning of your upkeep, sacrifice two Swamps. If you can't, this creature deals 7 damage to you.";
    let input = probe_source("Creature — Demon", text);
    let (path, node) = compiler.compile_with_path(&input, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&input)
    );
    let node = node.unwrap();
    let ability = &node.abilities[0];
    let payment = ability
        .spec
        .trigger
        .as_ref()
        .unwrap()
        .resolution_payment
        .as_ref()
        .unwrap();
    assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    let crate::ResolutionPaymentCostSpec::MoveSelectedPermanents {
        mandatory,
        minimum,
        maximum,
        selection,
        ..
    } = &payment.cost
    else {
        panic!("expected group payment")
    };
    assert!(*mandatory);
    assert_eq!((*minimum, *maximum), (2, 2));
    assert_eq!(
        selection.controller,
        Some(crate::TriggerPlayer::AbilityController)
    );
    assert_eq!(selection.required_subtypes, ["Swamp"]);
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn mandatory_payment_rejects_otherwise_and_unbound_receipts() {
    let empty = ir::Program {
        instructions: vec![],
    };
    let nonempty = ir::Program {
        instructions: vec![ir::Instruction::If {
            condition: ir::Condition::PaymentChosen(ir::ResultId(9)),
            then: empty.clone(),
            otherwise: empty.clone(),
        }],
    };
    let cost = ir::Cost { parts: vec![] };
    let player = ir::PlayerRef::AbilityController;
    let pair = Payment {
        receipt: 0,
        player: &player,
        cost: &cost,
        optional: false,
        negated: true,
        then: &nonempty,
        otherwise: &nonempty,
        last: false,
    };
    let operation = ir::Operation::PayCost {
        player: player.clone(),
        cost: cost.clone(),
        optional: false,
    };
    let mut lowering = Lowering::default();
    let mut scope = Scope::default();
    assert!(mandatory_sacrifice(&mut lowering, &mut scope, &operation, &pair).is_err());
    assert!(scope.payment.is_none());
    assert!(scope.controller_sacrifice.is_none());
    assert_eq!(
        tests_payment(
            &ir::Condition::PaymentChosen(ir::ResultId(9)),
            &ir::ResultId(8)
        ),
        None
    );
    assert_eq!(
        tests_payment(
            &ir::Condition::Not(Box::new(ir::Condition::PaymentChosen(ir::ResultId(9)))),
            &ir::ResultId(9)
        ),
        Some(true)
    );
}

#[test]
fn optional_target_untap_compiles_to_deployed_trigger_program() {
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"cd444267-712c-450f-a349-e27faf4f4c7c","name":"Soldevi Golem","layout":"normal","mana_cost":"{4}","type_line":"Artifact Creature — Golem","oracle_text":"This creature doesn't untap during your untap step.\nAt the beginning of your upkeep, you may untap target tapped creature an opponent controls. If you do, untap this creature.","power":"5","toughness":"3"}"#).unwrap();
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
    let ability = &card.abilities[1];
    assert!(ability.trigger_optional);
    let [player, target, source] = ability.program.parameters.as_slice() else {
        panic!("trigger inputs")
    };
    assert_eq!(
        (player.value_type, target.value_type, source.value_type),
        (ValueType::Player, ValueType::Target, ValueType::Object)
    );
    assert!(matches!(ability.program.operations.as_slice(), [
        Operation::ValidateTarget { target: validated, target_spec: 1 },
        Operation::AsTarget { out: source_target, input },
        Operation::ConstBool { out: state, value: false },
        Operation::ApplyAction { kind: ActionKind::SetObjectTapped, inputs: first, continuation_slot: None, item_bound: 1 },
        Operation::ApplyAction { kind: ActionKind::SetObjectTapped, inputs: second, continuation_slot: None, item_bound: 1 },
        Operation::Return,
    ] if validated == target && input == source && first.as_slice() == [*target, *state] && second.as_slice() == [*source_target, *state]));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn optional_untap_receipt_rejects_wrong_result_and_recipient() {
    let base = serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{"player":{"kind":"AbilityController"},"optional":true,"cost":{"parts":[{"ChangeTapState":{"symbol":false,"tapped":false,"selections":[{"choose":null,"objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}}]}}]}}}}},
        {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":0},"otherwise":{"instructions":[]},"then":{"instructions":[{"kind":"Effect","args":{"result":1,"operation":{"kind":"SetTapped","args":{"objects":{"kind":"One","args":{"kind":"Source"}},"tapped":false}}}}]}}}
    ]});
    let lower = |value: serde_json::Value| {
        let program: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            bindings: super::super::bindings::Bindings::with_source(),
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, true);
        super::super::body::lower_program(&mut Lowering::default(), &mut scope, &program).is_ok()
    };
    assert!(lower(base.clone()));
    let mut wrong_receipt = base.clone();
    wrong_receipt["instructions"][1]["args"]["condition"]["args"] = 1.into();
    assert!(!lower(wrong_receipt));
    let mut wrong_recipient = base;
    wrong_recipient["instructions"][1]["args"]["then"]["instructions"][0]["args"]["operation"]["args"]
        ["objects"]["args"]["kind"] = "EventSubject".into();
    assert!(!lower(wrong_recipient));
}

#[test]
fn created_token_exile_payment_binds_actual_moved_count() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{Operation, ProposalKind, ValueType};

    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut source = super::super::tests::probe_source(
        "Artifact Creature — Construct",
        "At the beginning of your upkeep, you may exile any number of tokens created with this creature. If you do, put that many +1/+1 counters on this creature.",
    );
    source.power = Some("1".into());
    source.toughness = Some("1".into());
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| ability.spec.resolution_payment.is_some())
        .unwrap();
    let payment = ability.spec.resolution_payment.as_ref().unwrap();
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
    if let crate::ResolutionPaymentCostSpec::MoveSelectedPermanents {
        selection,
        destination,
        quantity_variable,
        minimum,
        ..
    } = &payment.cost
    {
        assert_eq!(*destination, crate::AbilityZone::Exile);
        assert_eq!(
            selection.creator,
            Some(crate::ResolutionObjectDefinition::Source)
        );
        assert_eq!((*quantity_variable, *minimum), (1, 0));
    } else {
        panic!("unexpected payment: {:?}", payment.cost);
    }
    let parameters = &ability.program.parameters;
    assert_eq!(parameters.len(), 2);
    assert_eq!(
        (parameters[0].value_type, parameters[1].value_type),
        (ValueType::Target, ValueType::Int)
    );
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        Operation::ProposeEvent { kind: ProposalKind::CounterChange, inputs }
        if inputs.as_slice().first() == Some(&parameters[0]) && inputs.last() == Some(&parameters[1]))));
    let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
    let _ =
        crate::compile_oracle_fixture_artifact(&serde_json::to_string(&source).unwrap(), &evidence)
            .unwrap();
}

#[test]
fn created_token_payment_rejects_unrelated_or_filtered_pools() {
    let part: oracle_ir_grammar::model::ir::CostPart = serde_json::from_value(serde_json::json!({
        "Move": {"destination":{"Exile":{"arrival":{"counters":[],"states":[]},"visibility":"FaceUp"}},
        "selections":[{"choose":"AnyNumber","objects":{"kind":"Zone","args":{
            "kind":"Permanent","scope":{"Shared":"Battlefield"},
            "filter":{"kind":"AllOf","args":[{"kind":"Token"},{"kind":"CreatedWith","args":{"kind":"Source"}}]}
        }}}]}
    })).unwrap();
    assert!(super::super::cost::created_token_exile(&part).is_some());
    let mut json = serde_json::to_value(part).unwrap();
    json["Move"]["selections"][0]["objects"]["args"]["filter"]["args"][1] =
        serde_json::json!({"kind":"Token"});
    let wrong = serde_json::from_value(json).unwrap();
    assert!(super::super::cost::created_token_exile(&wrong).is_none());
}

#[test]
fn created_token_payment_checks_receipt_and_consumer() {
    let base = serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{"player":{"kind":"AbilityController"},"optional":true,"cost":{"parts":[{"Move":{"destination":{"Exile":{"arrival":{"counters":[],"states":[]},"visibility":"FaceUp"}},"selections":[{"choose":"AnyNumber","objects":{"kind":"Zone","args":{"kind":"Permanent","scope":{"Shared":"Battlefield"},"filter":{"kind":"AllOf","args":[{"kind":"CreatedWith","args":{"kind":"Source"}},{"kind":"Token"}]}}}}]}}]}}}}},
        {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":0},"otherwise":{"instructions":[]},"then":{"instructions":[
            {"kind":"Effect","args":{"result":4,"operation":{"kind":"PutCounters","args":{"placements":[{"amount":{"kind":"CountObjects","args":{"kind":"CostObjects","args":{"component":[0],"payment":{"Resolution":0},"phase":"Before","view":"Performed"}}},"kind":{"PowerToughness":[1,1]},"recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}},"selection":null}]}}}}
        ]}}}
    ]});
    let lower = |input: serde_json::Value| {
        let program: ir::Program = serde_json::from_value(input).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            source_event: true,
            bindings: super::super::bindings::Bindings::with_source(),
            ..Scope::default()
        };
        super::super::body::lower_program(&mut Lowering::default(), &mut scope, &program).is_ok()
    };
    assert!(lower(base.clone()));
    let mut wrong_receipt = base.clone();
    wrong_receipt["instructions"][1]["args"]["then"]["instructions"][0]["args"]["operation"]["args"]
        ["placements"][0]["amount"]["args"]["args"]["payment"]["Resolution"] = 9.into();
    assert!(!lower(wrong_receipt));
    let mut wrong_phase = base;
    wrong_phase["instructions"][1]["args"]["then"]["instructions"][0]["args"]["operation"]["args"]
        ["placements"][0]["amount"]["args"]["args"]["view"] = "Inputs".into();
    assert!(!lower(wrong_phase));
}

#[test]
fn attached_optional_payment_consumes_exact_receipt_and_branches() {
    use super::super::event_subject::Role;
    let base = serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{"player":{"kind":"AbilityController"},"optional":true,"cost":{"parts":[{"Mana":[{"Generic":1}]}]}}}}},
        {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":0},
            "then":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"Counter","args":{"destination":{"OwnersGraveyard":{"counters":[],"states":[]}},"destination_when":null,"objects":{"kind":"One","args":{"kind":"EventStackObject"}}}}}}]},
            "otherwise":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"Destroy","args":{"objects":{"kind":"One","args":{"kind":"Source"}},"regeneration":true}}}}]}}}
    ]});
    for edit in 0..5 {
        let mut input = base.clone();
        if edit == 1 {
            input["instructions"][1]["args"]["condition"]["args"] = 1.into();
        }
        if edit == 2 {
            input["instructions"][0]["args"]["operation"]["args"]["optional"] = false.into();
        }
        if edit == 3 {
            input["instructions"][1]["args"]["then"]["instructions"][0]["args"]["operation"]["args"]
                ["objects"]["args"]["kind"] = "Source".into();
        }
        if edit == 4 {
            input["instructions"][1]["args"]["otherwise"]["instructions"][0]["args"]["operation"]
                ["args"]["regeneration"] = false.into();
        }
        let program: ir::Program = serde_json::from_value(input).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            subject_role: Role::AttachedActivatedStackAbility,
            bindings: super::super::bindings::Bindings::with_source(),
            ..Scope::default()
        };
        let result = super::body::lower_program(&mut Lowering::default(), &mut scope, &program);
        assert_eq!(result.is_ok(), edit == 0, "edit {edit}: {result:?}");
        if edit == 0 {
            assert_eq!(
                scope
                    .emitter
                    .finish(vizier_rules::ProgramKind::TriggerResolution),
                vizier_content_magic::attached_trigger_programs::counter_activated_ability()
            );
            assert!(scope.payment.is_some());
            assert!(scope.payment_alternate.is_some());
        }
    }
}

#[test]
fn attached_combat_payment_requires_tap_and_same_observed_combatant() {
    use super::super::event_subject::Role;
    let base = serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{"player":{"kind":"AbilityController"},"optional":true,"cost":{"parts":[{"Mana":[{"Generic":1}]}]}}}}},
        {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":0},
            "then":{"instructions":[
                {"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"SetTapped","args":{"objects":{"kind":"One","args":{"kind":"EventSubject"}},"tapped":true}}}},
                {"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"Keyword","args":{"actor":{"kind":"One","args":{"kind":"AbilityController"}},"action":{"RemoveFromCombatUnblocking":{"object":{"kind":"EventSubject"}}}}}}}
            ]},
            "otherwise":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_293_u32,"operation":{"kind":"Destroy","args":{"objects":{"kind":"One","args":{"kind":"Source"}},"regeneration":true}}}}]}}}
    ]});
    for edit in 0..4 {
        let mut input = base.clone();
        if edit == 1 {
            input["instructions"][1]["args"]["then"]["instructions"][0]["args"]["operation"]["args"]
                ["tapped"] = false.into();
        }
        if edit == 2 {
            input["instructions"][1]["args"]["then"]["instructions"][1]["args"]["operation"]["args"]
                ["action"]["RemoveFromCombatUnblocking"]["object"]["kind"] = "Source".into();
        }
        if edit == 3 {
            input["instructions"][1]["args"]["then"]["instructions"]
                .as_array_mut()
                .unwrap()
                .swap(0, 1);
        }
        let program: ir::Program = serde_json::from_value(input).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            subject_role: Role::AttachedCombat,
            bindings: super::super::bindings::Bindings::with_source(),
            ..Scope::default()
        };
        let result = super::body::lower_program(&mut Lowering::default(), &mut scope, &program);
        assert_eq!(result.is_ok(), edit == 0, "edit {edit}: {result:?}");
        if edit == 0 {
            assert_eq!(
                scope
                    .emitter
                    .finish(vizier_rules::ProgramKind::TriggerResolution),
                vizier_content_magic::attached_trigger_programs::remove_attached_combatant()
            );
            assert!(scope.uses_attached_object);
            assert!(scope.payment_alternate.is_some());
        }
    }
}

#[test]
fn imprison_normal_compilation_keeps_payment_outcomes() {
    crate::compiler_assigned_corpus_aura_tests::imprison_oracle_compiles_and_renders();
}

#[test]
fn chosen_hand_reveal_payment_preserves_its_count_and_receipt() {
    let base = serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{
            "player":{"kind":"AbilityController"},"optional":true,
            "cost":{"parts":[{"Reveal":{"count":"AnyNumber","filter":{"kind":"Color","args":"Black"},"random":false}}]}
        }}}},
        {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":0},"otherwise":{"instructions":[]},"then":{"instructions":[
            {"kind":"Effect","args":{"result":1,"operation":{"kind":"GainLife","args":{
                "players":{"kind":"One","args":{"kind":"AbilityController"}},
                "amount":{"kind":"CountObjects","args":{"kind":"CostObjects","args":{"component":[0],"payment":{"Resolution":0},"phase":"Before","view":"Inputs"}}}
            }}}}
        ]}}}
    ]});
    let lower = |input: serde_json::Value| {
        let program: ir::Program = serde_json::from_value(input).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            source_event: true,
            bindings: super::super::bindings::Bindings::with_source(),
            ..Scope::default()
        };
        super::super::body::lower_program(&mut Lowering::default(), &mut scope, &program).is_ok()
    };
    assert!(lower(base.clone()));
    let mut wrong_receipt = base.clone();
    wrong_receipt["instructions"][1]["args"]["then"]["instructions"][0]["args"]["operation"]["args"]
        ["amount"]["args"]["args"]["payment"]["Resolution"] = 9.into();
    assert!(!lower(wrong_receipt));
    let mut random = base;
    random["instructions"][0]["args"]["operation"]["args"]["cost"]["parts"][0]["Reveal"]["random"] =
        true.into();
    assert!(!lower(random));
}

#[test]
fn nightshade_assassin_compiles_through_node_payment() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"370c5e5f-709b-415b-9b65-3f224d6ef1c7",
        "name":"Nightshade Assassin", "layout":"normal", "mana_cost":"{2}{B}{B}",
        "type_line":"Creature — Human Assassin", "power":"2", "toughness":"1",
        "colors":["B"], "color_identity":["B"],
        "oracle_text":"First strike\nWhen this creature enters, you may reveal X black cards in your hand. If you do, target creature gets -X/-X until end of turn.\nMadness {1}{B} (If you discard this card, discard it into exile. When you do, cast it for its madness cost or put it into your graveyard.)",
        "keywords":["Madness","First strike"]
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
    assert!(result.is_ok(), "{:?}", compiler.audit_nodes(&source));
}
