use super::*;

fn target_combat_history_schedule() -> ir::Operation {
    let pair = |event: &str| {
        serde_json::json!({"kind":"Condition","args":{
            "kind":"Compare","args":{
                "left":{"kind":"EventHistory","args":{
                    "event":{"Pair":{"event":event,
                        "objects":{"kind":"SameObject","args":{"kind":"Candidate"}},
                        "others":{"kind":"SameObject","args":{"kind":"Target","args":{"slot":0,"index":0}}}}},
                    "measure":"Occurrences","window":"ThisTurn"}},
                "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}
            }
        }})
    };
    serde_json::from_value(serde_json::json!({"kind":"CreateDelayedTrigger","args":{
        "event":{"Turn":{"players":{"kind":"All"},"point":"CombatEnds"}},
        "start":"Immediately","expires":"EndOfTurn","intervening_if":null,
        "body":{"instructions":[{"kind":"Effect","args":{"result":0,"operation":{
            "kind":"Destroy","args":{"regeneration":true,"objects":{"kind":"Zone","args":{
                "kind":"Permanent","scope":{"Shared":"Battlefield"},"filter":{"kind":"AllOf","args":[
                    {"kind":"CardType","args":"Creature"},
                    {"kind":"AnyOf","args":[pair("Blocks"),pair("BecomesBlockedBy")]}
                ]}
            }}}
        }}}]}
    }})).unwrap()
}

#[test]
fn captured_combat_history_operands_and_refusals() {
    let operation = target_combat_history_schedule();
    let lower = |operation: &ir::Operation| {
        let ir::Operation::CreateDelayedTrigger { body, .. } = operation else {
            panic!("schedule")
        };
        let mut scope = target_scope();
        scope.resolution = Resolution::Spell;
        scope.bindings.first_target_type = Some(crate::PermanentType::Creature);
        super::lower(&mut Lowering::default(), &mut scope, operation, body).map(|()| scope)
    };
    assert!(lower(&operation).is_ok());
    let original = serde_json::to_value(&operation).unwrap();
    let mut reversed = original.clone();
    reversed
        .pointer_mut(
            "/args/body/instructions/0/args/operation/args/objects/args/filter/args/1/args",
        )
        .unwrap()
        .as_array_mut()
        .unwrap()
        .swap(0, 1);
    assert!(lower(&serde_json::from_value(reversed).unwrap()).is_ok());
    for (path, value) in [
        (
            "/args/body/instructions/0/args/operation/args/objects/args/filter/args/1/args/0/args/args/left/args/window",
            serde_json::json!("ThisCombat"),
        ),
        (
            "/args/body/instructions/0/args/operation/args/objects/args/filter/args/1/args/0/args/args/left/args/event/Pair/event",
            serde_json::json!("BecomesBlockedBy"),
        ),
        (
            "/args/body/instructions/0/args/operation/args/objects/args/filter/args/1/args/0/args/args/left/args/event/Pair/others/args/args/slot",
            serde_json::json!(1),
        ),
        (
            "/args/body/instructions/0/args/operation/args/objects/args/filter/args/1/args/0/args/args/left/args/event/Pair/objects/args/kind",
            serde_json::json!("Source"),
        ),
        (
            "/args/body/instructions/0/args/operation/args/regeneration",
            serde_json::json!(false),
        ),
    ] {
        let mut changed = original.clone();
        *changed.pointer_mut(path).expect(path) = value;
        assert!(
            lower(&serde_json::from_value(changed).unwrap()).is_err(),
            "{path}"
        );
    }
    // Without an end the trigger waits for the next end of combat of any turn
    // (rule 603.7b).
    let boundary = |operation: &ir::Operation| {
        let scope = lower(operation).unwrap();
        scope
            .emitter
            .finish(ProgramKind::Resolution)
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::ConstScheduleBoundary { value, .. } = op {
                    Some(*value)
                } else {
                    None
                }
            })
            .expect("a boundary")
    };
    let mut lasting = original;
    lasting["args"]["expires"] = serde_json::Value::Null;
    assert_ne!(
        boundary(&operation),
        boundary(&serde_json::from_value(lasting).unwrap())
    );
}

