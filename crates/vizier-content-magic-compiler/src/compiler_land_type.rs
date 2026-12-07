use std::collections::BTreeSet;

use crate::ability_spec::activated_effects;
use crate::{
    AbilityAst, AbilityZone, BasicLandType, EffectDuration, EffectSpec, PermanentType,
    SourceTapCondition, Supertype, TargetSpecPredicate, TriggerControllerScope, TriggerEventKind,
    TriggerSpec, TriggerSubject,
};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, DurationPlayer, DurationStep, IR_VERSION,
    Operation, Program, ProgramKind, Register, ValueType,
};

pub(crate) fn mark_land(
    activation: crate::ActivationSpec,
    counter: crate::CounterKind,
    land_type: BasicLandType,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: vec![crate::ability_spec::one(
                TargetSpecPredicate::PermanentCharacteristics {
                    required_types: vec![PermanentType::Land],
                    required_supertypes: Vec::new(),
                    required_subtypes: Vec::new(),
                    required_keywords: Vec::new(),
                    required_colors: Vec::new(),
                    excluded_types: Vec::new(),
                    excluded_colors: Vec::new(),
                    excluded_supertypes: Vec::new(),
                    excluded_subtypes: vec![land_type.oracle_name().to_owned()],
                    excluded_keywords: Vec::new(),
                    controller: crate::TargetSpecControllerRelation::Any,
                    owner: crate::TargetSpecOwnerRelation::Any,
                    nontoken: false,
                    attacking: None,
                    exclude_source: false,
                    comparisons: Vec::new(),
                },
            )],
            mode_choice: None,
            effects: vec![EffectSpec::PutCounterSetBasicLandType { counter, land_type }],
            duration: None,
        },
        "activated.effects",
        "continuous.basic_land_type_while_countered",
    )
}

pub(crate) fn change_snow(
    activation: crate::ActivationSpec,
    add: bool,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            vec![crate::ability_spec::one(
                TargetSpecPredicate::PermanentCharacteristics {
                    required_types: vec![PermanentType::Land],
                    required_supertypes: if add {
                        vec!["Basic".to_owned()]
                    } else {
                        vec!["Snow".to_owned()]
                    },
                    required_subtypes: Vec::new(),
                    required_keywords: Vec::new(),
                    required_colors: Vec::new(),
                    excluded_types: Vec::new(),
                    excluded_colors: Vec::new(),
                    excluded_supertypes: if add {
                        vec!["Snow".to_owned()]
                    } else {
                        Vec::new()
                    },
                    excluded_subtypes: Vec::new(),
                    excluded_keywords: Vec::new(),
                    controller: crate::TargetSpecControllerRelation::Any,
                    owner: crate::TargetSpecOwnerRelation::Any,
                    nontoken: false,
                    attacking: None,
                    exclude_source: false,
                    comparisons: Vec::new(),
                },
            )],
            vec![EffectSpec::ModifySupertype {
                supertype: Supertype::Snow,
                recipient: crate::EffectRecipient::Target,
                add,
            }],
            None,
        ),
        "activated.change_supertype",
        "continuous.supertype",
    )
}

pub(crate) fn change_until_controller_untap(
    activation: crate::ActivationSpec,
    land_type: BasicLandType,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            vec![crate::ability_spec::one(
                TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]),
            )],
            vec![EffectSpec::SetBasicLandTypeUntilSourceLeaves {
                land_type,
                until_controller_untap: true,
                duration: None,
            }],
            Some(controller_untap_placeholder_duration()),
        ),
        "activated.set_basic_land_type_until_controller_untap",
        "continuous.basic_land_type_until_controller_untap",
    )
}

pub(crate) fn change_indefinitely(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
    land_type: BasicLandType,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: vec![crate::ability_spec::one(
                TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]),
            )],
            mode_choice: None,
            effects: vec![EffectSpec::SetBasicLandTypeUntilSourceLeaves {
                land_type,
                until_controller_untap: false,
                duration: Some(EffectDuration::Permanent),
            }],
            duration: Some(EffectDuration::Permanent),
        },
        "activated.set_basic_land_type_permanent",
        "continuous.basic_land_type_permanent",
    )
}

