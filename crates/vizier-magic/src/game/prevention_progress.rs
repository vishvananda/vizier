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
            | crate::state::DamageInterception::EffectForObject { effect, .. }
            | crate::state::DamageInterception::EffectPart { effect, .. } => effect,
            crate::state::DamageInterception::DeclineForObject { .. }
            | crate::state::DamageInterception::CounterBacked { .. }
            | crate::state::DamageInterception::ShieldCounter { .. }
            | crate::state::DamageInterception::StaticAbility { .. }
            | crate::state::DamageInterception::StaticAbilityForOccurrence { .. }
            | crate::state::DamageInterception::StaticAbilityForAffected { .. } => {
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
                    before: Box::new(before.clone()),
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
        // An effect that prevented nothing keeps its state.
        if after == *before {
            continue;
        }
        mutations.push(MagicEventKind::EffectChanged {
            effect: *effect,
            before: Box::new(before.clone()),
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
                by: None,
            });
        }
    }
    for (effect, _) in &progress.effects {
        push_immediate_counter_rider(query, *effect, progress, &mut mutations)?;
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

fn prevented_by(
    progress: &DamagePreventionProgress,
    effect: EffectId,
) -> Result<CheckedI64, EngineFault> {
    progress
        .damage
        .prevention
        .iter()
        .filter_map(crate::state::DamagePrevention::shield)
        .filter(|result| result.effect == effect)
        .try_fold(CheckedI64::ZERO, |total, result| {
            total
                .checked_add(result.prevented)
                .map_err(|_| EngineFault::ProgramEvaluation)
        })
}

/// Put a +1/+1 counter on the protected permanent for each damage that this
/// effect prevented, immediately after the prevention (rule 615.5). A rider
/// that counts the damage itself adds what could not be prevented. The
/// change follows every counter change already planned for that permanent.
fn push_immediate_counter_rider(
    query: &RulesQuery<'_>,
    effect: EffectId,
    progress: &DamagePreventionProgress,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let Some(before) = query.effect(effect) else {
        return Ok(());
    };
    if !super::described::is_general(before) {
        return Ok(());
    }
    let Some(object) = super::described::counter_rider(query, before)? else {
        return Ok(());
    };
    let prevented = prevented_by(progress, effect)?
        .checked_add(super::described::unpreventable_amount(
            query,
            &progress.damage,
            before,
        )?)
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    if prevented <= CheckedI64::ZERO || query.object(object).is_none() {
        return Ok(());
    }
    let mut change = Vec::new();
    crate::game::source_counter::change_target(
        *query,
        &crate::state::TargetRef::Object(object),
        vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
        prevented.get(),
        &mut change,
    )?;
    for event in &mut change {
        if let MagicEventKind::ObjectCounterChanged {
            object,
            kind,
            before,
            after,
            ..
        } = event
            && let Some(planned) = mutations.iter().rev().find_map(|event| {
                if let MagicEventKind::ObjectCounterChanged {
                    object: previous,
                    kind: counter,
                    after,
                    ..
                } = event
                    && previous == object
                    && counter == kind
                {
                    Some(*after)
                } else {
                    None
                }
            })
        {
            let delta = after
                .checked_sub(*before)
                .map_err(|_| EngineFault::ProgramEvaluation)?;
            *before = planned;
            *after = planned
                .checked_add(delta)
                .map_err(|_| EngineFault::ProgramEvaluation)?;
        }
    }
    mutations.append(&mut change);
    Ok(())
}

fn push_counter_rider_progress(
    query: &RulesQuery<'_>,
    prevention: &EffectState,
    effect: EffectId,
    progress: &DamagePreventionProgress,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let prevented = prevented_by(progress, effect)?;
    // A general effect carries its rider itself; it has no end-step marker.
    if prevented <= CheckedI64::ZERO || super::described::is_general(prevention) {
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
        before: Box::new(marker_before.clone()),
        after: Box::new(marker_after),
    });
    Ok(())
}