#[test]
fn venomous_breath_node_compiles_and_links_schedule() {
    use super::super::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Instant",
        "Choose target creature. At this turn's next end of combat, destroy all creatures that blocked or were blocked by it this turn.",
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
    let registration = &card.abilities[0].program;
    assert!(registration.operations.iter().any(|op| matches!(op, Operation::ConstScheduleBoundary { value, .. } if *value == ScheduleBoundaryKind::any(ScheduleStep::ThisTurnEndOfCombat))));
    assert!(
        registration
            .captures
            .iter()
            .any(|capture| capture.kind == vizier_rules::CaptureKind::LockedTarget)
    );
    let payload = &card.abilities[1].program;
    assert!(matches!(payload.operations.as_slice(), [
        Operation::ConstInt { out: relation, value },
        Operation::Select { out: objects, selector: vizier_rules::SelectorKind::RelatedObjectsOfObject, inputs, .. },
        Operation::ConstBool { out: regeneration, value: true },
        Operation::ApplyAction { kind: ActionKind::DestroyObjects, inputs: destroy, .. },
        Operation::Return,
    ] if *value == crate::ObjectRelationKind::CombatOpponentThisTurn.runtime_tag()
        && inputs.as_slice() == [payload.parameters[0], *relation]
        && destroy.as_slice() == [*objects, *regeneration]));
    assert_eq!(
        card.abilities[0].link.as_ref().unwrap().group,
        card.abilities[1].link.as_ref().unwrap().group
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

fn target_scope() -> Scope {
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

fn attack_schedule() -> ir::Operation {
    serde_json::from_value(serde_json::json!({
        "kind":"CreateDelayedTrigger", "args":{
            "event":{"Turn":{"players":{"kind":"All"},"point":"EndStepBegins"}},
            "start":"Immediately", "expires":null, "intervening_if":null,
            "body":{"instructions":[{"kind":"If","args":{
                "condition":{"kind":"ObjectMatches","args":{
                    "object":{"kind":"Target","args":{"slot":0,"index":0}},
                    "filter":{"kind":"Condition","args":{"kind":"Compare","args":{
                        "left":{"kind":"EventHistory","args":{
                            "event":{"Object":{"event":"Attacks","objects":{"kind":"SameObject","args":{"kind":"Candidate"}}}},
                            "measure":"Occurrences","window":"ThisTurn"}},
                        "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}
                    }}}
                }},
                "then":{"instructions":[{"kind":"Effect","args":{"result":0,"operation":{"kind":"Destroy","args":{
                    "objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}},"regeneration":true
                }}}}]},"otherwise":{"instructions":[]}
            }}]}
        }
    })).unwrap()
}

fn lower_schedule(operation: &ir::Operation) -> Lowered<Scope> {
    let ir::Operation::CreateDelayedTrigger { body, .. } = operation else {
        panic!("delayed trigger")
    };
    let mut scope = target_scope();
    lower(&mut Lowering::default(), &mut scope, operation, body)?;
    Ok(scope)
}

#[test]
fn captured_attack_condition_and_refusals() {
    let operation = attack_schedule();
    let mut scope = lower_schedule(&operation).unwrap();
    let child = scope.scheduled.take().unwrap();
    let super::super::NodeAbility::Triggered(child) = child.ability else {
        panic!("scheduled trigger")
    };
    assert_eq!(
        child.body.program,
        crate::compiler_schedule::linked_destroy_program(
            Some(&crate::EffectCondition::ObjectAttackedThisTurn),
            true
        )
    );
    let producer = scope.emitter.finish(ProgramKind::Resolution);
    assert!(
        producer
            .captures
            .iter()
            .any(|capture| capture.kind == vizier_rules::CaptureKind::LockedTarget)
    );
    assert!(
        producer
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstScheduleBoundary {
        value, ..
    } if *value == ScheduleBoundaryKind::any(ScheduleStep::End)))
    );

    let mut changed = serde_json::to_value(&operation).unwrap();
    changed["args"]["body"]["instructions"][0]["args"]["condition"]["args"]["filter"]["args"]["args"]
        ["test"]["args"]["value"]["args"] = serde_json::json!(2);
    assert!(lower_schedule(&serde_json::from_value(changed).unwrap()).is_err());
    let mut changed = serde_json::to_value(&operation).unwrap();
    changed["args"]["expires"] = serde_json::json!("EndOfTurn");
    assert!(lower_schedule(&serde_json::from_value(changed).unwrap()).is_err());
    let mut changed = serde_json::to_value(&operation).unwrap();
    changed["args"]["body"]["instructions"][0]["args"]["then"]["instructions"][0]["args"]["operation"]
        ["args"]["regeneration"] = serde_json::json!(false);
    assert!(lower_schedule(&serde_json::from_value(changed).unwrap()).is_err());
}

#[test]
fn captured_ability_controller_sacrifice_compiles_with_linked_metadata() {
    use super::super::{CompilePath, tests::probe_source};
    use vizier_rules::ObjectPredicate as P;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Creature",
        "{U}{U}: Target creature you control gains flying until end of turn. Sacrifice it at the beginning of the next end step.",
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
        card.abilities[1].program,
        crate::compiler_schedule::linked_controlled_sacrifice_program()
    );
    assert_eq!(
        card.abilities[0].link.as_ref().unwrap().group,
        card.abilities[1].link.as_ref().unwrap().group
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert_eq!(
        card.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: P::All(vec![
                P::CardTypes(crate::PermanentType::Creature.runtime_bit()),
                P::ControlledBy(0),
            ]),
            inputs: vec![crate::TargetSpecPredicateInput::Controller],
        }
    );
}

#[test]
fn target_capture_reuse_refuses_other_values_and_other_objects() {
    use vizier_rules::{CaptureKind, CaptureSpec, Register};
    let mut emitter = super::super::emit::Emitter::default();
    let target = emitter.parameter(ValueType::Target);
    let other = Register::new(target.index + 1, ValueType::Target);
    let spec = CaptureSpec {
        tag: 0,
        kind: CaptureKind::LockedTarget,
        value_type: ValueType::Target,
    };
    emitter.capture(spec);
    emitter.push(Operation::Capture {
        capture_tag: 0,
        value: target,
    });
    assert!(emitter.only_locked_target_capture(0, target));
    assert!(!emitter.only_locked_target_capture(0, other));
    emitter.capture(CaptureSpec {
        tag: 1,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    });
    assert!(!emitter.only_locked_target_capture(0, target));
}

