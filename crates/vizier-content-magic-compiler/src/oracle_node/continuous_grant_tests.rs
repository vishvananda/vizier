//! Keyword ability grants use the same contribution as ordinary keyword grants.
use super::*;
use crate::oracle_node::CompilePath;

#[test]
fn touch_of_vitae_grant_and_draw_have_distinct_companions() {
    use vizier_content_magic::StaticOperation;
    use vizier_rules::{ActionKind, ScheduleBoundaryKind, ScheduleStep};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"84f1e596-f56f-48c9-9bff-2c0bb2cea2d3",
        "name":"Touch of Vitae", "layout":"normal", "mana_cost":"{2}{G}",
        "type_line":"Instant",
        "oracle_text":"Until end of turn, target creature gains haste and \"{0}: Untap this creature. Activate only once.\"\nDraw a card at the beginning of the next turn's upkeep."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 3);
    let primary = &card.abilities[0];
    let granted = card
        .abilities
        .iter()
        .find(|ability| ability.spec.activation.is_some())
        .unwrap();
    let delayed = card
        .abilities
        .iter()
        .find(|ability| ability.spec.trigger.is_some())
        .unwrap();
    assert!(!granted.intrinsic && !delayed.intrinsic);
    assert_eq!(
        granted.ordinal,
        super::super::attachment::companion_ordinal(0)
    );
    assert_eq!(
        delayed.ordinal,
        crate::compiler_schedule::linked_ordinal(primary.link.unwrap().group)
    );
    assert_ne!(granted.ordinal, delayed.ordinal);
    assert_eq!(
        granted.spec.activation.as_ref().unwrap().tracking,
        crate::ActivationTracking::OncePerObject
    );
    assert!(primary.continuous_programs.iter().any(|program| matches!(
        vizier_content_magic::decode_static_operation(program),
        Ok(StaticOperation::GrantAbility { ordinal, independent: true, only_if_no_rampage: false }) if ordinal == granted.ordinal
    )));
    assert!(primary.continuous_programs.iter().any(|program| matches!(
        vizier_content_magic::decode_static_operation(program),
        Ok(StaticOperation::GrantKeyword {
            keyword: crate::GrantedKeyword::Haste,
            ..
        })
    )));
    assert!(primary.program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: DurationKind::UntilEndOfTurn,
            ..
        }
    )));
    assert!(primary.program.operations.iter().any(|op| matches!(op,
        Operation::Capture { capture_tag: 0, value } if *value == primary.program.parameters[0])));
    assert!(primary.program.operations.iter().any(|op| matches!(op, Operation::ConstScheduleBoundary { value, .. } if *value == ScheduleBoundaryKind::any(ScheduleStep::Upkeep))));
    assert!(primary.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            ..
        }
    )));
    let untapped = granted
        .program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::ConstBool { out, value: false } = op {
                Some(*out)
            } else {
                None
            }
        })
        .unwrap();
    assert!(granted.program.operations.iter().any(|op| matches!(op,
        Operation::ProposeEvent { kind: vizier_rules::ProposalKind::TapState, inputs }
        if inputs.as_slice() == [granted.program.parameters[0], untapped])));
    assert!(delayed.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Draw,
            ..
        }
    )));
    assert_eq!(primary.link.unwrap().group, delayed.link.unwrap().group);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert!(catalog.abilities.iter().any(|ability| {
        ability.activation.as_ref().is_some_and(|activation| {
            activation.tracking == vizier_content_magic::ActivationTracking::OncePerObject
        })
    }));
}

