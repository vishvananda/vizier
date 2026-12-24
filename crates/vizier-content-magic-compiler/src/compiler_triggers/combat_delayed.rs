use crate::{
    AbilityAst, EffectSpec, TriggerControllerScope, TriggerEffect, TriggerEventKind, TriggerPlayer,
};

pub(crate) fn source_attacks_schedule_sacrifice() -> AbilityAst {
    source_combat_schedule_sacrifice(TriggerEventKind::AttackersDeclared, Vec::new())
}

pub(crate) fn source_combat_schedule_sacrifice(
    event: TriggerEventKind,
    additional_events: Vec<TriggerEventKind>,
) -> AbilityAst {
    let mut trigger = super::source_attack_draw::source_attack_trigger();
    trigger.event = event;
    trigger.additional_events = additional_events;
    trigger.controller_scope = TriggerControllerScope::Any;
    crate::ability_spec::trigger_ast(
        trigger,
        vec![EffectSpec::ScheduleEffect {
            boundary: vizier_rules::ScheduleBoundaryKind::any(
                vizier_rules::ScheduleStep::EndOfCombat,
            ),
            unless_paid: None,
            effect: crate::ScheduledPayload::CapturedObject {
                subject: crate::EffectRecipient::Source,
                action: crate::ScheduledObjectAction::SacrificeByAbilityController,
            },
        }],
    )
}

pub(crate) fn is_source_sacrifice_damage_pair(
    effects: &[EffectSpec],
) -> Option<(vizier_rules::ScheduleBoundaryKind, i64)> {
    let [
        EffectSpec::ScheduleEffect {
            unless_paid: None,
            boundary,
            effect: crate::ScheduledPayload::Resolve(effect),
        },
        EffectSpec::ScheduleEffect {
            boundary: sacrifice_boundary,
            unless_paid: None,
            effect:
                crate::ScheduledPayload::CapturedObject {
                    subject: crate::EffectRecipient::Source,
                    action: crate::ScheduledObjectAction::SacrificeByAbilityController,
                },
        },
    ] = effects
    else {
        return None;
    };
    if boundary != sacrifice_boundary {
        return None;
    }
    let EffectSpec::TriggerPlayerChange {
        effect:
            TriggerEffect::DealDamage {
                player: TriggerPlayer::AbilityController,
                amount,
            },
    } = effect.as_ref()
    else {
        return None;
    };
    (*amount > 0).then_some((*boundary, *amount))
}
