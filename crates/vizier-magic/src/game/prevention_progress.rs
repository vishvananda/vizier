//! Materialize only the still-live consequences of already applied prevention.

use super::{EngineFault, RulesQuery};
use crate::state::{
    DamageEffectRemainder, DamagePreventionProgress, DamageRecipient, EffectId, EffectKind,
    EffectState, MagicEventKind, ObjectRole, TypedValue,
};
use vizier_core::CheckedI64;

pub(super) fn refresh(
    query: &RulesQuery<'_>,
    progress: &mut DamagePreventionProgress,
) -> Result<(), EngineFault> {
    for assignment in &mut progress.damage.assignments {
        query
            .resume_information_reference(&mut assignment.source)
            .ok_or(EngineFault::InvalidInFlightSource)?;
        assignment.recipients.retain(|recipient| {
            match recipient {
            DamageRecipient::Player { player, .. } => query.player_is_playing(*player),
            DamageRecipient::Object { object, .. } => query.object(*object).is_some_and(|value| {
                matches!(&value.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
            }),
        }
        });
    }
    progress
        .damage
        .assignments
        .retain(|assignment| !assignment.recipients.is_empty());
    Ok(())
}

pub(super) fn retain_effects(
    progress: &mut DamagePreventionProgress,
    mutations: &mut Vec<MagicEventKind>,
    selected: crate::state::DamageInterception,
) -> Result<(), EngineFault> {
    if mutations.len() > 1 {
        return Err(EngineFault::ProgramEvaluation);
    }
    for mutation in mutations.drain(..) {
        let (effect, remainder) = match mutation {
            MagicEventKind::EffectRemoved { effect, .. } => {
                (effect, DamageEffectRemainder::Removed)
            }
            MagicEventKind::EffectChanged { effect, after, .. } => (
                effect,
                match after.kind {
                    EffectKind::Prevention(value) => {
                        DamageEffectRemainder::PreventionShield(value.shield)
                    }
                    EffectKind::Replacement(value) => DamageEffectRemainder::ReplacementAmount(
                        value.remaining.ok_or(EngineFault::ProgramEvaluation)?,
                    ),
                    _ => return Err(EngineFault::ProgramEvaluation),
                },
            ),
            _ => return Err(EngineFault::ProgramEvaluation),
        };
        let selected_effect = match selected {
            crate::state::DamageInterception::Effect(effect)
            | crate::state::DamageInterception::EffectForObject { effect, .. } => effect,
            crate::state::DamageInterception::DeclineForObject { .. }
            | crate::state::DamageInterception::CounterBacked { .. }
            | crate::state::DamageInterception::StaticAbility { .. }
            | crate::state::DamageInterception::StaticAbilityForOccurrence { .. } => {
                return Err(EngineFault::ProgramEvaluation);
            }
        };
        if selected_effect != effect
            || progress.consumed.contains(&selected)
            || progress
                .consumed
                .contains(&crate::state::DamageInterception::Effect(effect))
        {
            return Err(EngineFault::ProgramEvaluation);
        }
        // A source-scoped application still consumes the one underlying shield.
        progress
            .consumed
            .insert(crate::state::DamageInterception::Effect(effect));
        progress.effects.push((effect, remainder));
    }
    Ok(())
}

pub(super) fn finish(
    query: &RulesQuery<'_>,
    progress: &DamagePreventionProgress,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut mutations = Vec::new();
    for (effect, remainder) in &progress.effects {
        let Some(before) = query.effect(*effect) else {
            // Departure cleanup already removed this effect. Its prevention is
            // retained, but it cannot be consumed a second time.
            continue;
        };
        let mut after = before.clone();
        match (remainder, &mut after.kind) {
            (DamageEffectRemainder::Removed, _) => {
                push_counter_rider_progress(query, before, *effect, progress, &mut mutations)?;
                mutations.push(MagicEventKind::EffectRemoved {
                    effect: *effect,
                    before: before.clone(),
                });
                continue;
            }
            (DamageEffectRemainder::PreventionShield(amount), EffectKind::Prevention(value)) => {
                value.shield = *amount;
                push_counter_rider_progress(query, before, *effect, progress, &mut mutations)?;
            }
            (DamageEffectRemainder::ReplacementAmount(amount), EffectKind::Replacement(value)) => {
                value.remaining = Some(*amount);
            }
            _ => return Err(EngineFault::InvalidInFlightCursor),
        }
        mutations.push(MagicEventKind::EffectChanged {
            effect: *effect,
            before: before.clone(),
            after: Box::new(after),
        });
    }
    for ((object, kind), (before, after)) in &progress.counter_changes {
        let Some(value) = query.object(*object) else {
            continue;
        };
        if value
            .counters
            .get(kind)
            .copied()
            .unwrap_or(vizier_core::CheckedI64::ZERO)
            != *before
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if before != after {
            mutations.push(MagicEventKind::ObjectCounterChanged {
                object: *object,
                kind: *kind,
                before: *before,
                after: *after,
            });
        }
    }
    for (player, amount) in &progress.life_gains {
        if query.player_is_playing(*player)
            && let Some(mutation) =
                crate::game::effect_creation::life_change_mutation(query, *player, amount.get())?
        {
            mutations.push(mutation);
        }
    }
    Ok(mutations)
}

fn push_counter_rider_progress(
    query: &RulesQuery<'_>,
    prevention: &EffectState,
    effect: EffectId,
    progress: &DamagePreventionProgress,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let prevented = progress
        .damage
        .prevention
        .iter()
        .filter_map(crate::state::DamagePrevention::shield)
        .filter(|result| result.effect == effect)
        .try_fold(CheckedI64::ZERO, |total, result| {
            total
                .checked_add(result.prevented)
                .map_err(|_| EngineFault::ProgramEvaluation)
        })?;
    if prevented <= CheckedI64::ZERO {
        return Ok(());
    }
    let Some((marker_id, marker_before)) = super::counter_rider_marker(*query, prevention) else {
        return Ok(());
    };
    let mut marker_after = marker_before.clone();
    let Some(TypedValue::Integer(total)) = marker_after.captured.get_mut(1) else {
        return Err(EngineFault::ProgramEvaluation);
    };
    *total = total
        .checked_add(prevented)
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    mutations.push(MagicEventKind::EffectChanged {
        effect: marker_id,
        before: marker_before.clone(),
        after: Box::new(marker_after),
    });
    Ok(())
}