#[test]
fn temporary_activated_grant_refuses_non_singleton_and_live_effects() {
    let base = serde_json::json!({"kind":"CreateContinuousEffect","args":{
        "source":{"kind":"Source"},
        "affected":{"Objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
        "changes":[{"kind":"GrantAbility","args":{"kind":"Activated","args":{
            "origin":"Ordinary", "cost":{"parts":[{"Mana":[{"Generic":0}]}]},
            "limits":{"once":true,"once_each_turn":false,"sorcery":false,"condition":null,"activators":null,"keyword":null,"modifiers":[]},
            "announcement":{"targets":[],"modes":null},
            "body":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"SetTapped","args":{"objects":{"kind":"One","args":{"kind":"Source"}},"tapped":false}}}}]}
        }}}], "duration":"EndOfTurn", "evaluation":"Snapshot"
    }});
    for (field, value) in [
        ("evaluation", serde_json::json!("LiveObjects")),
        (
            "affected",
            serde_json::json!({"Objects":{"kind":"Targets","args":0}}),
        ),
    ] {
        let mut input = base.clone();
        input["args"][field] = value;
        let operation: ir::Operation = serde_json::from_value(input).unwrap();
        if let ir::Operation::CreateContinuousEffect {
            source,
            affected,
            changes,
            duration,
            evaluation,
        } = &operation
        {
            let mut scope = Scope {
                resolution: Resolution::Spell,
                ..Scope::default()
            };
            let target = scope.emitter.target(ValueType::Target);
            scope.bindings.bind_target(0, 0, target, true);
            scope.emitter.begin_body();
            let effect = Effect {
                source,
                affected,
                changes,
                duration,
                evaluation,
            };
            assert!(
                create(&mut Lowering::default(), &mut scope, &operation, &effect).is_err(),
                "{field}"
            );
        } else {
            panic!("continuous effect");
        }
    }
}

#[test]
fn musician_conditional_counter_payment_grant_normal_path() {
    crate::compiler_ice_proofs::assert_musician_grant();
}

#[test]
fn conditional_grant_refuses_uncomparable_nested_ability() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind": "CreateContinuousEffect", "args": {
            "source": {"kind": "Source"},
            "affected": {"Objects": {"kind": "One", "args": {"kind": "Target", "args": {"slot": 0, "index": 0}}}},
            "changes": [{"kind": "GrantAbilityIfAbsent", "args": {"kind": "Keyword", "args": {"kind":"Flying"}}}],
            "duration": "Indefinite", "evaluation": "Snapshot"
        }
    })).unwrap();
    let ir::Operation::CreateContinuousEffect {
        source,
        affected,
        changes,
        duration,
        evaluation,
    } = &operation
    else {
        panic!("continuous effect");
    };
    let mut scope = Scope {
        resolution: Resolution::Activated,
        final_step: true,
        ..Scope::default()
    };
    let target = scope.emitter.target(ValueType::Target);
    scope.bindings.bind_target(0, 0, target, true);
    scope.emitter.begin_body();
    let effect = Effect {
        source,
        affected,
        changes,
        duration,
        evaluation,
    };
    assert!(create(&mut Lowering::default(), &mut scope, &operation, &effect).is_err());
}

