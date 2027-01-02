//! Live subjects must not be frozen when a temporary rule is created.
use super::*;

#[test]
fn disintegrate_recipient_riders_compile_and_admit() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"92d6af2f-728e-4e41-87cb-5c90878a2f2f","name":"Disintegrate","layout":"normal","mana_cost":"{X}{R}","type_line":"Sorcery","oracle_text":"Disintegrate deals X damage to any target. If it's a creature, it can't be regenerated this turn, and if it would die this turn, exile it instead.","colors":["R"],"keywords":[]}"#).unwrap();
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
    let program = card.abilities[0].program.clone();
    let branch = program
        .operations
        .iter()
        .position(|op| matches!(op, Operation::If { .. }))
        .unwrap();
    let damage = program
        .operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::Damage,
                    ..
                }
            )
        })
        .unwrap();
    assert!(branch < damage);
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = &program.operations[branch]
    {
        assert!(else_operations.is_empty());
        assert!(then_operations.iter().any(|op| matches!(
            op,
            Operation::ConstCapturedRule {
                value: CapturedRuleKind::CantRegenerate,
                ..
            }
        )));
        assert!(then_operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::CreateDyingCreatureExileReplacement,
                ..
            }
        )));
    } else {
        panic!("expected recipient branch");
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let decoded = catalog
        .program(catalog.abilities[0].programs.resolution.unwrap())
        .unwrap();
    assert_eq!(decoded, &program);
    let target = decoded.parameters[0];
    assert!(decoded.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: vizier_rules::QueryKind::TargetMatchesCharacteristics,
            inputs, ..
        } if inputs[0] == target
    )));
    if let Operation::If {
        then_operations, ..
    } = &decoded.operations[branch]
    {
        assert!(then_operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::CreateRuleEffect, inputs, .. } if inputs[1] == target)));
        assert!(then_operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::CreateDyingCreatureExileReplacement, inputs, .. } if inputs[0] == target)));
    } else {
        panic!("expected decoded recipient branch");
    }
    if let Operation::ProposeEvent { inputs, .. } = &decoded.operations[damage] {
        assert_eq!(inputs[0], target);
        assert_eq!(inputs[1].value_type, ValueType::Int);
    } else {
        panic!("expected decoded damage proposal");
    }
}

#[test]
fn directed_attack_binds_both_announced_targets_in_catalog() {
    use super::super::CompilePath;
    let mut source = super::super::tests::probe_source(
        "Creature — Giant",
        "When this creature enters, target creature attacks target opponent this turn if able.",
    );
    source.power = Some("1".into());
    source.toughness = Some("1".into());
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let expected = vizier_content_magic::attack_player::program();
    assert_eq!(card.abilities[0].program, expected);
    assert_eq!(card.abilities[0].spec.targets.len(), 2);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert_eq!(
        catalog.program(catalog.abilities[0].programs.resolution.unwrap()),
        Some(&expected)
    );
}

#[test]
fn directed_attack_refuses_different_amounts_and_defenders() {
    let target = ir::PlayerRef::Target {
        slot: ir::TargetSlot(1),
        index: 0,
    };
    let rule = |action, amount| ir::RuleChange::RequireCombat { action, amount };
    let attack = || {
        ir::ObjectAction::Attack(ir::AttackDefenders::Players(ir::PlayerSet::One(
            target.clone(),
        )))
    };
    let one = || ir::RequirementAmount::AtLeast(ir::Expr::Constant(1));
    assert_eq!(
        super::super::rule_change::directed_attack_target(&rule(attack(), one())),
        Some((1, 0))
    );
    assert_eq!(
        super::super::rule_change::directed_attack_target(&rule(
            attack(),
            ir::RequirementAmount::Each
        )),
        None
    );
    assert_eq!(
        super::super::rule_change::directed_attack_target(&rule(
            ir::ObjectAction::Attack(ir::AttackDefenders::Any),
            one()
        )),
        None
    );
}

#[test]
fn directed_attack_refuses_wrong_duration_or_target_identity() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"CreateContinuousEffect", "args":{
            "source":{"kind":"Source"},
            "affected":{"Objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
            "changes":[{"kind":"Rule","args":{"RequireCombat":{
                "action":{"Attack":{"Players":{"kind":"One","args":{"kind":"Target","args":{"slot":1,"index":0}}}}},
                "amount":{"AtLeast":{"kind":"Constant","args":1}}
            }}}],
            "duration":"EndOfTurn", "evaluation":"LiveObjects"
        }
    })).unwrap();
    let mut wrong_duration = operation.clone();
    if let ir::Operation::CreateContinuousEffect { duration, .. } = &mut wrong_duration {
        *duration = ir::Duration::EndOfCombat;
    } else {
        panic!("expected continuous effect");
    }
    let mut wrong_subject = operation.clone();
    if let ir::Operation::CreateContinuousEffect { affected, .. } = &mut wrong_subject {
        *affected = ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source));
    } else {
        panic!("expected continuous effect");
    }
    for invalid in [wrong_duration, wrong_subject] {
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            final_step: true,
            ..Scope::default()
        };
        let creature = scope.emitter.target(ValueType::Target);
        let player = scope.emitter.target(ValueType::Player);
        scope.bindings.bind_target(0, 0, creature, true);
        scope.bindings.bind_target(1, 0, player, false);
        scope.bindings.first_target_type = Some(crate::PermanentType::Creature);
        scope.bindings.opponent_targets.insert(player);
        scope.emitter.push(Operation::ValidateTarget {
            target: creature,
            target_spec: 1,
        });
        scope.emitter.push(Operation::ValidateTarget {
            target: player,
            target_spec: 2,
        });
        scope.emitter.begin_body();
        if let ir::Operation::CreateContinuousEffect {
            source,
            affected,
            changes,
            duration,
            evaluation,
        } = &invalid
        {
            let effect = Effect {
                source,
                affected,
                changes,
                duration,
                evaluation,
            };
            assert!(create(&mut Lowering::default(), &mut scope, &invalid, &effect).is_err());
        } else {
            panic!("expected continuous effect");
        }
    }
}

