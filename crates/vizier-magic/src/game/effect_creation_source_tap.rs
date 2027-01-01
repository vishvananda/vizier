//! Resolve durations that depend on the tap that paid an activation cost.
use super::{
    Duration, EffectId, EngineFault, MagicEventKind, ObjectReference, ProgramEffect, RulesQuery,
    RulesSource, StackAbilityState,
};

pub(super) fn push(
    engine: RulesQuery<'_>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    object: &ObjectReference,
    ability: &StackAbilityState,
    effect: ProgramEffect,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    if retained_duration(&effect).is_some_and(super::super::program_action::source_control_duration)
        && !super::source_control::admits(engine, object, ability, mutations)?
    {
        return Ok(());
    }
    if let Some(epoch) = ability.source_tap_epoch
        && retained_duration(&effect).is_some_and(super::super::program_action::source_tap_duration)
    {
        let ObjectReference::Live(source) = ability.source else {
            return Ok(());
        };
        let changes: Vec<_> = mutations
            .iter()
            .filter(|event| {
                matches!(event, MagicEventKind::PermanentChanged { object, .. }
                if *object == source)
            })
            .collect();
        // A preceding instruction of this resolution can start a new
        // interval by tapping the source (CR 611.2b).
        if changes.iter().any(|event| {
            matches!(event, MagicEventKind::PermanentChanged { before, after, .. }
            if !before.tapped && after.tapped)
        }) {
            let changes: Vec<_> = changes.into_iter().cloned().collect();
            return engine.with_staged_changes(
                &RulesSource::Object(object.clone()),
                crate::state::CauseRef::Event(ability.created_by),
                &changes,
                |query| {
                    let duration = super::effect_duration(
                        query,
                        vizier_rules::DurationKind::WhileSourceRemainsTapped,
                        &ability.source,
                        ability.controller,
                    );
                    if !query.duration_active(&duration) {
                        return Ok(());
                    }
                    push_with_schedule(query, effect_ids, object, ability, effect, mutations)
                },
            );
        }
        if changes.iter().any(|event| {
            matches!(event, MagicEventKind::PermanentChanged { before, after, .. }
            if before.tapped && !after.tapped)
        }) || !engine.duration_active(&Duration::WhileSourceRemainsTapped {
            source: ability.source.clone(),
            tap_state_epoch: epoch,
        }) {
            return Ok(());
        }
    }
    push_with_schedule(engine, effect_ids, object, ability, effect, mutations)
}

fn retained_duration(effect: &ProgramEffect) -> Option<&vizier_rules::DurationKind> {
    match effect {
        ProgramEffect::CreateContinuousEffect { duration, .. }
        | ProgramEffect::EntryContinuousEffect { duration, .. }
        | ProgramEffect::AttachmentContinuousEffect { duration, .. }
        | ProgramEffect::CreateReplacementEffect { duration, .. }
        | ProgramEffect::ReplaceNextGameLoss { duration, .. }
        | ProgramEffect::RestrictObjectUntap { duration, .. }
        | ProgramEffect::CreateRuleEffect { duration, .. }
        | ProgramEffect::CreateDelayedTriggeredAbility { duration, .. } => Some(duration),
        _ => None,
    }
}

fn push_with_schedule(
    engine: RulesQuery<'_>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    object: &ObjectReference,
    ability: &StackAbilityState,
    effect: ProgramEffect,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    if super::scheduled::push(engine, effect_ids, ability, &effect, mutations)? {
        return Ok(());
    }
    super::push_ordinary_created_effect(engine, effect_ids, object, ability, effect, mutations)
}