#[test]
fn captured_attack_condition_compiles_through_normal_path() {
    use super::super::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Instant",
        "Target creature gains flying until end of turn. At the beginning of the next end step, destroy that creature if it attacked this turn.",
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
        card.abilities[1].program,
        crate::compiler_schedule::linked_destroy_program(
            Some(&crate::EffectCondition::ObjectAttackedThisTurn),
            true
        )
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn captured_pump_schedules_compile_with_linked_metadata() {
    use super::super::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (kind, text, attack) in [
        (
            "Artifact",
            "{3}, {T}: Target creature you control gets +3/+3 until end of turn. Its controller sacrifices it at the beginning of the next end step.",
            false,
        ),
        (
            "Instant",
            "Cast this spell only before the combat damage step.\nTarget creature gains trample and gets +X/+0 until end of turn, where X is its power. At the beginning of the next end step, destroy that creature if it attacked this turn.",
            true,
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
        let linked_abilities = card
            .abilities
            .iter()
            .filter(|ability| ability.mechanic_id != "casting.condition")
            .collect::<Vec<_>>();
        let [primary, child] = linked_abilities.as_slice() else {
            panic!("linked abilities")
        };
        assert_eq!(
            primary.link.as_ref().unwrap().group,
            child.link.as_ref().unwrap().group
        );
        assert_eq!(
            child.link.as_ref().unwrap().role,
            crate::AbilityLinkRole::Pair
        );
        assert_eq!(
            primary
                .program
                .captures
                .iter()
                .filter(|c| c.kind == vizier_rules::CaptureKind::LockedTarget)
                .count(),
            1
        );
        if attack {
            assert_eq!(
                vizier_content_magic::scheduled_target_power_boundary(&primary.program),
                Some(ScheduleBoundaryKind::any(ScheduleStep::End))
            );
            assert_eq!(
                child.program,
                crate::compiler_schedule::linked_destroy_program(
                    Some(&crate::EffectCondition::ObjectAttackedThisTurn),
                    true
                )
            );
            assert!(primary.continuous_programs.iter().any(|p| matches!(
                crate::decode_static_operation(p),
                Ok(crate::StaticOperation::ModifyCapturedPowerToughness {
                    target_capture: 0,
                    power_capture: 1,
                    toughness_capture: 2
                })
            )));
        } else {
            assert_eq!(primary.program.captures.len(), 1);
            assert!(primary.continuous_programs.iter().any(|p| matches!(
                crate::decode_static_operation(p),
                Ok(crate::StaticOperation::ModifyConstantPowerToughness {
                    target_capture: 0,
                    power: 3,
                    toughness: 3
                })
            )));
            assert!(child.program.operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::SacrificeObject, inputs, .. } if inputs == &child.program.parameters)));
            assert_ne!(
                child.program,
                crate::compiler_schedule::linked_controlled_sacrifice_program()
            );
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn captured_pump_refuses_unrecognized_power_capture() {
    let mut emitter = super::super::emit::Emitter::default();
    let target = emitter.target(ValueType::Target);
    emitter.push(Operation::ValidateTarget {
        target,
        target_spec: 1,
    });
    emitter.begin_body();
    let mut scope = Scope {
        resolution: Resolution::Spell,
        final_step: true,
        emitter,
        ..Scope::default()
    };
    scope.bindings.bind_target(0, 0, target, true);
    let ability = scope.ability();
    let emitter = &mut scope.emitter;
    let value = emitter.constant(7);
    let zero = emitter.constant(0);
    for (tag, kind, value_type, value) in [
        (
            0,
            vizier_rules::CaptureKind::LockedTarget,
            ValueType::Target,
            target,
        ),
        (
            1,
            vizier_rules::CaptureKind::ChosenValue,
            ValueType::Int,
            value,
        ),
        (
            2,
            vizier_rules::CaptureKind::ChosenValue,
            ValueType::Int,
            zero,
        ),
    ] {
        emitter.capture(vizier_rules::CaptureSpec {
            tag,
            kind,
            value_type,
        });
        emitter.push(Operation::Capture {
            capture_tag: tag,
            value,
        });
    }
    let duration = emitter.register(ValueType::Duration);
    emitter.push(Operation::ConstDuration {
        out: duration,
        value: vizier_rules::DurationKind::UntilEndOfTurn,
    });
    emitter.push(Operation::ApplyAction {
        kind: ActionKind::CreateContinuousEffect,
        inputs: vec![ability, duration],
        continuation_slot: None,
        item_bound: 1,
    });
    let operation = attack_schedule();
    let ir::Operation::CreateDelayedTrigger { body, .. } = &operation else {
        panic!("delay")
    };
    assert!(lower(&mut Lowering::default(), &mut scope, &operation, body).is_err());
}

#[test]
fn mana_schedules_draw_as_a_separate_linked_trigger() {
    use super::super::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (production, amount) in [
        ("one mana of any color", 1),
        ("two mana of any one color", 2),
    ] {
        let text = format!(
            "{{1}}, {{T}}, Sacrifice this artifact: Add {production}. Draw a card at the beginning of the next turn's upkeep."
        );
        let source = probe_source("Artifact", &text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        assert_eq!(card.abilities.len(), 2);
        let primary = &card.abilities[0];
        let activation = primary.spec.activation.as_ref().unwrap();
        assert!(activation.mana_ability && activation.taps_source);
        assert_eq!(
            activation.source_disposition,
            crate::ActivationSourceDisposition::Sacrifice
        );
        assert_eq!(activation.mana_kind_choices.len(), 5);
        assert!(activation.mana_cost.is_some());
        assert_eq!(primary.program.kind, ProgramKind::ActivatedCost);
        assert!(primary.program.operations.iter().any(|op| {
            if let Operation::ApplyAction {
                kind: ActionKind::AddValidatedResource,
                inputs,
                ..
            } = op
                && let [_, _, count, _] = inputs.as_slice()
            {
                return primary.program.operations.iter().any(|op| {
                    matches!(op,
                    Operation::ConstInt { out, value } if out == count && *value == amount)
                });
            }
            false
        }));
        assert!(
            !primary
                .program
                .required_capabilities
                .contains(&vizier_rules::Capability::DrawProposal)
        );
        assert!(primary.program.operations.iter().any(|op| matches!(op,
            Operation::ConstScheduleBoundary { value, .. } if *value == ScheduleBoundaryKind::any(ScheduleStep::Upkeep))));
        assert!(primary.program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                ..
            }
        )));
        assert!(
            card.abilities[1]
                .program
                .required_capabilities
                .contains(&vizier_rules::Capability::DrawProposal)
        );
        assert_eq!(
            primary.link.as_ref().unwrap().group,
            card.abilities[1].link.as_ref().unwrap().group
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn dazzling_beauty_schedules_its_draw_in_the_next_turn() {
    use super::super::{CompilePath, tests::probe_source};

    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Instant",
        "Cast this spell only during the declare blockers step.\nTarget unblocked attacking creature becomes blocked. (This spell works on creatures that can't be blocked.)\nDraw a card at the beginning of the next turn's upkeep.",
    );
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
        .find(|ability| {
            ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::ScheduleProgram,
                        ..
                    }
                )
            })
        })
        .expect("the spell registers its delayed trigger");
    let timing = primary
        .program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::ConstScheduleBoundary { out, value } = op
                && *value == ScheduleBoundaryKind::any(ScheduleStep::Upkeep)
            {
                Some(*out)
            } else {
                None
            }
        })
        .expect("the next-turn upkeep boundary");
    assert!(primary.program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::ScheduleProgram, inputs, .. }
            if inputs.get(1) == Some(&timing))));
    assert!(primary.program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstCombatMembership {
            value: vizier_rules::CombatMembershipKind::BecomeBlocked,
            ..
        }
    )));
    assert!(
        !primary
            .program
            .required_capabilities
            .contains(&vizier_rules::Capability::DrawProposal)
    );
    let delayed = card
        .abilities
        .iter()
        .find(|ability| {
            ability
                .program
                .required_capabilities
                .contains(&vizier_rules::Capability::DrawProposal)
        })
        .expect("the delayed ability draws");
    assert_eq!(
        primary.link.as_ref().unwrap().group,
        delayed.link.as_ref().unwrap().group
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn delayed_draw_refuses_a_different_boundary_or_recipient() {
    fn refused(operation: &ir::Operation) -> bool {
        let ir::Operation::CreateDelayedTrigger { body, .. } = operation else {
            panic!("delayed trigger")
        };
        let mut scope = Scope {
            resolution: Resolution::Activated,
            ..Scope::default()
        };
        lower(&mut Lowering::default(), &mut scope, operation, body).is_err()
    }
    let value = serde_json::json!({
        "kind":"CreateDelayedTrigger", "args":{
            "event":{"Turn":{"players":{"kind":"All"},"point":"UpkeepBegins"}},
            "start":"NextTurn", "expires":null, "intervening_if":null,
            "body":{"instructions":[{"kind":"Effect","args":{
                "result":0,"operation":{"kind":"Draw","args":{
                    "players":{"kind":"One","args":{"kind":"AbilityController"}},
                    "amount":{"kind":"Constant","args":1}
                }}
            }}]}
        }
    });
    let operation: ir::Operation = serde_json::from_value(value.clone()).unwrap();
    assert!(next_upkeep_draw(&operation));
    assert_eq!(
        general::boundary(&operation),
        Some(ScheduleBoundaryKind::any(ScheduleStep::Upkeep))
    );
    // No engine schedule has this expiry, this step or this later turn.
    for changed in [
        ("expires", serde_json::json!("EndOfTurn")),
        (
            "event",
            serde_json::json!({"Turn":{"players":{"kind":"All"},"point":"FirstMainPhaseBegins"}}),
        ),
        (
            "event",
            serde_json::json!({"Turn":{"players":{"kind":"All"},"point":"EndStepBegins"}}),
        ),
    ] {
        let mut input = value.clone();
        input["args"][changed.0] = changed.1;
        let operation: ir::Operation = serde_json::from_value(input).unwrap();
        assert!(!next_upkeep_draw(&operation));
        assert!(refused(&operation));
    }
    // The general lowering takes these; they are not the held draw.
    let mut input = value.clone();
    input["args"]["start"] = serde_json::json!("Immediately");
    let operation: ir::Operation = serde_json::from_value(input).unwrap();
    assert!(!next_upkeep_draw(&operation));
    assert!(!refused(&operation));
    assert_eq!(
        general::boundary(&operation),
        Some(ScheduleBoundaryKind::any(ScheduleStep::Upkeep))
    );
    let mut input = value;
    input["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["players"]["args"]["kind"] =
        serde_json::json!("Active");
    let operation: ir::Operation = serde_json::from_value(input).unwrap();
    assert!(!next_upkeep_draw(&operation));
    assert!(!refused(&operation));
}

#[test]
fn immediate_draw_is_not_admitted_as_a_mana_ability() {
    use super::super::NodeAbility;
    // An ability that moves a library card uses the stack and asks for the
    // color as it resolves. Without the draw it is a mana ability (rule
    // 605.1a).
    for (text, mana) in [
        ("{T}: Add one mana of any color. Draw a card.", false),
        ("{T}: Add one mana of any color.", true),
    ] {
        let rows = super::super::tests::audit("Artifact", text);
        let Some(NodeAbility::Activated(ability)) = &rows[0].lowered else {
            panic!("{text}: {rows:?}")
        };
        assert_eq!(ability.mana_ability, mana, "{text}");
        assert_eq!(ability.body.mana_kinds.is_empty(), !mana, "{text}");
        assert_eq!(
            ability
                .body
                .program
                .required_capabilities
                .contains(&vizier_rules::Capability::DrawProposal),
            !mana,
            "{text}"
        );
    }
}

fn source_release_operation() -> ir::Operation {
    serde_json::from_value(serde_json::json!({
        "kind":"CreateDelayedTrigger", "args":{
            "event":{"AnyOf":[
                {"Object":{"event":"BecomesUntapped","objects":{"kind":"SameObject","args":{"kind":"Source"}}}},
                {"Object":{"event":"LeavesBattlefield","objects":{"kind":"SameObject","args":{"kind":"Source"}}}}
            ]},
            "start":"Immediately", "expires":null, "intervening_if":null,
            "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{
                "kind":"Destroy","args":{"objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}},"regeneration":false}
            }}}]}
        }
    })).unwrap()
}

