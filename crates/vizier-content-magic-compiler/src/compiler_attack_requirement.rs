#[cfg(test)]
use vizier_rules::{RegionKind, ScheduleBoundaryKind};

#[cfg(test)]
use crate::{
    AbilityAst, EffectCondition, EffectDuration, EffectRecipient, EffectSpec, ObjectSetSelector,
    PermanentType, SpellEffectSpec,
};

#[cfg(test)]
pub(crate) fn mass_attack_requirement() -> AbilityAst {
    AbilityAst::SpellEffects(SpellEffectSpec {
        additional_costs: Vec::new(),
        targets: Vec::new(),
        target_count_cost_increase: None,
        mode_choice: None,
        effects: vec![
            EffectSpec::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::AttackIfAble,
                duration: EffectDuration::UntilEndOfTurn,
                recipient: EffectRecipient::ActivePlayer,
            },
            EffectSpec::DestroyObjectSet {
                method: crate::ObjectSetDestruction::Scheduled(ScheduleBoundaryKind::any(
                    vizier_rules::ScheduleStep::End,
                )),
                selector: ObjectSetSelector {
                    color: None,
                    color_negated: false,
                    region: RegionKind::Battlefield,
                    region_owner: None,
                    permanent_types: vec![PermanentType::Creature],
                    controller: Some(EffectRecipient::ActivePlayer),
                    owner: None,
                    required_subtypes: Vec::new(),
                    excluded_subtypes: vec!["Wall".to_owned()],
                    excluded_keywords: Vec::new(),
                    nontoken: false,
                    tapped: None,
                    tap_history: crate::ObjectSetTapHistory::Any,
                    original_expansion: None,
                    exclude_source: false,
                },
                conditions: vec![
                    EffectCondition::ObjectContinuouslyControlledBySinceTurnStart {
                        player: EffectRecipient::ActivePlayer,
                    },
                    EffectCondition::ObjectDidNotAttackThisTurn,
                ],
                regeneration_allowed: true,
            },
        ],
        duration: Some(EffectDuration::UntilEndOfTurn),
        casting_restriction: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
        resolution_payment: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
    })
}

#[cfg(test)]
mod tests {
    use vizier_rules::{Operation, ScheduleBoundaryKind};

