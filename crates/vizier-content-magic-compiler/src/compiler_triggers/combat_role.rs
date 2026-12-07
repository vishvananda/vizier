use crate::{
    AbilityAst, CombatCountSpec, CombatParticipationRole, EffectRecipient, EffectSpec,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn source_subtype_count(
    power: crate::NumberExpr,
    toughness: crate::NumberExpr,
    subtype: String,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast_with_duration(
            TriggerSpec {
                event: TriggerEventKind::AttackersDeclared,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::CombatCountPowerToughness {
                power,
                toughness,
                count: CombatCountSpec::OtherParticipantsWithSubtype {
                    role: CombatParticipationRole::Attacker,
                    subtype,
                },
                recipient: EffectRecipient::Source,
            }],
            Some(crate::EffectDuration::UntilEndOfTurn),
        ),
        "trigger.source_combat_role_pump_by_subtype_count",
        "continuous.source_combat_role_pump_by_subtype_count",
    )
}

pub(crate) fn other_participant_count(attacking: bool) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: if attacking {
                    TriggerEventKind::AttackersDeclared
                } else {
                    TriggerEventKind::BecomesBlocking
                },
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::Primitive(
                crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                    changes: crate::CharacteristicValues {
                        values: [
                            crate::NumberExpr::Constant(1),
                            crate::NumberExpr::Constant(1),
                        ],
                        keys: std::marker::PhantomData,
                    },
                    selection: crate::MagicCharacteristicSetSelection {
                        color: None,
                        attacking,
                        blocking: !attacking,
                        exclude_source: true,
                        selector: None,
                        relation: crate::MagicCharacteristicSetRelation::Any,
                    },
                    scale_by_count: true,
                    rider: None,
                },
            )],
        ),
        "trigger.source_combat_role_pump_by_count",
        "continuous.other_combat_role_pump_by_count",
    )
}