fn source_release_scope() -> Scope {
    let mut scope = Scope {
        resolution: Resolution::Activated,
        final_step: true,
        bindings: super::super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    let target = scope.emitter.target(ValueType::Target);
    scope.bindings.bind_target(0, 0, target, true);
    let controller = scope.controller();
    scope.emitter.begin_body();
    let player = super::super::objects::as_target(&mut scope, controller);
    scope.emitter.capture(vizier_rules::CaptureSpec {
        tag: 0,
        kind: vizier_rules::CaptureKind::LockedTarget,
        value_type: ValueType::Target,
    });
    scope.emitter.capture(vizier_rules::CaptureSpec {
        tag: 1,
        kind: vizier_rules::CaptureKind::ChosenValue,
        value_type: ValueType::Target,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: 0,
        value: target,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: 1,
        value: player,
    });
    scope
}

#[test]
fn source_release_preserves_target_and_resolving_controller() {
    let operation = source_release_operation();
    let ir::Operation::CreateDelayedTrigger { body, .. } = &operation else {
        panic!("trigger")
    };
    let mut scope = source_release_scope();
    lower(&mut Lowering::default(), &mut scope, &operation, body).unwrap();
    let child = scope.scheduled.take().unwrap();
    let super::super::NodeAbility::Triggered(child) = child.ability else {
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
    assert_eq!(
        child.trigger.spec.additional_events,
        [crate::TriggerEventKind::BecomesUntapped]
    );
    assert_eq!(
        child.body.program,
        crate::compiler_schedule::linked_destroy_program(None, false)
    );
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert_eq!(program.captures.len(), 2);
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::CreateDelayedTriggeredAbility, inputs, .. }
        if inputs.len() == 3 && inputs[1] != program.parameters[0])));
}