fn controller_untap_placeholder_duration() -> EffectDuration {
    EffectDuration::UntilNextStep {
        player: DurationPlayer::EffectController,
        step: DurationStep::Upkeep,
    }
}

pub(crate) fn marked_land_cleanup(
    counter: crate::CounterKind,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::ZoneChange,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: Some(AbilityZone::Battlefield),
                to_zone: Some(AbilityZone::Graveyard),
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::ArmCounterCleanup { counter }],
            duration: None,
        },
        "trigger.effects",
        "trigger.persistent_marked_land_counter_cleanup",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec, kind: crate::AbilityKind) -> Option<Program> {
    match effect {
        EffectSpec::PutCounterSetBasicLandType { counter, land_type } => {
            let counter_tag = counter.runtime_tag();
            let target = Register::new(0, ValueType::Target);
            let counter = Register::new(1, ValueType::Int);
            let land_type_register = Register::new(2, ValueType::Int);
            Some(Program {
                version: IR_VERSION,
                continuation_version: CONTINUATION_VERSION,
                kind: ProgramKind::Resolution,
                parameters: vec![target],
                captures: Vec::new(),
                required_capabilities: BTreeSet::from([
                    Capability::TargetValidation,
                    Capability::CoreAction(ActionKind::MarkLandWithCounteredBasicLandType),
                ]),
                operations: vec![
                    Operation::ValidateTarget {
                        target,
                        target_spec: 1,
                    },
                    Operation::ConstInt {
                        out: counter,
                        value: counter_tag,
                    },
                    Operation::ConstInt {
                        out: land_type_register,
                        value: i64::from(land_type.runtime_bit()),
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::MarkLandWithCounteredBasicLandType,
                        inputs: vec![target, counter, land_type_register],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                    Operation::Return,
                ],
            })
        }
        EffectSpec::ArmCounterCleanup { counter } if kind == crate::AbilityKind::Triggered => {
            let counter_tag = counter.runtime_tag();
            let counter = Register::new(0, ValueType::Int);
            Some(Program {
                version: IR_VERSION,
                continuation_version: CONTINUATION_VERSION,
                kind: ProgramKind::TriggerResolution,
                parameters: Vec::new(),
                captures: Vec::new(),
                required_capabilities: BTreeSet::from([Capability::CoreAction(
                    ActionKind::CreateMarkedLandCounterCleanup,
                )]),
                operations: vec![
                    Operation::ConstInt {
                        out: counter,
                        value: counter_tag,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CreateMarkedLandCounterCleanup,
                        inputs: vec![counter],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                    Operation::Return,
                ],
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use vizier_rules::{ActionKind, Operation};

    use crate::{AbilityAst, ActivationTiming, EffectSpec, default_ruleset};

    #[test]
    fn cyclopean_shape_compiles_without_card_identity_dispatch() {
        let ruleset = default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000152","name":"Any Mire Marker","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{2}, {T}: Put a mire counter on target non-Swamp land. That land is a Swamp for as long as it has a mire counter on it. Activate only during your upkeep.\nWhen this artifact is put into a graveyard from the battlefield, at the beginning of each of your upkeeps for the rest of the game, remove all mire counters from a land that a mire counter was put onto with this artifact but that a mire counter has not been removed from with this artifact."}"#,
            &ruleset,
        )
        .expect("mire marker");
        assert!(matches!(
            &compiled.abilities[0].ast,
            AbilityAst::ActivatedEffects { activation, effects, .. }
                if activation.timing == ActivationTiming::during_step(crate::TriggerStep::Upkeep, true)
                    && matches!(effects.as_slice(), [EffectSpec::PutCounterSetBasicLandType {
                        counter: crate::CounterKind::Mire,
                        ..
                    }])
        ));
        assert!(matches!(
            &compiled.abilities[1].ast,
            AbilityAst::TriggeredEffects { effects, .. }
                if matches!(effects.as_slice(), [EffectSpec::ArmCounterCleanup {
                    counter: crate::CounterKind::Mire,
                }])
        ));
        assert!(compiled.abilities.iter().all(|ability| {
            ability
                .program
                .operations
                .iter()
                .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
        }));
        assert!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::MarkLandWithCounteredBasicLandType,
                        ..
                    }
                ))
        );
        assert!(
            compiled.abilities[1]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::CreateMarkedLandCounterCleanup,
                        ..
                    }
                ))
        );
    }
}

