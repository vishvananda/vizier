use crate::{
    AbilityKind, CounterChangeAmount, CounterKind, EffectPrimitive, EffectRecipient, EffectSpec,
};
use vizier_rules::Program;

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(CounterKind::PlusOnePlusOne),
            amount: CounterChangeAmount::Fixed(1),
            recipient: EffectRecipient::AttachedObject,
        }),
        EffectSpec::Conditional {
            condition:
                crate::EffectCondition::AttachedObjectCounterCountAfterChangeAtLeast {
                    counter: CounterKind::PlusOnePlusOne,
                    change: 1,
                    threshold,
                },
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Triggered
        || !matches!(
            effect.as_ref(),
            EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice
        )
        || spec
            .trigger
            .as_ref()
            .is_none_or(|trigger| trigger.subject != crate::TriggerSubject::AttachedObject)
    {
        return None;
    }

    Some(vizier_content_magic::attached_counter_threshold::program(
        *threshold,
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::lower;
    use crate::{
        AbilityKind, CounterChangeAmount, CounterKind, EffectCondition, EffectPrimitive,
        EffectRecipient, EffectSpec,
    };
    use vizier_rules::{ActionKind, Operation, ProposalKind, QueryKind};

    pub(crate) fn attached_counter_sequence_queries_attachment_then_proposes_and_sacrifices_source()
    {
        let spec = crate::AbilitySpec {
            kind: AbilityKind::Triggered,
            active_zones: Vec::new(),
            activation: None,
            additional_costs: Vec::new(),
            target_count_cost_increase: None,
            variable_mana_requirement: None,
            variable_mana_life_gain_bound: None,
            variable_maximum: None,
            variable_definition: None,
            targets: Vec::new(),
            mode_choice: None,
            trigger: Some(crate::TriggerSpec {
                event: crate::TriggerEventKind::AttackersDeclared,
                step: None,
                additional_events: Vec::new(),
                source_tap_condition: crate::SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: crate::TriggerControllerScope::Any,
                exclude_source: false,
                subject: crate::TriggerSubject::AttachedObject,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            resolution_payment: None,
            resolution_sacrifice: None,
            resolution_object_choice: None,
            resolution_objects: Vec::new(),
            resolution_mana_spend_restrictions: Vec::new(),
            effects: vec![
                EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
                    optional: false,
                    counter: Some(CounterKind::PlusOnePlusOne),
                    amount: CounterChangeAmount::Fixed(1),
                    recipient: EffectRecipient::AttachedObject,
                }),
                EffectSpec::Conditional {
                    condition: EffectCondition::AttachedObjectCounterCountAfterChangeAtLeast {
                        counter: CounterKind::PlusOnePlusOne,
                        change: 1,
                        threshold: 3,
                    },
                    effect: Box::new(EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice),
                    otherwise: None,
                },
            ],
            duration: None,
        };
        let program = lower(&spec).expect("attached counter threshold");
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Query {
                kind: QueryKind::ObjectReferenceCounterCount,
                ..
            }
        )));
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                ..
            }
        )));
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::If {
                then_operations,
                ..
            } if matches!(then_operations.as_slice(), [Operation::ApplyAction {
                kind: ActionKind::SacrificeObject,
                ..
            }])
        )));
    }
}