#[test]
fn damage_receipt_regeneration_compiles_and_admits() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"d8fd7a34-8418-4e98-b79b-119c4348c667","name":"Incinerate","layout":"normal","mana_cost":"{1}{R}","type_line":"Instant","oracle_text":"Incinerate deals 3 damage to any target. A creature dealt damage this way can't be regenerated this turn.","colors":["R"],"keywords":[]}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let program = &card.abilities[0].program;
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ProposeEventWithResult { kind: vizier_rules::ProposalKind::Damage, out, .. }
            if out.value_type == ValueType::DamageResult)));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Select {
            selector: vizier_rules::SelectorKind::ObjectsDealtDamage,
            ..
        }
    )));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstCapturedRule {
            value: CapturedRuleKind::CantRegenerate,
            ..
        }
    )));
    assert_eq!(card.abilities[0].spec.targets.len(), 1);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        source.oracle_text.unwrap()
    );
}

#[test]
fn damage_receipt_filter_requires_the_exact_creature_and_result() {
    let objects: ir::ObjectSet = serde_json::from_value(serde_json::json!({
        "kind":"Zone", "args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent",
        "filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},{"kind":"DamagedBy","args":7}]}}
    })).unwrap();
    assert_eq!(objects::damaged_creatures(&objects), Some(7));
    let mut wrong = objects.clone();
    if let ir::ObjectSet::Zone {
        filter: ir::ObjectFilter::AllOf(filters),
        ..
    } = &mut wrong
    {
        filters.push(ir::ObjectFilter::Any);
    } else {
        panic!("expected zone filter");
    }
    assert_eq!(objects::damaged_creatures(&wrong), None);
}

#[test]
fn damage_receipt_regeneration_rejects_unrelated_result_and_duration() {
    use super::super::bindings::Resolution;
    use vizier_rules::{Capability, ProposalKind};
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"CreateContinuousEffect", "args":{
            "source":{"kind":"Source"}, "evaluation":"LiveObjects", "duration":"EndOfTurn",
            "affected":{"Objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent",
                "filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},{"kind":"DamagedBy","args":7}]}}}},
            "changes":[{"kind":"Rule","args":{"Prohibit":"Regenerate"}}]
        }
    })).unwrap();
    for (result, wrong_duration) in [(8, false), (7, true)] {
        let mut changed = operation.clone();
        if let ir::Operation::CreateContinuousEffect { duration, .. } = &mut changed {
            if wrong_duration {
                *duration = ir::Duration::EndOfCombat;
            }
        } else {
            panic!("expected continuous effect");
        }
        let mut scope = Scope {
            resolution: Resolution::Spell,
            final_step: true,
            damage_receipt: Some((result, 3)),
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.emitter.require(Capability::TargetValidation);
        scope.emitter.push(Operation::ValidateTarget {
            target,
            target_spec: 1,
        });
        scope.emitter.begin_body();
        let amount = scope.emitter.constant(3);
        scope.emitter.require(Capability::DamageProposal);
        scope.emitter.push(Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: vec![target, amount],
        });
        if let ir::Operation::CreateContinuousEffect {
            source,
            affected,
            changes,
            duration,
            evaluation,
        } = &changed
        {
            let effect = Effect {
                source,
                affected,
                changes,
                duration,
                evaluation,
            };
            assert!(create(&mut Lowering::default(), &mut scope, &changed, &effect).is_err());
        } else {
            panic!("expected continuous effect");
        }
    }
}

#[test]
fn live_target_group_requires_a_bound_battlefield_group() {
    use super::super::bindings::TargetGroup;
    let operation = ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::Targets(ir::TargetSlot(0))),
        changes: vec![ir::Change::Rule(ir::RuleChange::Prohibit(
            ir::ObjectAction::BeBlocked(ir::ObjectFilter::Any),
        ))],
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::LiveObjects,
    };
    if let ir::Operation::CreateContinuousEffect {
        source,
        affected,
        changes,
        duration,
        evaluation,
    } = &operation
    {
        for permanent in [true, false] {
            let mut scope = Scope::default();
            let targets = scope.emitter.parameter(ValueType::TargetSet);
            let objects = scope.emitter.parameter(ValueType::ObjectSet);
            scope.bindings.bind_group(
                0,
                TargetGroup {
                    targets,
                    objects,
                    maximum: 4,
                    permanent,
                },
            );
            let effect = Effect {
                source,
                affected,
                changes,
                duration,
                evaluation,
            };
            let result = create(&mut Lowering::default(), &mut scope, &operation, &effect);
            assert_eq!(result.is_ok(), permanent);
        }
    } else {
        panic!("expected a continuous effect");
    }
}

