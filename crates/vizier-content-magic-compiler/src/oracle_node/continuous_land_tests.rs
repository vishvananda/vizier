use super::*;
use crate::oracle_node::CompilePath;
use oracle_ir_grammar::model::mtg_types::LandType;

#[test]
fn counter_marked_land_activation_has_typed_operands() {
    let source = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000cb75", "name":"Mire Activation Witness",
        "layout":"normal", "mana_cost":"{4}", "type_line":"Artifact",
        "oracle_text":"{2}, {T}: Put a mire counter on target non-Swamp land. That land is a Swamp for as long as it has a mire counter on it. Activate only during your upkeep."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(
        ability.spec.activation.as_ref().unwrap().timing,
        crate::ActivationTiming::during_step(crate::TriggerStep::Upkeep, true)
    );
    assert!(matches!(ability.program.operations.as_slice(), [
        Operation::ValidateTarget { target, target_spec: 1 },
        Operation::ConstInt { out: counter, value: counter_value },
        Operation::ConstInt { out: land, value: land_value },
        Operation::ApplyAction { kind: ActionKind::MarkLandWithCounteredBasicLandType, inputs, .. },
        Operation::Return,
    ] if *counter_value == crate::CounterKind::Mire.runtime_tag()
        && *land_value == i64::from(crate::BasicLandType::Swamp.runtime_bit())
        && inputs.as_slice() == [*target, *counter, *land]));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn counter_marked_land_rejects_different_placement() {
    let mut emitter = super::super::emit::Emitter::default();
    let target = emitter.target(ValueType::Target);
    emitter.require(vizier_rules::Capability::TargetValidation);
    emitter.push(Operation::ValidateTarget {
        target,
        target_spec: 1,
    });
    emitter.begin_body();
    let amount = emitter.constant(2);
    let counter = emitter.constant(crate::CounterKind::Mire.runtime_tag());
    emitter.push(Operation::ProposeEvent {
        kind: vizier_rules::ProposalKind::CounterChange,
        inputs: vec![target, counter, amount],
    });
    assert!(!emitter.countered_land_type(
        target,
        crate::CounterKind::Mire,
        crate::BasicLandType::Swamp
    ));
    let mut emitter = super::super::emit::Emitter::default();
    let target = emitter.target(ValueType::Target);
    emitter.require(vizier_rules::Capability::TargetValidation);
    emitter.push(Operation::ValidateTarget {
        target,
        target_spec: 1,
    });
    emitter.begin_body();
    let amount = emitter.constant(1);
    let counter = emitter.constant(crate::CounterKind::Mire.runtime_tag());
    emitter.push(Operation::ProposeEvent {
        kind: vizier_rules::ProposalKind::CounterChange,
        inputs: vec![target, counter, amount],
    });
    assert!(!emitter.countered_land_type(
        target,
        crate::CounterKind::Charge,
        crate::BasicLandType::Swamp
    ));
}

#[test]
fn land_replacement_captures_type_duration_and_activation_cost() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (text, land, duration, untap, sacrifice) in [
        (
            "{T}, Sacrifice a green creature: Target land becomes a Forest. (This effect lasts indefinitely.)",
            crate::BasicLandType::Forest,
            DurationKind::Permanent,
            false,
            true,
        ),
        (
            "{T}: Target land becomes a Swamp until its controller's next untap step.",
            crate::BasicLandType::Swamp,
            DurationKind::UntilNextStep {
                player: vizier_rules::DurationPlayer::EffectController,
                step: vizier_rules::DurationStep::Upkeep,
            },
            true,
            false,
        ),
    ] {
        let source = serde_json::from_value(serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000cb71",
            "name": "Land Change Witness", "layout": "normal", "mana_cost": "{1}",
            "type_line": "Creature — Human", "power": "1", "toughness": "1", "oracle_text": text
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert!(ability.spec.activation.as_ref().unwrap().taps_source);
        if sacrifice {
            assert!(matches!(ability.spec.additional_costs.as_slice(),
                [crate::AdditionalCostSpec::Sacrifice(crate::TargetSpecPredicate::PermanentTypeColors { card_types, colors })]
                if card_types == &[crate::PermanentType::Creature] && colors == &[crate::ManaColor::Green]));
        } else {
            assert!(ability.spec.additional_costs.is_empty());
        }
        assert_eq!(
            vizier_content_magic::decode_static_operation(&ability.continuous_programs[0]).unwrap(),
            vizier_content_magic::StaticOperation::SetCapturedBasicLandType {
                target_capture: 0,
                land_type_capture: 1,
                until_controller_untap: untap
            }
        );
        assert!(ability.program.operations.iter().any(|op| matches!(op, Operation::ConstInt { value, .. } if *value == i64::from(land.runtime_bit()))));
        assert!(
            ability.program.operations.iter().any(
                |op| matches!(op, Operation::ConstDuration { value, .. } if *value == duration)
            )
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        assert!(
            catalog
                .registries
                .subtypes
                .id_for(land.oracle_name())
                .is_some()
        );
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn controller_untap_requires_the_same_single_target_and_land_replacement() {
    let source = ir::ObjectRef::Source;
    let affected = ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Target {
        slot: ir::TargetSlot(0),
        index: 0,
    }));
    let evaluation = ir::EffectEvaluation::Snapshot;
    let changes = vec![ir::Change::Subtypes(ir::SubtypeEdit::Replace(
        ir::SubtypeReplacement::Land(vec![LandType::Swamp]),
    ))];
    for duration in [
        ir::Duration::UntilNextUntapStep(ir::PlayerRef::AbilityController),
        ir::Duration::UntilNextUntapStep(ir::PlayerRef::ControllerOf(Box::new(
            ir::ObjectRef::Source,
        ))),
    ] {
        let effect = Effect {
            source: &source,
            affected: &affected,
            changes: &changes,
            duration: &duration,
            evaluation: &evaluation,
        };
        assert!(
            contribution_duration(&mut Lowering::default(), &effect, Resolution::Activated)
                .is_err()
        );
    }
    let invalid = ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Land(vec![
        LandType::Swamp,
        LandType::Forest,
    ]));
    let changes = [ir::Change::Subtypes(invalid)];
    assert!(
        lower_changes(
            &mut Lowering::default(),
            &mut Scope::default(),
            &changes,
            None,
            false
        )
        .is_err()
    );
}

#[test]
fn multiple_registered_creature_subtypes_preserve_the_first() {
    let changes: Vec<ir::Change> = serde_json::from_value(serde_json::json!([
        {"kind":"Subtypes", "args":{"Add":["Plant", "Boar"]}},
        {"kind":"AddCardType", "args":"Creature"}
    ]))
    .unwrap();
    let changes = lower_changes(
        &mut Lowering::default(),
        &mut Scope::default(),
        &changes,
        None,
        false,
    )
    .unwrap();
    let group = multiple::build(&changes);
    let decoded: Vec<_> = group
        .programs
        .iter()
        .map(|p| vizier_content_magic::decode_static_operation(p).unwrap())
        .collect();
    assert_eq!(
        decoded,
        vec![
            vizier_content_magic::StaticOperation::ChangeCapturedCardTypes {
                target_capture: 0,
                card_types: [Some(crate::PermanentType::Creature), None, None, None],
                subtype: Some("Plant"),
                type_change: crate::CardTypeChangeMode::RetainExisting,
            },
            vizier_content_magic::StaticOperation::ChangeCapturedCardTypes {
                target_capture: 0,
                card_types: [None, None, None, None],
                subtype: Some("Boar"),
                type_change: crate::CardTypeChangeMode::RetainExisting,
            },
        ]
    );
}

#[test]
fn creature_subtype_replacement_preserves_card_types_and_each_name() {
    let changes: Vec<ir::Change> = serde_json::from_value(serde_json::json!([
        {"kind":"Subtypes", "args":{"Replace":{"Creature":["Human", "Detective"]}}}
    ]))
    .unwrap();
    let changes = lower_changes(
        &mut Lowering::default(),
        &mut Scope::default(),
        &changes,
        None,
        false,
    )
    .unwrap();
    let group = multiple::build(&changes);
    let decoded: Vec<_> = group
        .programs
        .iter()
        .map(|program| vizier_content_magic::decode_static_operation(program).unwrap())
        .collect();
    assert_eq!(
        decoded,
        vec![
            vizier_content_magic::StaticOperation::ChangeCapturedCardTypes {
                target_capture: 0,
                card_types: [None, None, None, None],
                subtype: Some("Human"),
                type_change: crate::CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
            },
            vizier_content_magic::StaticOperation::ChangeCapturedCardTypes {
                target_capture: 0,
                card_types: [None, None, None, None],
                subtype: Some("Detective"),
                type_change: crate::CardTypeChangeMode::RetainExisting,
            },
        ]
    );
    // A replacement with no type leaves no creature type (rule 205.1a).
    let none: Vec<ir::Change> = serde_json::from_value(serde_json::json!([
        {"kind":"Subtypes", "args":{"Replace":{"Creature":[]}}}
    ]))
    .unwrap();
    let changes = lower_changes(
        &mut Lowering::default(),
        &mut Scope::default(),
        &none,
        None,
        false,
    )
    .unwrap();
    let decoded: Vec<_> = multiple::build(&changes)
        .programs
        .iter()
        .map(|program| vizier_content_magic::decode_static_operation(program).unwrap())
        .collect();
    assert!(
        matches!(
            decoded.as_slice(),
            [
                vizier_content_magic::StaticOperation::ChangeCapturedCardTypes {
                    card_types: [None, None, None, None],
                    subtype: None,
                    type_change: crate::CardTypeChangeMode::ClearCreatureSubtypes,
                    ..
                }
            ]
        ),
        "{decoded:?}"
    );
}

#[test]
fn activated_creature_subtype_replacement_compiles_to_contributions() {
    let source = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000cb72", "name":"Subtype Witness",
        "layout":"normal", "mana_cost":"{1}{W}", "type_line":"Creature — Human",
        "power":"2", "toughness":"3",
        "oracle_text":"{1}{W}: This creature becomes a Human Detective with base power and toughness 4/4 and gains vigilance."
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let decoded: Vec<_> = card.abilities[0]
        .continuous_programs
        .iter()
        .map(|program| vizier_content_magic::decode_static_operation(program).unwrap())
        .collect();
    assert!(decoded.iter().any(|op| matches!(
        op,
        vizier_content_magic::StaticOperation::ChangeCapturedCardTypes {
            subtype: Some("Human"),
            type_change: crate::CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
            ..
        }
    )));
    assert!(decoded.iter().any(|op| matches!(
        op,
        vizier_content_magic::StaticOperation::ChangeCapturedCardTypes {
            subtype: Some("Detective"),
            type_change: crate::CardTypeChangeMode::RetainExisting,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    assert!(catalog.registries.subtypes.id_for("Detective").is_some());
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn land_replacement_requires_distinct_departure_and_presence_operands() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (duration, requires_presence) in [
        ("until this creature leaves the battlefield", false),
        (
            "for as long as this creature remains on the battlefield",
            true,
        ),
    ] {
        let source = super::super::tests::probe_source(
            "Creature — Human",
            &format!("{{T}}: Target land becomes a Forest {duration}."),
        );
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let program = &result.unwrap().abilities[0].program;
        assert_eq!(
            program.operations.iter().any(|op| matches!(
                op,
                Operation::Query {
                    kind: vizier_rules::QueryKind::ObjectInRegion,
                    ..
                }
            )),
            requires_presence
        );
        rules.verify(program).unwrap();
    }
}

#[test]
fn land_replacement_deadline_survives_departure_before_resolution() {
    use crate::oracle_node::frame::{self, NodeAbility};
    let mut input:serde_json::Value=serde_json::from_str(r#"{"kind":"Activated","args":{"origin":"Ordinary","cost":{"parts":["TapSymbol"]},"limits":{"once":false,"once_each_turn":false,"sorcery":false,"condition":null,"activators":null,"keyword":null,"modifiers":[]},"announcement":{"targets":[{"slot":0,"kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},"count":{"Exactly":{"kind":"Constant","args":1}},"filter":{"kind":"CardType","args":"Land"},"players":null,"distribute":null,"constraints":[],"chooser":null}],"modes":null},"body":{"instructions":[{"kind":"Effect","args":{"result":4294967295,"operation":{"kind":"CreateContinuousEffect","args":{"source":{"kind":"Source"},"affected":{"Objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},"changes":[{"kind":"Subtypes","args":{"Replace":{"Land":["Forest"]}}}],"duration":{"UntilEvent":{"Object":{"event":"LeavesBattlefield","objects":{"kind":"SameObject","args":{"kind":"Source"}}}}},"evaluation":"Snapshot"}}}}]}}}"#).unwrap();
    let check = |input: serde_json::Value| {
        let ability: ir::Ability = serde_json::from_value(input).unwrap();
        frame::lower_ability(&mut Lowering::default(), &ability)
    };
    let NodeAbility::Activated(activation) = check(input.clone()).unwrap() else {
        panic!("activation")
    };
    let program = activation.body.program;
    let rules = crate::default_ruleset().unwrap();
    rules.verify(&program).unwrap();
    assert!(
        matches!(program.parameters.as_slice(),[target,definition] if target.value_type==ValueType::Target && definition.value_type==ValueType::Ability)
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: DurationKind::WhileSource,
            ..
        }
    )));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            ..
        }
    )));
    let event = &mut input["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["duration"]
        ["UntilEvent"]["Object"];
    event["objects"] = serde_json::json!({"kind":"Any"});
    assert!(check(input).is_err());
}