#[test]
fn source_release_accepts_either_event_order_and_regeneration_operand() {
    for regeneration in [false, true] {
        let mut value = serde_json::to_value(source_release_operation()).unwrap();
        value["args"]["event"]["AnyOf"]
            .as_array_mut()
            .unwrap()
            .swap(0, 1);
        value["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["regeneration"] =
            serde_json::json!(regeneration);
        let operation: ir::Operation = serde_json::from_value(value).unwrap();
        let ir::Operation::CreateDelayedTrigger { body, .. } = &operation else {
            panic!("trigger")
        };
        let mut scope = source_release_scope();
        lower(&mut Lowering::default(), &mut scope, &operation, body).unwrap();
        let child = scope.scheduled.take().unwrap();
        let super::super::NodeAbility::Triggered(child) = child.ability else {
            panic!("trigger")
        };
        assert_eq!(
            child.body.program,
            crate::compiler_schedule::linked_destroy_program(None, regeneration)
        );
    }
}

#[test]
fn source_release_refuses_other_bindings_and_lifetimes() {
    let original = serde_json::to_value(source_release_operation()).unwrap();
    for (path, value) in [
        ("expires", serde_json::json!("EndOfTurn")),
        ("start", serde_json::json!("NextTurn")),
        (
            "intervening_if",
            serde_json::json!({"kind":"PaymentChosen","args":0}),
        ),
    ] {
        let mut changed = original.clone();
        changed["args"][path] = value;
        let changed: ir::Operation = serde_json::from_value(changed).unwrap();
        let ir::Operation::CreateDelayedTrigger { body, .. } = &changed else {
            panic!("trigger")
        };
        assert!(
            lower(
                &mut Lowering::default(),
                &mut source_release_scope(),
                &changed,
                body
            )
            .is_err()
        );
    }
    let mut changed = original;
    changed["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["objects"]["args"]["args"]
        ["index"] = serde_json::json!(1);
    let changed: ir::Operation = serde_json::from_value(changed).unwrap();
    let ir::Operation::CreateDelayedTrigger { body, .. } = &changed else {
        panic!("trigger")
    };
    assert!(
        lower(
            &mut Lowering::default(),
            &mut source_release_scope(),
            &changed,
            body
        )
        .is_err()
    );
    let mut changed = serde_json::to_value(source_release_operation()).unwrap();
    changed["args"]["event"]["AnyOf"][0]["Object"]["objects"]["args"] =
        serde_json::json!({"kind":"Target","args":{"slot":0,"index":0}});
    let changed: ir::Operation = serde_json::from_value(changed).unwrap();
    let ir::Operation::CreateDelayedTrigger { body, .. } = &changed else {
        panic!("trigger")
    };
    assert!(
        lower(
            &mut Lowering::default(),
            &mut source_release_scope(),
            &changed,
            body
        )
        .is_err()
    );
}

#[test]
fn normal_compilation_uses_source_release_subscription() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"288fdfbb-1236-4732-afd7-e7eaba860007", "name":"Merieke Ri Berit",
        "layout":"normal", "mana_cost":"{W}{U}{B}", "type_line":"Legendary Creature — Human",
        "oracle_text":"Merieke Ri Berit doesn't untap during your untap step.\n{T}: Gain control of target creature for as long as you control Merieke Ri Berit. When Merieke Ri Berit leaves the battlefield or becomes untapped, destroy that creature. It can't be regenerated.",
        "power":"1", "toughness":"1"
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        super::super::CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let producer = card
        .abilities
        .iter()
        .find(|ability| {
            ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::CreateDelayedTriggeredAbility,
                        ..
                    }
                )
            })
        })
        .unwrap();
    assert!(producer.program.operations.iter().any(|op| matches!(op,
        Operation::ConstDuration { value: vizier_rules::DurationKind::WhileConditions(conditions), .. }
        if conditions.iter().any(|condition| matches!(condition,
            vizier_rules::DurationCondition::ObjectControlledBy {
                object: vizier_rules::DurationObject::Source,
                player: vizier_rules::DurationPlayer::EffectController
            })) )));
    assert!(
        producer
            .program
            .captures
            .iter()
            .any(|capture| capture.tag == 0
                && capture.kind == vizier_rules::CaptureKind::LockedTarget)
    );

    assert!(
        card.abilities.iter().any(
            |ability| ability
                .spec
                .trigger
                .as_ref()
                .is_some_and(
                    |trigger| trigger.event == crate::TriggerEventKind::ZoneChange
                        && trigger
                            .additional_events
                            .contains(&crate::TriggerEventKind::BecomesUntapped)
                )
        )
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn captured_pair_destruction_lowers_independently_and_checks_operands() {
    let objects = serde_json::json!({"kind":"Zone","args":{
        "scope":{"Shared":"Battlefield"},"kind":"Permanent",
        "filter":{"kind":"AnyOf","args":[
            {"kind":"SameObject","args":{"kind":"Target","args":{"slot":0,"index":0}}},
            {"kind":"SameObject","args":{"kind":"Source"}}
        ]}
    }});
    let operation = |regeneration| {
        serde_json::from_value::<ir::Operation>(serde_json::json!({
        "kind":"CreateDelayedTrigger","args":{
            "event":{"Turn":{"players":{"kind":"All"},"point":"CombatEnds"}},
            "start":"Immediately","expires":null,"intervening_if":null,
            "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,
                "operation":{"kind":"Destroy","args":{"objects":objects,"regeneration":regeneration}}
            }}]}
        }
    })).unwrap()
    };
    let make_scope = || {
        let mut scope = Scope {
            resolution: Resolution::Activated,
            final_step: true,
            bindings: super::super::bindings::Bindings::with_source(),
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, true);
        scope.emitter.begin_body();
        scope
    };
    let mut scope = make_scope();
    let op = operation(true);
    if let ir::Operation::CreateDelayedTrigger { body, .. } = &op {
        lower(&mut Lowering::default(), &mut scope, &op, body).unwrap();
    } else {
        panic!("delayed trigger");
    }
    let child = scope.scheduled.take().unwrap();
    if let super::super::NodeAbility::Triggered(child) = child.ability {
        assert_eq!(
            child.body.program,
            crate::compiler_schedule::linked_destroy_source_and_target_program()
        );
    } else {
        panic!("scheduled trigger");
    }
    let mut scope = make_scope();
    let op = operation(false);
    if let ir::Operation::CreateDelayedTrigger { body, .. } = &op {
        assert!(lower(&mut Lowering::default(), &mut scope, &op, body).is_err());
    } else {
        panic!("delayed trigger");
    }
    let mut changed = serde_json::to_value(operation(true)).unwrap();
    changed["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["objects"]["args"]["filter"]
        ["args"][0]["args"]["args"]["slot"] = serde_json::json!(1);
    let op: ir::Operation = serde_json::from_value(changed).unwrap();
    if let ir::Operation::CreateDelayedTrigger { body, .. } = &op {
        assert!(lower(&mut Lowering::default(), &mut make_scope(), &op, body).is_err());
    } else {
        panic!("delayed trigger");
    }
}

