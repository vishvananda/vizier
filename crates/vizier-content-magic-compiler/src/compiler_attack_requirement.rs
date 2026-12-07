use vizier_rules::{RegionKind, ScheduleBoundaryKind};

use crate::{
    AbilityAst, ActivationTiming, CardCastingRestriction, CombatParticipationRole, EffectCondition,
    EffectDuration, EffectRecipient, EffectSpec, ObjectSetSelector, PermanentType, SpellEffectSpec,
    TargetSpecPredicate,
};

pub(crate) fn combat_participation(
    role: CombatParticipationRole,
    minimum: u16,
) -> (AbilityAst, &'static str, &'static str) {
    let (syntax, mechanic) = match role {
        CombatParticipationRole::Attacker => (
            "static.attack_unless_other_creatures_attack",
            "combat.other_creatures_attack_requirement",
        ),
        CombatParticipationRole::Blocker => (
            "static.block_unless_other_creatures_block",
            "combat.other_creatures_block_requirement",
        ),
    };
    (
        crate::ability_spec::static_effect_ast(source_combat_participation_requirement([(
            role, minimum,
        )])),
        syntax,
        mechanic,
    )
}

pub(crate) fn attack_or_block_with_companion() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(source_combat_participation_requirement([
            (CombatParticipationRole::Attacker, 1),
            (CombatParticipationRole::Blocker, 1),
        ])),
        "static.cant_attack_or_block_alone",
        "combat.other_creatures_participation_requirement",
    )
}

fn source_combat_participation_requirement(
    requirements: impl IntoIterator<Item = (CombatParticipationRole, u16)>,
) -> EffectSpec {
    EffectSpec::StaticSelectedPermanentEffects {
        selector: crate::StaticPermanentSelector {
            permanent_types: Vec::new(),
            excluded_permanent_types: Vec::new(),
            subtypes: Vec::new(),
            supertype: None,
            color: None,
            color_negated: false,
            controller: crate::StaticControllerScope::Any,
            tapped: None,
            source_tapped: None,
            with_counter: None,
            attacking: false,
            blocking: false,
            object_relation: crate::StaticObjectRelation::Source,
        },
        effects: requirements
            .into_iter()
            .map(|(role, minimum_other_creatures)| {
                crate::StaticPermanentEffect::CombatParticipationRequirement {
                    role,
                    minimum_other_creatures,
                }
            })
            .collect(),
    }
}

pub(crate) fn target_attack_or_destroy_unless_paid(
    mut activation: crate::ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    activation.timing = ActivationTiming::BeforeAttackers;
    activation.resolution_objects = vec![crate::ResolutionObjectSpec::TargetGroup(1)];
    activation.resolution_payment = Some(Box::new(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::DynamicGeneric(
            crate::ResolutionNumberExpression::ObjectManaValue { object_index: 0 },
        ),
        payer: crate::TriggerPlayer::ActivePlayer,
        effect_on: crate::ResolutionPaymentOutcome::Declined,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    }));
    let (ast, _, _) = target_attack_or_destroy(activation);
    (
        ast,
        "activated.attack_or_destroy_unless_paid",
        "attack.requirement_unless_paid",
    )
}

pub(crate) fn target_attack_or_destroy(
    activation: crate::ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: vec![crate::ability_spec::one(
                TargetSpecPredicate::ActivePlayerContinuousCreatureWithoutSubtype(
                    "Wall".to_owned(),
                ),
            )],
            mode_choice: None,
            effects: vec![
                EffectSpec::CreateRuleEffect {
                    rule: vizier_rules::CapturedRuleKind::AttackIfAble,
                    duration: EffectDuration::UntilEndOfTurn,
                    recipient: EffectRecipient::Target,
                },
                EffectSpec::ScheduleEffect {
                    boundary: ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
                    unless_paid: None,
                    effect: crate::ScheduledPayload::CapturedObject {
                        subject: crate::EffectRecipient::Target,
                        action: crate::ScheduledObjectAction::Destroy {
                            condition: Some(EffectCondition::ObjectDidNotAttackThisTurn),
                        },
                    },
                },
            ],
            duration: Some(EffectDuration::UntilEndOfTurn),
        },
        "activated.ordered_effects",
        "effects.ordered",
    )
}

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
        casting_restriction: Some(CardCastingRestriction::OpponentTurnBeforeAttackers),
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
    use super::*;
    use vizier_rules::Operation;

    #[test]
    fn mass_attack_requirement_compiles_as_generic_scheduled_effects() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000139","name":"Generic Caller","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Cast this spell only during an opponent's turn, before attackers are declared.\nCreatures the active player controls attack this turn if able.\nAt the beginning of the next end step, destroy all non-Wall creatures that player controls that didn't attack this turn. Ignore this effect for each creature the player didn't control continuously since the beginning of the turn."}"#,
            &ruleset,
        )
        .expect("mass attack requirement");
        let [primary, linked] = compiled.abilities.as_slice() else {
            panic!("expected primary and linked definitions");
        };
        assert!(matches!(primary.ast, AbilityAst::SpellEffects(_)));
        assert_eq!(
            primary.spec.effects.first(),
            Some(&EffectSpec::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::AttackIfAble,
                duration: EffectDuration::UntilEndOfTurn,
                recipient: EffectRecipient::ActivePlayer,
            })
        );
        assert!(
            compiled
                .card
                .casting_restrictions
                .contains(&CardCastingRestriction::OpponentTurnBeforeAttackers)
        );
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
        assert!(matches!(
            linked.spec.effects.as_slice(),
            [EffectSpec::DestroyObjectSet {
                method: crate::ObjectSetDestruction::Immediate,
                selector: ObjectSetSelector {
                    color: None,
                    region: RegionKind::Battlefield,
                    region_owner: None,
                    permanent_types,
                    controller: Some(EffectRecipient::ActivePlayer),
                    required_subtypes,
                    excluded_subtypes,
                    ..
                },
                conditions,
                regeneration_allowed: true,
            }] if permanent_types == &[PermanentType::Creature]
                && required_subtypes.is_empty()
                && excluded_subtypes == &["Wall"]
                && conditions == &[
                    EffectCondition::ObjectContinuouslyControlledBySinceTurnStart {
                        player: EffectRecipient::ActivePlayer,
                    },
                    EffectCondition::ObjectDidNotAttackThisTurn,
                ]
        ));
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
        let compiled = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000164","name":"Generic Nettler","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Imp","oracle_text":"{T}: Choose target non-Wall creature the active player has controlled continuously since the beginning of the turn. That creature attacks this turn if able. Destroy it at the beginning of the next end step if it didn't attack this turn. Activate only during an opponent's turn, before attackers are declared.","power":"1","toughness":"1"}"#,
            &ruleset,
        )
        .expect("targeted attack requirement");
        let ability = &compiled.abilities[0];
        assert!(matches!(
            ability.ast,
            AbilityAst::ActivatedEffects {
                duration: Some(EffectDuration::UntilEndOfTurn),
                ..
            }
        ));
        assert_eq!(
            ability.spec.activation.as_ref().map(|value| value.timing),
            Some(ActivationTiming::OpponentTurnBeforeAttackers)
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
        assert!(matches!(
            linked.spec.effects.as_slice(),
            [EffectSpec::Conditional {
                condition: EffectCondition::ObjectDidNotAttackThisTurn,
                effect,
                otherwise: None,
            }] if matches!(
                effect.as_ref(),
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed: true,
                }
            )
        ));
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