#[test]
fn recurring_marked_land_cleanup_compiles_with_typed_counter_and_departure() {
    let source = serde_json::from_value(serde_json::json!({
        "oracle_id":"1edee40f-d153-4d67-aee7-ef08e11e4a79", "name":"Cyclopean Tomb",
        "layout":"normal", "mana_cost":"{4}", "type_line":"Artifact",
        "oracle_text":"{2}, {T}: Put a mire counter on target non-Swamp land. That land is a Swamp for as long as it has a mire counter on it. Activate only during your upkeep.\nWhen this artifact is put into a graveyard from the battlefield, at the beginning of each of your upkeeps for the rest of the game, remove all mire counters from a land that a mire counter was put onto with this artifact but that a mire counter has not been removed from with this artifact."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let cleanup = &card.abilities[1];
    let trigger = cleanup.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
    assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    assert!(matches!(cleanup.program.operations.as_slice(), [
        Operation::ConstInt { out, value },
        Operation::ApplyAction { kind: ActionKind::CreateMarkedLandCounterCleanup, inputs, continuation_slot: None, item_bound: 1 },
        Operation::Return,
    ] if *value == crate::CounterKind::Mire.runtime_tag() && inputs.as_slice() == [*out]));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn marked_land_cleanup_rejects_mismatched_history_and_selection() {
    let value = serde_json::json!({"kind":"RemoveCounters","args":{"removals":[{
        "amount":"All", "kind":{"Named":"MireCounter"}, "player":{"kind":"AbilityController"},
        "recipients":{"kind":"Objects","args":{"kind":"Zone","args":{
            "kind":"Permanent","scope":{"Shared":"Battlefield"},
            "filter":{"kind":"AllOf","args":[
                {"kind":"CardType","args":"Land"},
                {"kind":"Not","args":{"kind":"History","args":{"event":{"CountersRemovedWith":{"kind":{"Named":"MireCounter"},"with":{"kind":"Source"}}},"window":"ThisGame"}}},
                {"kind":"History","args":{"event":{"CountersPutWith":{"kind":{"Named":"MireCounter"},"with":{"kind":"Source"}}},"window":"ThisGame"}}
            ]}}}},
        "selection":{"count":{"Exactly":{"kind":"Constant","args":1}},"player":{"kind":"AbilityController"}}
    }]}});
    let op: ir::Operation = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(
        super::super::operation::marked_land_removal(&op),
        Some(crate::CounterKind::Mire)
    );
    let mut changed = value.clone();
    changed["args"]["removals"][0]["kind"] = serde_json::json!({"Named":"ChargeCounter"});
    let op: ir::Operation = serde_json::from_value(changed).unwrap();
    assert_eq!(super::super::operation::marked_land_removal(&op), None);
    let mut changed = value;
    changed["args"]["removals"][0]["selection"]["count"]["Exactly"]["args"] = serde_json::json!(2);
    let op: ir::Operation = serde_json::from_value(changed).unwrap();
    assert_eq!(super::super::operation::marked_land_removal(&op), None);
    assert!(!super::super::event_subject::controller_upkeep(
        &ir::EventSpec::Turn {
            players: ir::PlayerSet::All,
            point: ir::TurnPoint::UpkeepBegins,
        }
    ));
}