#[test]
fn variable_targets_receive_unblockable_contributions() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ContributionKind, SelectorKind};

    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"32717625-46c6-45c5-ad0a-fb6a91f9878c",
        "name":"Runed Arch", "layout":"normal", "mana_cost":"{3}",
        "type_line":"Artifact",
        "oracle_text":"This artifact enters tapped.\n{X}, {T}, Sacrifice this artifact: X target creatures with power 2 or less can't be blocked this turn."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| !ability.continuous_programs.is_empty())
        .unwrap();
    let activation = ability.spec.activation.as_ref().unwrap();
    assert!(activation.taps_source);
    assert_eq!(
        activation.source_disposition,
        crate::ActivationSourceDisposition::Sacrifice
    );
    assert!(
        activation
            .mana_cost
            .as_ref()
            .unwrap()
            .symbols
            .contains(&crate::ManaSymbol::Variable)
    );
    assert_eq!(
        ability.spec.targets[0].count_binding,
        crate::TargetCountBinding::ExactlyChosenX
    );
    if let crate::TargetSpecPredicate::ObjectMatching {
        predicate, inputs, ..
    } = &ability.spec.targets[0].predicate
    {
        assert!(inputs.is_empty());
        assert_eq!(
            predicate,
            &vizier_rules::ObjectPredicate::All(vec![
                vizier_rules::ObjectPredicate::CardTypes(
                    crate::PermanentType::Creature.runtime_bit()
                ),
                vizier_rules::ObjectPredicate::Compare {
                    number: vizier_rules::ObjectNumber::Power,
                    comparison: vizier_rules::IntegerComparison::LessThanOrEqual,
                    value: 2,
                },
            ])
        );
    } else {
        panic!("expected the creature and power target predicate");
    }
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::Select {
            selector: SelectorKind::LegalTargets,
            ..
        }
    )));
    assert!(
        ability
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ForEach { .. }))
    );
    if let Some(Operation::ForEach { operations, .. }) = ability
        .program
        .operations
        .iter()
        .find(|op| matches!(op, Operation::ForEach { .. }))
    {
        assert!(operations.iter().any(|op| matches!(
            op,
            Operation::ConstDuration {
                value: DurationKind::UntilEndOfTurn,
                ..
            }
        )));
    }
    assert!(ability.continuous_programs.iter().any(|program| matches!(
        vizier_content_magic::decode_static_operation(program),
        Ok(vizier_content_magic::StaticOperation::CantBeBlocked { .. })
    )));
    assert!(
        ability
            .continuous_programs
            .iter()
            .any(|program| program.operations.iter().any(|op| matches!(
                op,
                Operation::EmitContribution {
                    kind: ContributionKind::CantBeBlocked,
                    ..
                }
            )))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn live_attack_rules_accept_fixed_identity_but_refuse_live_queries() {
    let source = ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source));
    let query = ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::PairedWith(
        Box::new(ir::ObjectRef::Source),
    )));
    assert!(stable_attack_rule_subject(
        &source,
        &ir::EffectEvaluation::LiveObjects
    ));
    let host = ir::EffectSubjects::Objects(ir::ObjectSet::One(
        ir::ObjectRef::AttachedToCurrentOrLastKnown(Box::new(ir::ObjectRef::Source)),
    ));
    assert!(stable_attack_rule_subject(
        &host,
        &ir::EffectEvaluation::LiveObjects
    ));
    assert!(!stable_attack_rule_subject(
        &query,
        &ir::EffectEvaluation::LiveObjects
    ));
    assert!(stable_attack_rule_subject(
        &query,
        &ir::EffectEvaluation::Snapshot
    ));
}

#[test]
fn no_combat_assignment_uses_the_bound_subject_and_turn_duration() {
    let operation = ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::EventSubject)),
        changes: vec![ir::Change::Rule(ir::RuleChange::CombatDamage(
            ir::CombatDamageRule::NoAssignment,
        ))],
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::LiveObjects,
    };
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
        assert!(
            create(
                &mut Lowering::default(),
                &mut Scope::default(),
                &operation,
                &effect
            )
            .is_err()
        );
        let mut scope = Scope::default();
        let subject = scope.emitter.parameter(ValueType::Target);
        scope.event_subject = Some(subject);
        create(&mut Lowering::default(), &mut scope, &operation, &effect).unwrap();
        let program = scope.emitter.finish(ProgramKind::TriggerResolution);
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ConstCapturedRule {
                value: CapturedRuleKind::AssignsNoCombatDamage,
                ..
            }
        )));
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ConstDuration {
                value: DurationKind::UntilEndOfTurn,
                ..
            }
        )));
        assert!(program.operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::CreateRuleEffect, inputs, .. } if inputs[1] == subject)));

        let wrong_duration = ir::Duration::EndOfCombat;
        let invalid = Effect {
            duration: &wrong_duration,
            ..effect
        };
        assert!(
            create(
                &mut Lowering::default(),
                &mut Scope::default(),
                &operation,
                &invalid
            )
            .is_err()
        );
    } else {
        panic!("expected continuous effect");
    }
}