pub(crate) fn change_until_source_leaves(
    activation: crate::ActivationSpec,
    land_type: BasicLandType,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            vec![crate::ability_spec::one(
                crate::TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]),
            )],
            vec![EffectSpec::SetBasicLandTypeUntilSourceLeaves {
                land_type,
                until_controller_untap: false,
                duration: None,
            }],
            None,
        ),
        "activated.set_basic_land_type_until_source_leaves",
        "continuous.basic_land_type_while_source",
    )
}

pub(super) fn lower_until_source_leaves_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::SetBasicLandTypeUntilSourceLeaves {
        land_type,
        until_controller_untap: false,
        duration: None,
    } = effect
    else {
        return None;
    };
    Some(
        crate::compiler_continuous_effect::basic_land_type_resolution(
            *land_type,
            EffectDuration::WhileSource,
        ),
    )
}

pub(super) fn lower_permanent_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::SetBasicLandTypeUntilSourceLeaves {
        land_type,
        until_controller_untap: false,
        duration: Some(EffectDuration::Permanent),
    } = effect
    else {
        return None;
    };
    Some(
        crate::compiler_continuous_effect::basic_land_type_resolution(
            *land_type,
            EffectDuration::Permanent,
        ),
    )
}

#[cfg(test)]
mod liege_tests {
    use super::*;
    use crate::{CharacteristicCount, CharacteristicExpression};

    #[test]
    fn clauses_compile_without_card_identity_dispatch() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000177","name":"Any Forest Liege","layout":"normal","mana_cost":"{3}{G}{G}{G}","type_line":"Creature — Avatar","oracle_text":"As long as Any Forest Liege isn't attacking, its power and toughness are each equal to the number of Forests you control. As long as Any Forest Liege is attacking, its power and toughness are each equal to the number of Forests defending player controls.\n{T}: Target land becomes a Forest until this creature leaves the battlefield.","power":"*","toughness":"*"}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("Gaea ruleset"))
                .expect("Gaea clauses");
        assert!(matches!(
            compiled.abilities.as_slice(),
            [
                crate::compiler::CompiledAbility {
                    ast: AbilityAst::StaticEffects { effects: characteristic, .. },
                    ..
                },
                crate::compiler::CompiledAbility {
                    ast: AbilityAst::ActivatedEffects { effects, .. },
                    ..
                }
            ] if matches!(characteristic.as_slice(), [
                EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics { definitions: crate::CharacteristicValues { values: [Some(CharacteristicExpression::Count(
                        CharacteristicCount::SourceControllerOrAttackingDefenderForests,
                    )), Some(CharacteristicExpression::Count(
                        CharacteristicCount::SourceControllerOrAttackingDefenderForests,
                    ))], keys: std::marker::PhantomData } })
            ]) && matches!(effects.as_slice(), [EffectSpec::SetBasicLandTypeUntilSourceLeaves {
                land_type: BasicLandType::Forest,
                until_controller_untap: false,
                duration: None,
            }])
        ));
        let ability = &compiled.abilities[1];
        assert!(matches!(
            ability.program.parameters.as_slice(),
            [target, definition]
                if target.value_type == vizier_rules::ValueType::Target
                    && definition.value_type == vizier_rules::ValueType::Ability
        ));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateContinuousEffect,
                ..
            }
        )));
        assert!(
            !ability
                .program
                .operations
                .iter()
                .any(|operation| matches!(operation, vizier_rules::Operation::NativeCall { .. }))
        );
        assert_eq!(
            ability
                .continuous_programs
                .iter()
                .map(crate::decode_static_operation)
                .collect::<Vec<_>>(),
            [Ok(crate::StaticOperation::SetCapturedBasicLandType {
                target_capture: 0,
                land_type_capture: 1,
                until_controller_untap: false,
            })]
        );
    }
}