#[test]
fn floating_shield_source_color_protection_is_a_node_program() {
    let card: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "332716fb-cc1c-4a6f-b7d4-bd7f13cfa438",
        "name": "Floating Shield", "layout": "normal", "mana_cost": "{2}{W}",
        "type_line": "Enchantment — Aura", "keywords": ["Enchant"],
        "oracle_text": "Enchant creature\nAs this Aura enters, choose a color.\nEnchanted creature has protection from the chosen color. This effect doesn't remove this Aura.\nSacrifice this Aura: Target creature gains protection from the chosen color until end of turn."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[3];
    assert_eq!(ability.spec.targets.len(), 1);
    assert_eq!(
        ability.spec.activation.as_ref().unwrap().source_disposition,
        crate::ActivationSourceDisposition::Sacrifice
    );
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        Operation::Query { kind: vizier_rules::QueryKind::ObjectChosenColor, inputs, .. }
            if inputs == &ability.program.parameters[..1])));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: DurationKind::UntilEndOfTurn,
            ..
        }
    )));
    assert!(matches!(
        vizier_content_magic::decode_static_operation(&ability.continuous_programs[0]),
        Ok(
            vizier_content_magic::StaticOperation::ProtectionFromCapturedColors {
                target_capture: 0,
                colors_capture: 1
            }
        )
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn source_chosen_protection_rejects_a_different_quality() {
    let chosen: ir::Protection = serde_json::from_value(serde_json::json!({
        "Objects": {"kind": "Any", "filter": {"kind": "Chosen", "args": "Color"}}
    }))
    .unwrap();
    assert!(super::super::keyword::source_chosen_color(&chosen));
    let other: ir::Protection = serde_json::from_value(serde_json::json!({
        "Objects": {"kind": "Any", "filter": {"kind": "Chosen", "args": "LandType"}}
    }))
    .unwrap();
    assert!(!super::super::keyword::source_chosen_color(&other));
}

#[test]
fn source_chosen_protection_requires_its_entry_binding_and_duration() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"CreateContinuousEffect", "args":{
            "source":{"kind":"Source"},
            "affected":{"Objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
            "changes":[{"kind":"GrantKeyword","args":{"kind":"Protection","args":{"Objects":{"kind":"Any","filter":{"kind":"Chosen","args":"Color"}}}}}],
            "duration":"EndOfTurn", "evaluation":"Snapshot"
        }
    })).unwrap();
    let ir::Operation::CreateContinuousEffect {
        source,
        affected,
        changes,
        duration,
        evaluation,
    } = &operation
    else {
        panic!("continuous effect")
    };
    for (has_choice, actual_duration, accepted) in [
        (true, duration, true),
        (false, duration, false),
        (true, &ir::Duration::Indefinite, false),
    ] {
        let mut lowering = Lowering::default();
        if has_choice {
            lowering.entry_value = Some(super::super::replacement::EntryChoice::Single(
                crate::EntryValueKind::Color,
            ));
        }
        let mut scope = Scope {
            resolution: Resolution::Activated,
            final_step: true,
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, true);
        scope.emitter.begin_body();
        let effect = Effect {
            source,
            affected,
            changes,
            duration: actual_duration,
            evaluation,
        };
        assert_eq!(
            create(&mut lowering, &mut scope, &operation, &effect).is_ok(),
            accepted
        );
        assert_eq!(scope.source_chosen_color_protection, accepted);
    }
}