#[test]
fn delayed_life_gain_compiles_and_validates_in_normal_mode() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000000258",
        "name":"Generic Delayed Cone", "layout":"normal", "mana_cost":"{1}",
        "type_line":"Artifact",
        "oracle_text":"{T}, Sacrifice this artifact: This turn, when target creature you control attacks and isn't blocked, you may gain life equal to its power. If you do, it assigns no combat damage this turn."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 2);
    let parent = &card.abilities[0];
    let child = &card.abilities[1];
    assert_eq!(
        parent.link.as_ref().unwrap().group,
        child.link.as_ref().unwrap().group
    );
    assert_eq!(parent.spec.targets.len(), 1);
    assert!(parent.program.operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::CreateDelayedTriggeredAbility, inputs, .. } if inputs[1] == parent.program.parameters[0])));
    let program = &card.abilities[1].program;
    assert_eq!(
        program
            .parameters
            .iter()
            .map(|p| p.value_type)
            .collect::<Vec<_>>(),
        [ValueType::Object, ValueType::Object, ValueType::Player]
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: vizier_rules::QueryKind::ObjectPower,
            ..
        }
    )));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::OptionalLifeGain,
            continuation_slot: Some(0),
            ..
        }
    )));
    let trigger = card.abilities[1].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::AttackerUnblocked);
    assert_eq!(trigger.subject, crate::TriggerSubject::CombatAttacker);
    assert_eq!(trigger.controller_scope, crate::TriggerControllerScope::Any);
    assert!(
        card.abilities
            .iter()
            .any(
                |ability| ability.program.operations.iter().any(|operation| matches!(
                    operation,
                    Operation::ConstCapturedRule {
                        value: CapturedRuleKind::AssignsNoCombatDamage,
                        ..
                    }
                ))
            )
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn temporary_prohibitions_compile_to_captured_rule_and_wall_restriction() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{CapturedRuleKind, Operation, RestrictionKind};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (text, rule) in [
        (
            "Target creature can't be regenerated this turn.",
            Some(CapturedRuleKind::CantRegenerate),
        ),
        (
            "Target creature can't attack this turn.",
            Some(CapturedRuleKind::CantAttack),
        ),
        ("Target creature can't be blocked by Walls this turn.", None),
    ] {
        let source = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000cd77",
            "name":"Temporary Restriction Probe", "layout":"normal", "mana_cost":"{0}",
            "type_line":"Instant", "oracle_text":text
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[0];
        if let Some(rule) = rule {
            assert!(ability.program.operations.iter().any(
                |op| matches!(op, Operation::ConstCapturedRule { value, .. } if *value == rule)
            ));
        } else {
            assert!(ability.continuous_programs.iter().any(|program| {
                program.operations.iter().any(|op| {
                    matches!(
                        op,
                        Operation::EmitRestriction {
                            kind: RestrictionKind::CantBeBlockedByWalls,
                            ..
                        }
                    )
                })
            }));
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn live_rules_do_not_capture_a_changing_query() {
    let query = ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::PairedWith(
        Box::new(ir::ObjectRef::Source),
    )));
    assert!(!stable_attack_rule_subject(
        &query,
        &ir::EffectEvaluation::LiveObjects
    ));
}

#[test]
fn prohibitions_refuse_other_durations() {
    use oracle_ir_grammar::model::mtg_types::SubType;
    let target = ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Target {
        slot: ir::TargetSlot(0),
        index: 0,
    }));
    for (action, affected, duration) in [
        (
            ir::ObjectAction::Regenerate,
            target.clone(),
            ir::Duration::EndOfCombat,
        ),
        (
            ir::ObjectAction::Attack(ir::AttackDefenders::Any),
            target.clone(),
            ir::Duration::Indefinite,
        ),
        (
            ir::ObjectAction::BeBlocked(ir::ObjectFilter::Subtype(SubType::Wall)),
            target,
            ir::Duration::EndOfCombat,
        ),
    ] {
        let operation = ir::Operation::CreateContinuousEffect {
            source: ir::ObjectRef::Source,
            affected,
            changes: vec![ir::Change::Rule(ir::RuleChange::Prohibit(action))],
            duration,
            evaluation: ir::EffectEvaluation::LiveObjects,
        };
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
            assert!(
                create(
                    &mut Lowering::default(),
                    &mut Scope::default(),
                    &operation,
                    &effect
                )
                .is_err()
            );
        } else {
            panic!("expected continuous effect");
        }
    }
}

#[test]
fn event_pair_rule_captures_only_a_bound_opposite_object() {
    let operation = ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::BlockPair(
            ir::BlockRole::Other,
        ))),
        changes: vec![ir::Change::Rule(ir::RuleChange::Prohibit(
            ir::ObjectAction::Regenerate,
        ))],
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::LiveObjects,
    };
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
        assert!(
            create(
                &mut Lowering::default(),
                &mut Scope::default(),
                &operation,
                &effect
            )
            .is_err()
        );
        let mut scope = Scope::default();
        let other = scope.emitter.parameter(ValueType::Target);
        scope.scheduled_pair = Some((crate::TriggerSubject::CombatBlocker, other));
        create(&mut Lowering::default(), &mut scope, &operation, &effect).unwrap();
        let program = scope.emitter.finish(ProgramKind::TriggerResolution);
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ConstCapturedRule {
                value: CapturedRuleKind::CantRegenerate,
                ..
            }
        )));
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::CreateRuleEffect, inputs, .. } if inputs[1] == other)));
    } else {
        panic!("expected continuous effect");
    }
}

#[test]
fn ordinary_pair_binding_uses_captured_object_and_refuses_wrong_roles() {
    let mut scope = Scope {
        pair: Some(crate::TriggerSubject::CombatAttacker),
        ..Scope::default()
    };
    let other = objects::lower_object(
        &mut Lowering::default(),
        &mut scope,
        &ir::ObjectRef::BlockPair(ir::BlockRole::Blocker),
    )
    .unwrap();
    let object = scope.pair_object.unwrap();
    assert_eq!(object.value_type, ValueType::Object);
    assert!(scope.emitter.finish(ProgramKind::TriggerResolution).operations.iter().any(|op|
        matches!(op, Operation::AsTarget { out, input } if *out == other && *input == object)));
    // A combined block trigger reads the opposite object without
    // assuming whether its source was the attacker or the blocker.
    // A source blocker reads the creature that it blocks, and not its own
    // role. The engine does not give its observer a creature that was put
    // onto the battlefield blocking (rule 509.3b).
    for (subject, role, allowed) in [
        (
            crate::TriggerSubject::CombatBlocker,
            ir::BlockRole::Other,
            true,
        ),
        (
            crate::TriggerSubject::CombatBlocker,
            ir::BlockRole::Blocker,
            false,
        ),
        (crate::TriggerSubject::Any, ir::BlockRole::Other, true),
        // It keeps both creatures of the pair, so it can name each role.
        (crate::TriggerSubject::Any, ir::BlockRole::Attacker, true),
        (crate::TriggerSubject::Any, ir::BlockRole::Blocker, true),
    ] {
        let mut scope = Scope {
            pair: Some(subject),
            ..Scope::default()
        };
        assert_eq!(
            objects::lower_object(
                &mut Lowering::default(),
                &mut scope,
                &ir::ObjectRef::BlockPair(role)
            )
            .is_ok(),
            allowed
        );
    }
    let mut scope = Scope {
        pair: Some(crate::TriggerSubject::CombatAttacker),
        ..Scope::default()
    };
    assert!(
        objects::lower_object(
            &mut Lowering::default(),
            &mut scope,
            &ir::ObjectRef::BlockPair(ir::BlockRole::Attacker)
        )
        .is_err()
    );
}