#[test]
fn goblin_sappers_compiles_pair_and_single_schedules_normally() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"9e095761-cdae-4ab2-b2d3-099b0b39600a", "name":"Goblin Sappers",
        "layout":"normal", "mana_cost":"{1}{R}","type_line":"Creature — Goblin",
        "power":"1","toughness":"1",
        "oracle_text":"{R}{R}, {T}: Target creature you control can't be blocked this turn. Destroy it and this creature at end of combat.\n{R}{R}{R}{R}, {T}: Target creature you control can't be blocked this turn. Destroy it at end of combat."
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
    assert_eq!(card.abilities.len(), 4);
    let printed: Vec<_> = card
        .abilities
        .iter()
        .filter(|ability| ability.spec.activation.is_some())
        .collect();
    assert_eq!(printed.len(), 2);
    for ability in printed {
        assert_eq!(ability.spec.targets.len(), 1);
        assert!(ability.spec.activation.as_ref().unwrap().taps_source);
        assert!(
            ability
                .continuous_programs
                .iter()
                .any(|program| program.operations.iter().any(|op| matches!(
                    op,
                    Operation::EmitContribution {
                        kind: vizier_rules::ContributionKind::CantBeBlocked,
                        ..
                    }
                )))
        );
    }
    let pair = card
        .abilities
        .iter()
        .find(|ability| {
            ability.program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::Select {
                        selector: vizier_rules::SelectorKind::ObjectsFromPair,
                        maximum: 2,
                        ..
                    }
                )
            })
        })
        .expect("simultaneous captured pair");
    assert_eq!(
        pair.program
            .parameters
            .iter()
            .map(|p| p.value_type)
            .collect::<Vec<_>>(),
        [ValueType::Target, ValueType::Object]
    );
    assert!(
        pair.program
            .captures
            .iter()
            .any(|capture| capture.kind == vizier_rules::CaptureKind::SourceAtCreation)
    );
    assert!(pair.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::DestroyObjects,
            item_bound: 2,
            ..
        }
    )));
    assert!(card.abilities.iter().any(|ability| {
        ability.spec.trigger.is_some()
            && ability.program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::DestroyObject,
                        item_bound: 1,
                        ..
                    }
                )
            })
            && ability
                .program
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::ConstBool { value: true, .. }))
    }));
    assert_eq!(card.abilities.iter().filter(|a| a.program.operations.iter().any(|op| matches!(op,
        Operation::ConstScheduleBoundary { value, .. } if *value == ScheduleBoundaryKind::any(ScheduleStep::EndOfCombat)
    ))).count(), 2);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn prevention_receipt_counter_binding_and_refusals() {
    use super::super::bindings::Extent;
    let base = serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":7,"operation":{"kind":"CreateReplacement","args":{
            "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any","recipients":{"Objects":{"kind":"SameObject","args":{"kind":"Target","args":{"slot":0,"index":0}}}},"source_kind":"Any","sources":{"kind":"Any"},"subject":"Recipient"}},
            "limit":{"TotalDamage":{"kind":"Constant","args":3}},"duration":"EndOfTurn",
            "body":{"instructions":[{"kind":"Effect","args":{"result":8,"operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}}}}]}
        }}}},
        {"kind":"Effect","args":{"result":9,"operation":{"kind":"CreateDelayedTrigger","args":{
            "event":{"Turn":{"players":{"kind":"All"},"point":"EndStepBegins"}},"start":"Immediately","expires":null,"intervening_if":null,
            "body":{"instructions":[{"kind":"Effect","args":{"result":10,"operation":{"kind":"PutCounters","args":{"placements":[{
                "recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
                "kind":{"PowerToughness":[0,1]},"amount":{"kind":"DamagePreventedBy","args":7},"selection":null
            }]}}}}]}
        }}}}
    ]});
    for edit in 0..4 {
        let mut input = base.clone();
        if edit == 1 {
            input["instructions"][1]["args"]["operation"]["args"]["body"]["instructions"][0]["args"]
                ["operation"]["args"]["placements"][0]["amount"]["args"] = 8.into();
        }
        if edit == 2 {
            input["instructions"][1]["args"]["operation"]["args"]["event"]["Turn"]["point"] =
                "UpkeepBegins".into();
        }
        if edit == 3 {
            input["instructions"][1]["args"]["operation"]["args"]["body"]["instructions"][0]["args"]
                ["operation"]["args"]["placements"][0]["recipients"]["args"]["args"]["args"]["index"] =
                1.into();
        }
        let program: ir::Program = serde_json::from_value(input).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Spell,
            extent: Extent::Whole,
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, true);
        scope.bindings.first_target_type = Some(crate::PermanentType::Creature);
        scope.emitter.require(Capability::TargetValidation);
        scope.emitter.push_prelude(Operation::ValidateTarget {
            target,
            target_spec: 1,
        });
        scope.emitter.begin_body();
        let result =
            super::super::body::lower_program(&mut Lowering::default(), &mut scope, &program);
        assert_eq!(result.is_ok(), edit == 0, "edit {edit}");
        if edit == 0 {
            let child = scope.scheduled.take().unwrap();
            if let super::super::NodeAbility::Triggered(child) = child.ability {
                assert_eq!(
                    child.body.program,
                    crate::compiler_schedule::prevention_counter_program(
                        crate::CounterKind::PlusZeroPlusOne,
                        1
                    )
                );
            } else {
                panic!("scheduled counter");
            }
            let parent = scope.emitter.finish(ProgramKind::Resolution);
            assert!(parent.operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::PreventionShieldWithCounterRider, inputs, .. } if inputs.len() == 5)));
        }
    }
}