    #[test]
    fn mass_attack_requirement_compiles_as_generic_scheduled_effects() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source: crate::CardSource = serde_json::from_str(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000139","name":"Generic Caller","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Cast this spell only during an opponent's turn, before attackers are declared.\nCreatures the active player controls attack this turn if able.\nAt the beginning of the next end step, destroy all non-Wall creatures that player controls that didn't attack this turn. Ignore this effect for each creature the player didn't control continuously since the beginning of the turn."}"#,
        ).unwrap();
        let oracle = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, compiled) = oracle.compile_with_path(&source, &ruleset);
        assert_eq!(
            path,
            crate::oracle_node::CompilePath::Node,
            "{:?}",
            oracle.audit_nodes(&source)
        );
        let compiled = compiled.unwrap();
        let [condition, primary, linked] = compiled.abilities.as_slice() else {
            panic!("expected casting condition, primary and linked definitions");
        };
        assert_eq!(condition.mechanic_id, "casting.condition");
        assert!(condition.condition_program.is_some());
        assert_eq!(
            primary.program.captures,
            [vizier_rules::CaptureSpec {
                tag: 0,
                kind: vizier_rules::CaptureKind::LockedTarget,
                value_type: vizier_rules::ValueType::Target,
            }]
        );
        assert_eq!(
            linked
                .program
                .parameters
                .iter()
                .map(|parameter| parameter.value_type)
                .collect::<Vec<_>>(),
            [
                vizier_rules::ValueType::Player,
                vizier_rules::ValueType::ObjectSet,
                vizier_rules::ValueType::Int,
            ]
        );
        assert!(matches!(primary.program.operations.as_slice(), [
            Operation::Query { out: player, kind: vizier_rules::QueryKind::ActivePlayer, inputs },
            Operation::AsTarget { out: target, input },
            Operation::Capture { capture_tag: 0, value },
            Operation::ConstDuration { out: duration, value: vizier_rules::DurationKind::UntilEndOfTurn },
            Operation::ConstCapturedRule { out: rule, value: vizier_rules::CapturedRuleKind::AttackIfAble },
            Operation::ApplyAction { kind: vizier_rules::ActionKind::CreateRuleEffect, inputs: rule_inputs, .. },
            Operation::ConstScheduleBoundary { out: boundary, value: boundary_value },
            Operation::ApplyAction { kind: vizier_rules::ActionKind::ScheduleProgram, inputs: schedule_inputs, .. },
            Operation::Return,
        ] if inputs.is_empty() && input == player && value == target
            && rule_inputs.as_slice() == [*rule, *target, *duration]
            && *boundary_value == ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End)
            && schedule_inputs.as_slice() == [primary.program.parameters[0], *boundary]));
        assert!(primary.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateRuleEffect,
                ..
            }
        )));
        assert!(primary.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ScheduleProgram,
                ..
            }
        )));
        assert!(linked.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Select {
                selector: vizier_rules::SelectorKind::ObjectsInSetWithoutSubtype,
                ..
            }
        )));
        assert!(linked.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ForEach { operations, .. }
                if operations.iter().any(|nested| matches!(
                    nested,
                    Operation::Query {
                        kind: vizier_rules::QueryKind::ObjectContinuouslyControlledSinceTimestamp,
                        ..
                    }
                ))
        )));
        assert!(vizier_content_magic::registered_turn_nonattacker_destruction(&linked.program));
        let linked_rules =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled.clone()], &linked_rules).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked_rules).unwrap();
        assert!(compiled.abilities.iter().all(|ability| {
            ability
                .program
                .operations
                .iter()
                .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
        }));
    }

    #[test]
    fn targeted_attack_requirement_compiles_without_card_identity() {
        crate::compiler_attack_player::tests::directed_entry_attack_compiles_and_renders_without_identity();
        let ruleset = crate::default_ruleset().expect("ruleset");
        let text = r#"{"oracle_id":"00000000-0000-4000-8000-000000000164","name":"Generic Nettler","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Imp","oracle_text":"{T}: Choose target non-Wall creature the active player has controlled continuously since the beginning of the turn. That creature attacks this turn if able. Destroy it at the beginning of the next end step if it didn't attack this turn. Activate only during an opponent's turn, before attackers are declared.","power":"1","toughness":"1"}"#;
        let compiled =
            crate::compile_oracle_fixture(text, &ruleset).expect("targeted attack requirement");
        let ability = &compiled.abilities[0];
        assert_eq!(
            ability.spec.activation.as_ref().map(|value| value.timing),
            Some(crate::ActivationTiming::OpponentTurnBeforeAttackers)
        );
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateRuleEffect,
                ..
            }
        )));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ScheduleProgram,
                ..
            }
        )));
        assert!(
            ability
                .program
                .operations
                .iter()
                .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
        );
        let linked = &compiled.abilities[1];
        assert!(linked.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Query {
                kind: vizier_rules::QueryKind::ObjectAttackedThisTurn,
                ..
            }
        )));
        assert!(linked.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::If {
                then_operations,
                else_operations,
                ..
            } if then_operations.is_empty()
                && else_operations.iter().any(|nested| matches!(
                    nested,
                    Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::DestroyObject,
                        ..
                    }
                ))
        )));
        let paid = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000329","name":"Generic Whistle","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{3}, {T}: Choose target non-Wall creature the active player has controlled continuously since the beginning of the turn. That player may pay {X}, where X is that creature's mana value. If they don't pay, the creature attacks this turn if able, and at the beginning of the next end step, destroy it if it didn't attack this turn. Activate only before attackers are declared."}"#,
            &ruleset,
        )
        .expect("dynamic attack requirement");
        assert!(matches!(
            &paid.abilities[0].spec.resolution_payment,
            Some(payment) if payment.cost == crate::ResolutionPaymentCostSpec::DynamicGeneric(
                crate::ResolutionNumberExpression::ObjectManaValue { object_index: 0 }
            ) && paid.abilities[0].spec.resolution_objects
                == vec![crate::ResolutionObjectSpec::TargetGroup(1)]
        ));
        crate::compiler_ice_tests::assert_norritt_blue_untap_and_any_turn_attack_requirement_compile_typed_windows();
    }
}