#[test]
fn attached_pair_keyword_compiles_with_observed_counterpart() {
    use crate::oracle_node::CompilePath;
    let source = super::super::tests::probe_source(
        "Enchantment — Aura",
        "Enchant creature\nEnchanted creature loses flying.\nWhenever enchanted creature blocks or becomes blocked by a creature, the other creature gains first strike until end of turn.",
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[2];
    assert!(ability.spec.effects.is_empty());
    assert_eq!(
        ability.spec.trigger.as_ref().unwrap().subject,
        crate::TriggerSubject::AttachedObject
    );
    assert!(ability.uses_attached_object);
    assert!(
        ability
            .program
            .parameters
            .iter()
            .any(|p| p.value_type == ValueType::Object)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn damage_history_grant_requires_source_and_current_turn() {
    let ability: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Static", "args":{
            "kind":"Ordinary",
            "affected":{"Objects":{"kind":"Zone","args":{
                "scope":{"Shared":"Battlefield"},"kind":"Permanent",
                "filter":{"kind":"AllOf","args":[
                    {"kind":"CardType","args":"Creature"},
                    {"kind":"Condition","args":{"kind":"Compare","args":{
                        "left":{"kind":"EventHistory","args":{
                            "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any",
                                "recipients":{"Objects":{"kind":"SameObject","args":{"kind":"Candidate"}}},
                                "source_kind":"Permanent","sources":{"kind":"SameObject","args":{"kind":"Source"}},"subject":"Recipient"}},
                            "measure":"Occurrences","window":"ThisTurn"}},
                        "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}
                    }}}
                ]}
            }}},
            "changes":[{"kind":"Rule","args":{"Prohibit":"Regenerate"}}]
        }
    })).unwrap();
    assert_eq!(
        granted_damage_history_rule(&ability),
        Some(CapturedRuleKind::CantRegenerateDamagedBySource)
    );
    let mut wrong = ability.clone();
    if let ir::Ability::Static {
        affected:
            ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
                filter: ir::ObjectFilter::AllOf(filters),
                ..
            }),
        ..
    } = &mut wrong
        && let ir::ObjectFilter::Condition(condition) = &mut filters[1]
        && let ir::Condition::Compare {
            left: ir::Expr::EventHistory { window, .. },
            ..
        } = condition.as_mut()
    {
        *window = ir::HistoryWindow::ThisCombat;
    } else {
        panic!("expected history");
    }
    assert_eq!(granted_damage_history_rule(&wrong), None);
}

#[test]
fn registered_turn_selection_requires_the_same_player_and_turn() {
    let objects = serde_json::json!({"kind":"Zone","args":{
        "kind":"Permanent", "scope":{"Shared":"Battlefield"},
        "filter":{"kind":"AllOf","args":[
            {"kind":"CardType","args":"Creature"},
            {"kind":"Not","args":{"kind":"Subtype","args":"Wall"}},
            {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AsOf","args":{"moment":"DelayedRegistration","player":{"kind":"Active"}}}}},
            {"kind":"Not","args":{"kind":"History","args":{"event":"Attacked","window":{"TurnOf":"DelayedRegistration"}}}},
            {"kind":"ControlledContinuouslySince","args":{"player":{"kind":"AsOf","args":{"moment":"DelayedRegistration","player":{"kind":"Active"}}},"since":{"StartOfTurnContaining":"DelayedRegistration"}}}
        ]}
    }});
    let parsed: ir::ObjectSet = serde_json::from_value(objects.clone()).unwrap();
    assert!(super::super::objects::registered_turn_nonattackers(&parsed).is_some());
    for (index, value) in [
        (
            1,
            serde_json::json!({"kind":"Not","args":{"kind":"Subtype","args":"Goblin"}}),
        ),
        (
            2,
            serde_json::json!({"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"Active"}}}),
        ),
        (
            3,
            serde_json::json!({"kind":"History","args":{"event":"Attacked","window":{"TurnOf":"DelayedRegistration"}}}),
        ),
        (
            4,
            serde_json::json!({"kind":"ControlledContinuouslySince","args":{"player":{"kind":"Active"},"since":{"StartOfTurnContaining":"DelayedRegistration"}}}),
        ),
    ] {
        let mut changed = objects.clone();
        changed["args"]["filter"]["args"][index] = value;
        let parsed: ir::ObjectSet = serde_json::from_value(changed).unwrap();
        assert!(super::super::objects::registered_turn_nonattackers(&parsed).is_none());
    }
}

#[test]
fn registered_turn_attack_and_delayed_body_bind_independently() {
    use super::super::bindings::Extent;
    let body:serde_json::Value=serde_json::from_str(r#"{"instructions":[
        {"kind":"Effect","args":{"result":4294967295,"operation":{"kind":"CreateContinuousEffect","args":{
            "source":{"kind":"Source"},"duration":"EndOfTurn","evaluation":"LiveObjects",
            "affected":{"Objects":{"kind":"Zone","args":{"kind":"Permanent","scope":{"Shared":"Battlefield"},"filter":{"kind":"AllOf","args":[
                {"kind":"CardType","args":"Creature"},{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"Active"}}}
            ]}}}},
            "changes":[{"kind":"Rule","args":{"RequireCombat":{"action":{"Attack":"Any"},"amount":"Each"}}}]
        }}}},
        {"kind":"Effect","args":{"result":4294967294,"operation":{"kind":"CreateDelayedTrigger","args":{
            "event":{"Turn":{"players":{"kind":"All"},"point":"EndStepBegins"}},"start":"Immediately","expires":null,"intervening_if":null,
            "body":{"instructions":[{"kind":"Effect","args":{"result":4294967293,"operation":{"kind":"Destroy","args":{
                "regeneration":true,"objects":{"kind":"Zone","args":{"kind":"Permanent","scope":{"Shared":"Battlefield"},"filter":{"kind":"AllOf","args":[
                    {"kind":"CardType","args":"Creature"},
                    {"kind":"Not","args":{"kind":"Subtype","args":"Wall"}},
                    {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AsOf","args":{"moment":"DelayedRegistration","player":{"kind":"Active"}}}}},
                    {"kind":"Not","args":{"kind":"History","args":{"event":"Attacked","window":{"TurnOf":"DelayedRegistration"}}}},
                    {"kind":"ControlledContinuouslySince","args":{"player":{"kind":"AsOf","args":{"moment":"DelayedRegistration","player":{"kind":"Active"}}},"since":{"StartOfTurnContaining":"DelayedRegistration"}}}
                ]}}}
            }}}}]}
        }}}}
    ]}"#).unwrap();
    let parse = |value| serde_json::from_value::<ir::Program>(value).unwrap();
    let lower = |program: &ir::Program| {
        let mut scope = Scope {
            resolution: Resolution::Spell,
            extent: Extent::Whole,
            ..Scope::default()
        };
        scope.emitter.begin_body();
        super::super::body::lower_program(&mut Lowering::default(), &mut scope, program)
            .map(|()| scope)
    };
    let mut scope = lower(&parse(body.clone())).unwrap();
    let later = scope.scheduled.take().unwrap();
    if let super::super::frame::NodeAbility::Triggered(trigger) = later.ability {
        assert!(
            vizier_content_magic::registered_turn_nonattacker_destruction(&trigger.body.program)
        );
    } else {
        panic!("expected delayed trigger");
    }
    let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    assert!(program.operations.iter().any(|op| matches!(op, Operation::ConstScheduleBoundary { value, .. } if *value == vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End))));
    for (path, value) in [
        ("expiry", serde_json::json!("EndOfTurn")),
        ("regeneration", serde_json::json!(false)),
    ] {
        let mut changed = body.clone();
        if path == "expiry" {
            changed["instructions"][1]["args"]["operation"]["args"]["expires"] = value;
        } else {
            changed["instructions"][1]["args"]["operation"]["args"]["body"]["instructions"][0]["args"]
                ["operation"]["args"]["regeneration"] = value;
        }
        assert!(lower(&parse(changed)).is_err(), "{path}");
    }
}