#[test]
fn prevention_receipt_compiles_normal_with_linked_catalog() {
    use super::super::{CompilePath, tests::probe_source};
    let source = probe_source(
        "Instant",
        "Prevent the next 3 damage that would be dealt to target creature this turn. At the beginning of the next end step, put a +0/+1 counter on that creature for each 1 damage prevented this way.",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(card.abilities.iter().any(|ability| ability.program.operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::PreventionShieldWithCounterRider, inputs, .. } if inputs.len() == 5))));
    assert!(card.abilities.iter().any(|ability| ability.program
        == crate::compiler_schedule::prevention_counter_program(
            crate::CounterKind::PlusZeroPlusOne,
            1
        )
        && ability.link.is_some()));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn relative_toughness_target_and_delayed_destruction_compile_normally() {
    use super::super::CompilePath;
    use crate::{TargetSpecCharacteristic as Characteristic, TargetSpecComparison as Comparison};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f103",
        "name":"Node Probe", "layout":"normal", "mana_cost":"{2}{R}{R}",
        "type_line":"Creature — Giant", "power":"3", "toughness":"4",
        "oracle_text":"{T}: Target creature you control with toughness less than this creature's power gains flying until end of turn. Destroy that creature at the beginning of the next end step."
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
    let primary = &card.abilities[0];
    let crate::TargetSpecPredicate::PermanentCharacteristics {
        controller,
        comparisons,
        ..
    } = &primary.spec.targets[0].predicate
    else {
        panic!("target predicate")
    };
    assert_eq!(
        *controller,
        crate::TargetSpecControllerRelation::SourceController
    );
    assert_eq!(
        comparisons.as_slice(),
        &[crate::TargetSpecCharacteristicComparison {
            target: Characteristic::Toughness,
            comparison: Comparison::LessThan,
            source: Characteristic::Power,
        }]
    );
    assert_eq!(primary.continuous_programs.len(), 1);
    assert!(
        primary
            .referenced_keywords()
            .any(|keyword| keyword == crate::GrantedKeyword::Flying)
    );
    assert!(
        primary.continuous_programs[0]
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::EmitContribution {
                    kind: vizier_rules::ContributionKind::GrantKeyword,
                    ..
                }
            ))
    );
    assert!(
        primary
            .program
            .captures
            .iter()
            .any(|capture| capture.kind == vizier_rules::CaptureKind::LockedTarget)
    );
    assert!(primary.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            ..
        }
    )));
    assert_eq!(
        card.abilities[1].program,
        crate::compiler_schedule::linked_destroy_program(None, true)
    );
    assert_eq!(
        primary.link.as_ref().unwrap().group,
        card.abilities[1].link.as_ref().unwrap().group
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn face_down_top_exile_binds_only_its_scheduled_successor() {
    let value = serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"Move","args":{
            "objects":{"kind":"Take","args":{"count":{"kind":"Constant","args":1},"from":"Top","objects":{"kind":"Zone","args":{"kind":"Card","scope":{"Players":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"zone":"Library"}},"filter":{"kind":"Any"}}}}},
            "destination":{"Exile":{"arrival":{"counters":[],"states":[]},"visibility":"FaceDown"}},"qualifiers":[]
        }}}},
        {"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"CreateDelayedTrigger","args":{
            "event":{"Turn":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"point":"EndStepBegins"}},"start":"Immediately","expires":null,"intervening_if":null,
            "body":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"Move","args":{
                "objects":{"kind":"InZone","args":{"zone":"Exile","objects":{"kind":"One","args":{"kind":"Result","args":{"result":0,"index":0,"phase":"After"}}}}},
                "destination":{"OwnersHand":{"counters":[],"states":[]}},"qualifiers":[]
            }}}}]}
        }}}}
    ]});
    let run = |value: serde_json::Value| {
        let program: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Activated,
            ..Scope::default()
        };
        scope.emitter.begin_body();
        super::super::body::lower_program(&mut Lowering::default(), &mut scope, &program)?;
        Ok::<_, super::super::context::Refused>(scope)
    };
    let mut scope = run(value.clone()).unwrap();
    let part = scope.scheduled.take().unwrap();
    if let super::super::NodeAbility::Triggered(trigger) = part.ability {
        assert_eq!(
            trigger.body.program,
            vizier_content_magic::scheduled_exile_return::program()
        );
    } else {
        panic!("scheduled trigger");
    }
    let producer = scope.emitter.finish(ProgramKind::Resolution);
    assert!(producer.operations.iter().any(|operation| matches!(operation,
        Operation::ForEach { operations, maximum: 1, .. } if operations.iter().any(|operation|
            matches!(operation, Operation::ApplyAction { kind: ActionKind::MoveAttachedObject, .. }))
    )));
    assert!(
        producer
            .operations
            .iter()
            .any(|operation| matches!(operation,
                Operation::ConstScheduleBoundary { value, .. }
                    if *value == ScheduleBoundaryKind::controller(ScheduleStep::End)
            ))
    );
    assert!(producer.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            ..
        }
    )));
    let mut changed = value.clone();
    changed["instructions"][1]["args"]["operation"]["args"]["body"]["instructions"][0]["args"]["operation"]
        ["args"]["objects"]["args"]["objects"]["args"]["args"]["result"] = serde_json::json!(1);
    assert!(run(changed).is_err());
    let mut changed = value;
    changed["instructions"][1]["args"]["operation"]["args"]["event"]["Turn"]["players"] =
        serde_json::json!({"kind":"All"});
    assert!(run(changed).is_err());
}

