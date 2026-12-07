//! Battle cry is a source attack trigger over the existing locked creature-set modifier.
use crate::{
    AbilityAst, CharacteristicValues, EffectDuration, EffectPrimitive, EffectSpec,
    MagicCharacteristicSetSelection, NumberExpr, SourceTapCondition, TriggerControllerScope,
    TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn battle_cry() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast_with_duration(
            TriggerSpec {
                event: TriggerEventKind::AttackersDeclared,
                additional_events: Vec::new(),
                step: None,
                source_tap_condition: SourceTapCondition::Any,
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
                EffectPrimitive::ModifyCharacteristicsOfSet {
                    changes: CharacteristicValues {
                        values: [NumberExpr::Constant(1), NumberExpr::Constant(0)],
                        keys: std::marker::PhantomData,
                    },
                    selection: MagicCharacteristicSetSelection {
                        color: None,
                        attacking: true,
                        blocking: false,
                        exclude_source: true,
                        selector: None,

                        relation: crate::MagicCharacteristicSetRelation::Any,
                    },
                    scale_by_count: false,
                    rider: None,
                },
            )],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "keyword.attack_other_power",
        "keyword.attack_other_power",
    )
}

#[cfg(test)]
pub(crate) mod tests;