#[test]
fn forced_block_rules_compile_to_targeted_combat_action() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"b330ac89-790e-4cc9-96a5-532c48252088","name":"Blaze of Glory","layout":"normal","mana_cost":"{W}","type_line":"Instant","colors":["W"],"keywords":[],"oracle_text":"Cast this spell only during combat before blockers are declared.\nTarget creature defending player controls can block any number of creatures this turn. It blocks each attacking creature this turn if able."}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let [condition, ability] = card.abilities.as_slice() else {
        panic!("casting condition and spell")
    };
    assert_eq!(condition.mechanic_id, "casting.condition");
    assert_eq!(
        ability.spec.targets[0].predicate,
        crate::TargetSpecPredicate::DefendingPlayerCreature
    );
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::ForceTargetBlocksAllAttackers, inputs, item_bound: 2, .. }
        if inputs.len() == 1 && inputs[0].value_type == ValueType::Target)));
    let program = ability.program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert!(
        catalog
            .abilities
            .iter()
            .filter_map(|ability| ability.programs.resolution)
            .any(|id| catalog.program(id) == Some(&program))
    );
}

#[test]
fn forced_block_action_refuses_incomplete_or_different_operands() {
    let value = serde_json::json!({"kind":"CreateContinuousEffect","args":{
        "source":{"kind":"Source"},
        "affected":{"Objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
        "changes":[{"kind":"Rule","args":{"BlockCapacity":"Unlimited"}},
          {"kind":"Rule","args":{"RequireCombat":{"action":{"Block":{"kind":"Any"}},"amount":"Each"}}}],
        "duration":"EndOfTurn","evaluation":"LiveObjects"
    }});
    let mut variants = Vec::new();
    for (pointer, replacement) in [
        ("/args/duration", serde_json::json!("EndOfCombat")),
        ("/args/evaluation", serde_json::json!("Snapshot")),
        (
            "/args/affected/Objects/args/args/slot",
            serde_json::json!(1),
        ),
        (
            "/args/changes/1/args/RequireCombat/amount",
            serde_json::json!({"AtLeast":{"kind":"Constant","args":1}}),
        ),
    ] {
        let mut wrong = value.clone();
        *wrong.pointer_mut(pointer).unwrap() = replacement;
        variants.push(wrong);
    }
    let mut missing = value;
    missing["args"]["changes"].as_array_mut().unwrap().pop();
    variants.push(missing);
    for invalid in variants {
        let operation: ir::Operation = serde_json::from_value(invalid).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Spell,
            final_step: true,
            ..Scope::default()
        };
        scope.bindings.combat_targets = Some(super::super::targets::CombatTargets::Defender);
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
            assert!(create(&mut Lowering::default(), &mut scope, &operation, &effect).is_err());
        } else {
            panic!("expected continuous effect");
        }
    }
}