#[test]
fn next_upkeep_keyword_grant_has_controller_deadline_and_catalog() {
    let card: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000ce52",
        "name": "Upkeep Grant Witness", "layout": "normal", "mana_cost": "{3}{G}",
        "type_line": "Creature — Djinn", "power": "4", "toughness": "5",
        "oracle_text": "At the beginning of your upkeep, target non-Wall creature an opponent controls gains forestwalk until your next upkeep."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert!(
        ability
            .referenced_keywords()
            .any(|k| k == crate::GrantedKeyword::Forestwalk)
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: DurationKind::UntilNextStep {
                player: vizier_rules::DurationPlayer::EffectController,
                step: vizier_rules::DurationStep::Upkeep
            },
            ..
        }
    )));
    assert!(matches!(
        vizier_content_magic::decode_static_operation(&ability.continuous_programs[0]),
        Ok(vizier_content_magic::StaticOperation::GrantCapturedKeyword { .. })
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

fn banding(
    amount: Option<ir::Expr>,
    cost: Option<ir::Cost>,
    filter: Option<ir::ObjectFilter>,
) -> ir::Ability {
    ir::Ability::Mechanic {
        mechanic: ir::Mechanic::Banding,
        amount,
        cost,
        filter,
    }
}

#[test]
fn keyword_ability_grant_checks_all_parameters() {
    let mut lowering = Lowering::default();
    assert_eq!(
        granted_keyword_ability(&mut lowering, &banding(None, None, None)).unwrap(),
        crate::GrantedKeyword::Banding
    );
    assert_eq!(
        granted_keyword_ability(&mut lowering, &ir::Ability::Keyword(ir::Keyword::Flying)).unwrap(),
        crate::GrantedKeyword::Flying
    );
    // A granted flash is read by the casting timing check (rule 702.8a).
    assert_eq!(
        granted_keyword_ability(&mut lowering, &ir::Ability::Keyword(ir::Keyword::Flash)).unwrap(),
        crate::GrantedKeyword::Flash
    );
    // The flanking marker alone lacks its trigger (rule 702.25a).
    for ability in [
        banding(Some(ir::Expr::Constant(1)), None, None),
        banding(None, Some(ir::Cost { parts: vec![] }), None),
        banding(None, None, Some(ir::ObjectFilter::Any)),
        ir::Ability::Keyword(ir::Keyword::Flanking),
    ] {
        assert!(granted_keyword_ability(&mut lowering, &ability).is_err());
    }
    let mut scope = Scope::default();
    let guarded = ir::Change::GrantAbilityIfAbsent(Box::new(banding(None, None, None)));
    assert!(lower_change(&mut lowering, &mut scope, &guarded, None).is_err());
}

#[test]
fn banding_grants_compile_with_recipient_duration_and_keyword_metadata() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (type_line, text, duration, target) in [
        (
            "Creature — Giant",
            "{G}: This creature gains banding until end of turn.",
            DurationKind::UntilEndOfTurn,
            false,
        ),
        (
            "Artifact",
            "{2}: Target creature gains banding until end of turn.",
            DurationKind::UntilEndOfTurn,
            true,
        ),
        (
            "Creature — Construct",
            "At the beginning of combat on your turn, this creature gains banding until end of combat.",
            DurationKind::UntilEndOfCombat,
            false,
        ),
    ] {
        let mut source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000ce51",
            "name": "Grant Witness", "layout": "normal", "mana_cost": "{2}",
            "type_line": type_line, "oracle_text": text
        });
        if type_line.starts_with("Creature") {
            source["power"] = "2".into();
            source["toughness"] = "2".into();
        }
        let card: crate::CardSource = serde_json::from_value(source).unwrap();
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|ability| !ability.continuous_programs.is_empty())
            .unwrap();
        assert_eq!(!ability.spec.targets.is_empty(), target);
        assert!(
            ability
                .referenced_keywords()
                .any(|keyword| keyword == crate::GrantedKeyword::Banding)
        );
        assert!(
            ability.program.operations.iter().any(
                |op| matches!(op, Operation::ConstDuration { value, .. } if *value == duration)
            )
        );
        assert!(
            ability
                .continuous_programs
                .iter()
                .any(|program| program.operations.iter().any(|op| matches!(
                    op,
                    Operation::EmitContribution {
                        kind: ContributionKind::GrantKeyword,
                        ..
                    }
                )))
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        assert!(catalog.registries.keywords.id_for("Banding").is_some());
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn earthbind_entry_grants_attachment_keyword_loss() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"e8e35b49-8cfb-4fb5-89aa-8050f15b11bf",
        "name":"Earthbind", "layout":"normal", "mana_cost":"{R}",
        "type_line":"Enchantment — Aura", "keywords":["Enchant"],
        "oracle_text":"Enchant creature\nWhen this Aura enters, if enchanted creature has flying, this Aura deals 2 damage to that creature and this Aura gains \"Enchanted creature loses flying.\""
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[1];
    assert!(matches!(
        ability
            .spec
            .trigger
            .as_ref()
            .unwrap()
            .intervening_condition
            .as_ref(),
        Some(crate::TriggerConditionSpec::AttachedObjectHasKeyword {
            keyword: crate::GrantedKeyword::Flying
        })
    ));
    assert!(ability.spec.uses_attached_object());
    assert!(
        ability
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { value: 2, .. }))
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Damage,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: DurationKind::WhileSource,
            ..
        }
    )));
    assert!(matches!(
        crate::decode_static_operation(&ability.continuous_programs[0]),
        Ok(
            crate::StaticOperation::RemoveCapturedKeywordFromSourceAttachment {
                keyword_capture: 0
            }
        )
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn attachment_loss_requires_source_and_indefinite_duration() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"CreateContinuousEffect", "args":{
            "source":{"kind":"Source"},
            "affected":{"Objects":{"kind":"One","args":{"kind":"Source"}}},
            "changes":[{"kind":"GrantAbility","args":{"kind":"Static","args":{
                "kind":"Ordinary", "affected":{"Objects":{"kind":"One","args":{"kind":"AttachedTo","args":{"kind":"Source"}}}},
                "changes":[{"kind":"LosesAbility","args":{"kind":"Term","args":{"family":"CheckHasable","form":"Flying","operands":[]}}}]
            }}}], "duration":"EndOfTurn", "evaluation":"Snapshot"
        }
    })).unwrap();
    if let ir::Operation::CreateContinuousEffect {
        source,
        affected,
        changes,
        duration,
        evaluation,
    } = &operation
    {
        let effect = Effect {
            source,
            affected,
            changes,
            duration,
            evaluation,
        };
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            source_entry: true,
            ..Scope::default()
        };
        assert!(create(&mut Lowering::default(), &mut scope, &operation, &effect).is_err());
    } else {
        panic!("continuous effect");
    }
}