#[test]
fn face_down_top_exile_compiles_and_admits() {
    use super::super::{CompilePath, tests::probe_source};
    let source = probe_source(
        "Enchantment",
        "Pay 1 life: Exile the top card of your library face down. Put that card into your hand at the beginning of your next end step.",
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
    assert_eq!(
        card.abilities[0].program,
        crate::compiler_schedule::plan::top_card_face_down_schedule_program()
    );
    assert_eq!(
        card.abilities[1].program,
        vizier_content_magic::scheduled_exile_return::program()
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn necropotence_full_card_uses_node_lowering() {
    use super::super::CompilePath;
    let source = serde_json::from_str(r#"{"oracle_id":"94a844d2-0574-45a7-b347-e0e329767c42","name":"Necropotence","layout":"normal","mana_cost":"{B}{B}{B}","type_line":"Enchantment","oracle_text":"Skip your draw step.\nWhenever you discard a card, exile that card from your graveyard.\nPay 1 life: Exile the top card of your library face down. Put that card into your hand at the beginning of your next end step."}"#).unwrap();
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
    assert!(
        card.abilities
            .iter()
            .any(|ability| ability.program
                == vizier_content_magic::scheduled_exile_return::program())
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

fn delayed_coin_sacrifice() -> ir::Operation {
    serde_json::from_value(serde_json::json!({
        "kind":"CreateDelayedTrigger", "args":{
            "event":{"Turn":{"players":{"kind":"All"},"point":"EndStepBegins"}},
            "start":"Immediately", "expires":null, "intervening_if":null,
            "body":{"instructions":[
                {"kind":"Effect","args":{"result":0,"operation":{"kind":"FlipCoin","args":{"player":{"kind":"AbilityController"},"protocol":"Called"}}}},
                {"kind":"If","args":{"condition":{"kind":"CoinFlip","args":{"result":0,"outcome":"Lost"}},
                    "then":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"Sacrifice","args":{
                        "players":{"kind":"One","args":{"kind":"AbilityController"}},
                        "objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}},"choose":null
                    }}}}]},"otherwise":{"instructions":[]}}}
            ]}
        }
    })).unwrap()
}

fn flips_and_sacrifices(operations: &[Operation]) -> bool {
    let applies = |wanted: ActionKind| {
        let mut pending = vec![operations];
        while let Some(block) = pending.pop() {
            for operation in block {
                if matches!(operation, Operation::ApplyAction { kind, .. } if *kind == wanted) {
                    return true;
                }
                pending.extend(vizier_rules::register_flow::blocks(operation));
            }
        }
        false
    };
    applies(ActionKind::FlipCalledCoins) && applies(ActionKind::BatchSacrifice)
}

#[test]
fn captured_coin_sacrifice_operands_and_refusals() {
    let operation = delayed_coin_sacrifice();
    let mut scope = lower_schedule(&operation).unwrap();
    let child = scope.scheduled.take().unwrap();
    let super::super::NodeAbility::Triggered(child) = child.ability else {
        panic!("scheduled trigger")
    };
    let program = child.body.program;
    assert!(flips_and_sacrifices(&program.operations));
    let producer = scope.emitter.finish(ProgramKind::Resolution);
    assert!(
        producer
            .captures
            .iter()
            .any(|capture| capture.kind == vizier_rules::CaptureKind::LockedTarget)
    );
    for (pointer, value) in [
        (
            "/args/body/instructions/1/args/condition/args/result",
            serde_json::json!(1),
        ),
        (
            "/args/body/instructions/1/args/then/instructions/0/args/operation/args/objects/args/args/index",
            serde_json::json!(1),
        ),
    ] {
        let mut changed = serde_json::to_value(&operation).unwrap();
        *changed.pointer_mut(pointer).unwrap() = value;
        let changed: ir::Operation = serde_json::from_value(changed).unwrap();
        assert!(lower_schedule(&changed).is_err(), "{pointer}");
    }
}

#[test]
fn goblin_kites_coin_sacrifice_compiles_normal_and_links_catalog() {
    use super::super::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Enchantment",
        "{R}: Target creature you control with toughness 2 or less gains flying until end of turn. Flip a coin at the beginning of the next end step. If you lose the flip, sacrifice that creature.",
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
    let primary = &card.abilities[0];
    let child = &card.abilities[1];
    assert_eq!(
        primary.link.as_ref().unwrap().group,
        child.link.as_ref().unwrap().group
    );
    assert!(primary.continuous_programs.iter().any(|program| matches!(
        vizier_content_magic::decode_static_operation(program),
        Ok(vizier_content_magic::StaticOperation::GrantKeyword {
            target_capture: 0,
            keyword: crate::GrantedKeyword::Flying,
        })
    )));
    assert!(
        primary
            .program
            .captures
            .iter()
            .any(|capture| capture.kind == vizier_rules::CaptureKind::LockedTarget)
    );
    assert!(primary.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            ..
        }
    )));
    assert!(flips_and_sacrifices(&child.program.operations));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn created_exile_requires_its_own_receipt_and_the_next_end_step() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"CreateDelayedTrigger", "args":{
            "event":{"Turn":{"players":{"kind":"All"},"point":"EndStepBegins"}},
            "start":"Immediately", "expires":null, "intervening_if":null,
            "body":{"instructions":[{"kind":"Effect","args":{
                "result":u32::MAX,
                "operation":{"kind":"Move","args":{
                    "objects":{"kind":"Created","args":3},
                    "destination":{"Exile":{"visibility":"FaceUp","arrival":{"counters":[],"states":[]}}},
                    "qualifiers":[]
                }}
            }}]}
        }
    })).unwrap();
    assert!(exile_created_at_end(&operation, 3));
    assert!(!exile_created_at_end(&operation, 4));
    let mut other = operation;
    let ir::Operation::CreateDelayedTrigger { event, .. } = &mut other else {
        unreachable!()
    };
    let ir::EventSpec::Turn { players, .. } = event.as_mut() else {
        unreachable!()
    };
    *players = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    assert!(!exile_created_at_end(&other, 3));
}