#[test]
fn whippoorwill_rules_bind_independent_captured_restrictions() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"CreateContinuousEffect", "args":{
            "source":{"kind":"Source"},
            "affected":{"Objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
            "changes":[{"kind":"Rule","args":{"Prohibit":"Regenerate"}},
                       {"kind":"Rule","args":{"Unique":"DamageToItUnpreventable"}}],
            "duration":"EndOfTurn", "evaluation":"LiveObjects"
        }
    })).unwrap();
    // A rule effect keeps each duration that the engine holds (rule 611.2a).
    for (printed, held) in [
        (ir::Duration::EndOfTurn, Some(DurationKind::UntilEndOfTurn)),
        (
            ir::Duration::EndOfCombat,
            Some(DurationKind::UntilEndOfCombat),
        ),
        (ir::Duration::ThroughNextTurn, None),
    ] {
        let mut input = operation.clone();
        if let ir::Operation::CreateContinuousEffect { duration, .. } = &mut input {
            *duration = printed;
        } else {
            panic!("expected continuous effect");
        }
        let mut scope = Scope {
            resolution: Resolution::Activated,
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, true);
        scope.emitter.begin_body();
        if let ir::Operation::CreateContinuousEffect {
            source,
            affected,
            changes,
            duration,
            evaluation,
        } = &input
        {
            let effect = Effect {
                source,
                affected,
                changes,
                duration,
                evaluation,
            };
            let result = create(&mut Lowering::default(), &mut scope, &input, &effect);
            assert_eq!(result.is_ok(), held.is_some());
        } else {
            panic!("expected continuous effect");
        }
        if let Some(held) = held {
            let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
            let rules: Vec<_> = program
                .operations
                .iter()
                .filter_map(|operation| {
                    if let Operation::ConstCapturedRule { value, .. } = operation {
                        Some(*value)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(
                rules,
                [
                    CapturedRuleKind::CantRegenerate,
                    CapturedRuleKind::CantPreventOrRedirectDamageToObject
                ]
            );
            assert_eq!(
                program
                    .operations
                    .iter()
                    .filter(|op| matches!(
                        op,
                        Operation::ApplyAction {
                            kind: ActionKind::CreateRuleEffect,
                            ..
                        }
                    ))
                    .count(),
                2
            );
            for operation in &program.operations {
                if let Operation::ApplyAction {
                    kind: ActionKind::CreateRuleEffect,
                    inputs,
                    ..
                } = operation
                {
                    assert_eq!(inputs.len(), 3);
                    assert_eq!(inputs[1], target);
                    assert!(program.operations.iter().any(|op| matches!(op,
                        Operation::ConstDuration { out, value }
                            if *out == inputs[2] && *value == held)));
                }
            }
        }
    }
}

#[test]
fn death_subscription_exiles_the_observed_successor() {
    use super::super::CompilePath;
    let source:crate::CardSource=serde_json::from_value(serde_json::json!({
        "name":"Whippoorwill","oracle_id":"84050a10-e1f1-413e-aa21-5c1f47bb2a64","layout":"normal",
        "oracle_text":"{G}{G}, {T}: Target creature can't be regenerated this turn. Damage that would be dealt to that creature this turn can't be prevented or dealt instead to another permanent or player. When the creature dies this turn, exile the creature.",
        "type_line":"Creature — Bird","mana_cost":"{G}","power":"1","toughness":"1"
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let oracle = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = oracle.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{:?}", oracle.audit_nodes(&source));
    let card = result.unwrap();
    let [parent, linked] = card.abilities.as_slice() else {
        panic!("subscription and payload")
    };
    assert_eq!(
        parent.program.captures,
        [
            crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE,
            crate::compiler_schedule::DELAYED_TARGET_CAPTURE
        ]
        .map(|tag| vizier_rules::CaptureSpec {
            tag,
            kind: vizier_rules::CaptureKind::LockedTarget,
            value_type: ValueType::Target
        })
    );
    assert_eq!(
        linked.program,
        crate::compiler_schedule::linked_successor_exile_program()
    );
    let bound = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &bound).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &bound).unwrap();
}

#[test]
fn combat_pair_regeneration_rule_binds_the_other_creature() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"1e3b97d2-8fda-4510-9697-f36ca9ca2ab0","name":"Lim-Dûl's Cohort","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Creature — Zombie","oracle_text":"Whenever this creature blocks or becomes blocked by a creature, that creature can't be regenerated this turn.","power":"2","toughness":"3"}"#).unwrap();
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
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::CombatBlock);
    assert_eq!(trigger.subject, crate::TriggerSubject::CombatAttacker);
    let blocking = card.abilities[1].spec.trigger.as_ref().unwrap();
    assert_eq!(blocking.event, crate::TriggerEventKind::CreatureBlocks);
    assert_eq!(blocking.subject, crate::TriggerSubject::CombatBlocker);
    assert_eq!(card.abilities[0].program, card.abilities[1].program);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let program = catalog
        .program(catalog.abilities[0].programs.resolution.unwrap())
        .unwrap();
    let [subject, ability] = program.parameters.as_slice() else {
        panic!("combat subject and ability")
    };
    assert_eq!(subject.value_type, ValueType::Object);
    assert_eq!(ability.value_type, ValueType::Ability);
    let target = program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::AsTarget { out, input } = op {
                (*input == *subject).then_some(*out)
            } else {
                None
            }
        })
        .expect("opposite creature as target");
    let rule = program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::ConstCapturedRule {
                out,
                value: CapturedRuleKind::CantRegenerate,
            } = op
            {
                Some(*out)
            } else {
                None
            }
        })
        .unwrap();
    let duration = program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::ConstDuration {
                out,
                value: DurationKind::UntilEndOfTurn,
            } = op
            {
                Some(*out)
            } else {
                None
            }
        })
        .unwrap();
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::CreateRuleEffect, inputs, .. }
            if inputs == &[rule, target, duration])));
}