#[test]
fn dreams_arrival_grants_upkeep_and_exiles_on_departure() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"3b6cf935-3b99-4371-a797-6f40b89adeeb", "name":"Dreams of the Dead",
        "layout":"normal", "mana_cost":"{3}{U}", "type_line":"Enchantment",
        "oracle_text":"{1}{U}: Return target white or black creature card from your graveyard to the battlefield. That creature gains \"Cumulative upkeep {2}.\" If the creature would leave the battlefield, exile it instead of putting it anywhere else. (At the beginning of its controller's upkeep, that player puts an age counter on it, then sacrifices it unless they pay its upkeep cost for each age counter on it.)"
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
    let ability = &card.abilities[0];
    assert!(matches!(
        ability.spec.targets.as_slice(),
        [crate::TargetSpec {
            predicate: crate::TargetSpecPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::ControllerGraveyard,
                ..
            },
            ..
        }]
    ));
    let inputs = ability
        .program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::ApplyAction {
                kind: ActionKind::CounteredObjectRelocation,
                inputs,
                ..
            } = op
            {
                Some(inputs)
            } else {
                None
            }
        })
        .expect("arrival procedure");
    assert_eq!(inputs.len(), 10);
    let int_value = |register| {
        ability.program.operations.iter().find_map(|op| {
            if let Operation::ConstInt { out, value } = op
                && *out == register
            {
                Some(*value)
            } else {
                None
            }
        })
    };
    let bool_value = |register| {
        ability.program.operations.iter().find_map(|op| {
            if let Operation::ConstBool { out, value } = op
                && *out == register
            {
                Some(*value)
            } else {
                None
            }
        })
    };
    assert_eq!(
        int_value(inputs[4]),
        Some(i64::from(u32::MAX - ability.ordinal))
    );
    assert_eq!(bool_value(inputs[5]), Some(true));
    assert_eq!(bool_value(inputs[6]), Some(true));
    assert_eq!(bool_value(inputs[9]), Some(false));
    let companion = card
        .abilities
        .iter()
        .find(|a| a.ordinal == u32::MAX - ability.ordinal)
        .unwrap();
    assert!(!companion.intrinsic);
    assert!(companion.payment_preparation_program.is_some());
    assert!(matches!(
        companion
            .spec
            .trigger
            .as_ref()
            .and_then(|t| t.resolution_payment.as_ref())
            .map(|p| &p.cost),
        Some(crate::ResolutionPaymentCostSpec::PerSourceCounter {
            counter: crate::CounterKind::Age,
            cost,
        }) if cost.symbols == [crate::ManaSymbol::Generic(2)]
    ));
    let payment = companion
        .spec
        .trigger
        .as_ref()
        .unwrap()
        .resolution_payment
        .as_ref()
        .unwrap();
    assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn arrival_departure_replacement_refuses_wrong_successor_and_duration() {
    use super::super::bindings::Extent;
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"CreateReplacement", "args":{
            "event":{"Object":{"event":"LeavesBattlefield","objects":{"kind":"SameObject","args":{"kind":"Result","args":{"result":7,"index":0,"phase":"After"}}}}},
            "duration":{"WhileOnBattlefield":{"kind":"Result","args":{"result":7,"index":0,"phase":"After"}}},
            "limit":"UntilExpired", "body":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"ModifyEvent","args":{"change":{"SetDestination":"Exile"}}}}}]}
        }
    })).unwrap();
    for variant in 0..2 {
        let mut changed = operation.clone();
        if let ir::Operation::CreateReplacement {
            event, duration, ..
        } = &mut changed
        {
            if variant == 0 {
                *duration = ir::Duration::Indefinite;
            }
            if variant == 1 {
                *event = serde_json::from_value(serde_json::json!({"Object":{"event":"LeavesBattlefield","objects":{"kind":"SameObject","args":{"kind":"Result","args":{"result":8,"index":0,"phase":"After"}}}}})).unwrap();
            }
        }
        let mut scope = Scope {
            resolution: Resolution::Activated,
            extent: Extent::Step,
            final_step: true,
            whole_step: true,
            ..Scope::default()
        };
        let part = super::super::group::part(
            super::super::frame::NodeAbility::Prototype,
            super::super::group::PartRole::Internal,
        );
        scope.arrival_grant = Some((7, Box::new(part)));
        if let ir::Operation::CreateReplacement {
            event,
            limit,
            duration,
            body,
        } = &changed
        {
            assert!(
                super::super::replacement::create(
                    &mut Lowering::default(),
                    &mut scope,
                    &changed,
                    event,
                    limit,
                    duration,
                    body
                )
                .is_err()
            );
        } else {
            panic!("replacement operation");
        }
    }
}