#[test]
fn combat_pair_rule_reads_both_roles_and_refuses_an_unknown_duration() {
    let pair_scope = || Scope {
        pair: Some(crate::TriggerSubject::Any),
        ..Default::default()
    };
    // The observer of both sides keeps the attacker and the blocker.
    assert!(
        objects::lower_object(
            &mut Lowering::default(),
            &mut pair_scope(),
            &ir::ObjectRef::BlockPair(ir::BlockRole::Attacker)
        )
        .is_ok()
    );
    let source = ir::ObjectRef::Source;
    let affected = ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::BlockPair(
        ir::BlockRole::Other,
    )));
    let changes = vec![ir::Change::Rule(ir::RuleChange::Prohibit(
        ir::ObjectAction::Regenerate,
    ))];
    let evaluation = ir::EffectEvaluation::LiveObjects;
    // An effect without a stated duration lasts (rule 611.2a). No engine
    // duration lasts through the next turn.
    for (duration, held) in [
        (ir::Duration::Indefinite, Some(DurationKind::Permanent)),
        (ir::Duration::ThroughNextTurn, None),
    ] {
        let operation = ir::Operation::CreateContinuousEffect {
            source: source.clone(),
            affected: affected.clone(),
            changes: changes.clone(),
            duration: duration.clone(),
            evaluation: evaluation.clone(),
        };
        let effect = Effect {
            source: &source,
            affected: &affected,
            changes: &changes,
            duration: &duration,
            evaluation: &evaluation,
        };
        let mut scope = pair_scope();
        let result = create(&mut Lowering::default(), &mut scope, &operation, &effect);
        assert_eq!(result.is_ok(), held.is_some(), "{duration:?}");
        if let Some(held) = held {
            let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
            assert!(
                program.operations.iter().any(|operation| matches!(
                    operation,
                    Operation::ConstDuration { value, .. } if *value == held
                )),
                "{program:?}"
            );
        }
    }
}

#[test]
fn runesword_damage_history_departure_program_and_catalog() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"964c2003-cef0-4ac7-9f66-4e20893c8e50","name":"Runesword","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"{3}, {T}: Target attacking creature gets +2/+0 until end of turn. When that creature leaves the battlefield this turn, sacrifice this artifact. If the creature deals damage to a creature this turn, the creature dealt damage can't be regenerated this turn. If a creature dealt damage by the targeted creature would die this turn, exile that creature instead."}"#).unwrap();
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
    assert!(card.abilities.iter().any(|ability| ability.program
        == crate::compiler_schedule::linked_controlled_sacrifice_program()));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let program = catalog
        .program(catalog.abilities[0].programs.resolution.unwrap())
        .unwrap();
    let target = program.parameters[0];
    for rule in [
        CapturedRuleKind::CantRegenerateDamagedBySource,
        CapturedRuleKind::ExileDamagedBySourceInsteadOfDying,
    ] {
        let register = program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::ConstCapturedRule { out, value } = op {
                    (*value == rule).then_some(*out)
                } else {
                    None
                }
            })
            .expect("captured damage history rule");
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::CreateRuleEffect, inputs, .. }
            if inputs[0] == register && inputs[1] == target)));
    }
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ApplyAction {
        kind: ActionKind::CreateDelayedTriggeredAbility, inputs, .. } if inputs[1] == target))
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            ..
        }
    )));
}

#[test]
fn a_ban_on_attacking_described_planeswalkers_keeps_both_descriptions() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"3321c134-bf5b-4f63-8035-fca0bbdfa86b","name":"Jace, Multiverse Architect","layout":"normal","mana_cost":"{1}{W}{U}{B}{R}","type_line":"Legendary Planeswalker — Jace","oracle_text":"At the beginning of combat on each opponent's turn, they may pay {2}. If they don't, creatures they control can't attack Jaces you control this turn.","loyalty":"5","colors":["W","U","B","R"],"keywords":[]}"#).unwrap();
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
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

/// The rule is read for a described set of attackers alone.
#[test]
fn a_ban_on_described_defenders_refuses_one_named_attacker() {
    let mut scope = Scope {
        resolution: Resolution::Spell,
        whole_step: true,
        final_step: true,
        ..Scope::default()
    };
    scope.emitter.begin_body();
    let one_attacker = serde_json::json!({"kind":"CreateContinuousEffect","args":{
        "source":{"kind":"Source"},
        "affected":{"Objects":{"kind":"One","args":{"kind":"Source"}}},
        "changes":[{"kind":"Rule","args":{"Prohibit":{"Attack":{"Objects":{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}}}}}],
        "duration":"EndOfTurn",
        "evaluation":"LiveObjects"
    }});
    let operation = serde_json::from_value(one_attacker).expect("one named attacker");
    assert!(
        super::super::operation::lower_operation(&mut Lowering::default(), &mut scope, &operation)
            .is_err()
    );
}

/// "During its controller's next combat phase" names the controller of the
/// same creature. The combat of another player is another rule.
#[test]
fn an_attack_in_the_next_combat_names_the_controller_of_the_creature() {
    let effect = |player: serde_json::Value| {
        let value = serde_json::json!({"kind":"EffectOn","args":{
            "subject":{"Objects":{"kind":"One","args":{"kind":"Source"}}},
            "effects":[{"kind":"Vocabulary","args":{"family":"PermanentRule","form":"AttacksEachCombatIfAble"}}],
            "until":{"UntilNext":{"players":{"kind":"One","args":player},"point":"CombatEnds"}}
        }});
        let operation = serde_json::from_value(value).expect("an effect on one creature");
        let mut scope = Scope {
            resolution: Resolution::Spell,
            whole_step: true,
            final_step: true,
            ..Scope::default()
        };
        scope.emitter.begin_body();
        super::super::operation::lower_operation(&mut Lowering::default(), &mut scope, &operation)
    };
    assert!(effect(serde_json::json!({"kind":"AbilityController"})).is_err());
}