#[test]
fn tenth_district_hero_source_upgrade_and_static_grant() {
    use crate::oracle_node::CompilePath;
    use vizier_content_magic::{StaticOperation, decode_static_operation};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"0953772c-9374-4616-9c04-5838aaf626c9",
        "name":"Tenth District Hero", "layout":"normal", "mana_cost":"{1}{W}",
        "type_line":"Creature — Human", "power":"2", "toughness":"3",
        "keywords":["Collect evidence"],
        "oracle_text":"{1}{W}, Collect evidence 2: This creature becomes a Human Detective with base power and toughness 4/4 and gains vigilance.\n{2}{W}, Collect evidence 4: If this creature is a Detective, it becomes a legendary creature named Mileva, the Stalwart, it has base power and toughness 5/5, and it gains \"Other creatures you control have indestructible.\""
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{result:?}; {:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let first = card
        .abilities
        .iter()
        .find(|a| a.intrinsic && a.ordinal == 0)
        .unwrap();
    let second = card
        .abilities
        .iter()
        .find(|a| a.intrinsic && a.ordinal == 1)
        .unwrap();
    for (ability, amount) in [(first, 2), (second, 4)] {
        assert_eq!(
            ability.spec.additional_costs,
            [crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::CollectEvidence(
                    vizier_content_magic::EvidenceRequirement::Fixed(amount)
                )
            )]
        );
    }
    assert!(first.continuous_programs.iter().any(|p| matches!(
        decode_static_operation(p),
        Ok(StaticOperation::GrantCapturedKeyword { .. })
    )));
    assert!(
        second
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstSubtype { value, .. } if value == "Detective"))
    );
    assert!(second.program.operations.iter().any(|op| matches!(op, Operation::ForEach { maximum: 1, operations, .. } if operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::CreateContinuousEffect, .. })))));
    assert!(second.continuous_programs.iter().any(|p| matches!(
        decode_static_operation(p),
        Ok(StaticOperation::SetCardName(_))
    )));
    let ordinal = second
        .continuous_programs
        .iter()
        .find_map(|p| {
            if let Ok(StaticOperation::GrantAbility {
                ordinal,
                only_if_no_rampage: false,
                independent: false,
            }) = decode_static_operation(p)
            {
                Some(ordinal)
            } else {
                None
            }
        })
        .expect("granted companion");
    let companion = card
        .abilities
        .iter()
        .find(|a| !a.intrinsic && a.ordinal == ordinal)
        .unwrap();
    assert!(matches!(
        decode_static_operation(&companion.program),
        Ok(StaticOperation::ModifyPowerToughness {
            power: 0,
            toughness: 0,
            keyword: Some(crate::GrantedKeyword::Indestructible)
        })
    ));
    crate::compile_catalog(
        &rules,
        vec![card.clone()],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let companion = catalog
        .abilities
        .iter()
        .find(|a| a.ordinal == ordinal)
        .unwrap();
    let selector = &companion.static_contributions[0].selector;
    assert_eq!(
        selector.object_relation,
        crate::StaticObjectRelation::OtherThanSource
    );
    assert_eq!(
        selector.controller,
        crate::StaticControllerScope::SourceController
    );
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn source_subtype_upgrade_takes_no_else_or_other_subject() {
    use super::super::bindings::SourceBinding;
    let condition: ir::Condition = serde_json::from_value(serde_json::json!({"kind":"ObjectMatches","args":{"object":{"kind":"Source"},"filter":{"kind":"Subtype","args":"Detective"}}})).unwrap();
    let then: ir::Program = serde_json::from_value(serde_json::json!({"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"CreateContinuousEffect","args":{"source":{"kind":"Source"},"affected":{"Objects":{"kind":"One","args":{"kind":"Source"}}},"changes":[{"kind":"GrantKeyword","args":{"kind":"Vigilance"}}],"duration":"Indefinite","evaluation":"Snapshot"}}}}]})).unwrap();
    let empty: ir::Program =
        serde_json::from_value(serde_json::json!({"instructions":[]})).unwrap();
    let mut other_subject = then.clone();
    if let [
        ir::Instruction::Effect {
            operation: ir::Operation::CreateContinuousEffect { affected, .. },
            ..
        },
    ] = other_subject.instructions.as_mut_slice()
    {
        *affected = ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Affected));
    } else {
        panic!("continuous effect");
    }
    let lower = |branch: &ir::Program, otherwise: &ir::Program| {
        let mut scope = Scope {
            resolution: Resolution::Activated,
            final_step: true,
            ..Scope::default()
        };
        scope.bindings.source = SourceBinding::Available;
        scope.emitter.begin_body();
        super::super::flow::lower_if(
            &mut Lowering::default(),
            &mut scope,
            &condition,
            branch,
            otherwise,
        )
        .map(|()| scope.emitter.finish(vizier_rules::ProgramKind::Resolution))
    };
    assert!(lower(&other_subject, &empty).is_err());

    // With an "otherwise" instruction the subtype cannot select the source,
    // so the condition is an ordinary branch with one grant on each side.
    let grants = |operations: &[Operation]| {
        operations
            .iter()
            .filter(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::CreateContinuousEffect,
                        ..
                    }
                )
            })
            .count()
    };
    let program = lower(&then, &then).unwrap();
    assert!(
        program.operations.iter().any(|operation| matches!(
            operation,
            Operation::If {
                then_operations,
                else_operations,
                ..
            } if grants(then_operations) == 1 && grants(else_operations) == 1
        )),
        "{program:?}"
    );
}
