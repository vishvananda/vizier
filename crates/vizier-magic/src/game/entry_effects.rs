//! Continuous effects that begin with the arrival of a moved object (rules
//! 611.2e and 614.12).
//!
//! The effect is created before the zone change, on the incarnation that the
//! change makes. The arrival, the entry triggers and the rules that read the
//! entering permanent then see it. An object that does not arrive as a
//! permanent gets no effect (rule 400.7).

use vizier_core::ObjectId;

use super::EngineFault;
use super::effect_creation::{ContinuousEffectContext, ContinuousEffectRequest};
use super::evaluator::{ProgramCapture, ProgramCaptureValue};
use super::query::RulesQuery;
use crate::state::{
    CauseRef, EffectId, EffectKind, EffectState, EvaluatedZoneMove, MagicEventKind,
    ObjectReference, ObjectRole, ResolutionMutation, RuleTag, RulesSource, TargetRef, Timestamp,
    ZoneChangeRequest, ZoneDestination,
};

const RULE: RuleTag = RuleTag(611_200);

/// Plan the effect for one moved object. The move is planned separately.
pub(super) fn plan(
    engine: RulesQuery<'_>,
    context: ContinuousEffectContext<'_>,
    movement: &EvaluatedZoneMove,
    request: &ContinuousEffectRequest<'_>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    arrivals: &mut Vec<EffectState>,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let Some(arrival) = super::zone_move::plan_evaluated(engine, movement)? else {
        return Ok(());
    };
    let TargetRef::Object(departing) = movement.target else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let batch = engine.proposed_move(&arrival)?;
    let Some(successor) = batch
        .transitions
        .first()
        .and_then(|transition| transition.successors.first())
        .filter(|successor| matches!(successor.object.role, ObjectRole::Permanent(_)))
        .map(|successor| successor.object.id)
    else {
        return Ok(());
    };
    let captures = arrived(request.captures, departing, successor);
    let first = mutations.len();
    engine.with_staged_changes(
        &RulesSource::Rule(RULE),
        CauseRef::Rule(RULE),
        &[MagicEventKind::ZoneChanged(batch)],
        |preview| {
            super::effect_creation::push_continuous_effect(
                preview,
                effect_ids,
                context,
                &ContinuousEffectRequest {
                    ability: request.ability,
                    resolution: request.resolution,
                    duration: request.duration.clone(),
                    captures: &captures,
                },
                mutations,
            )
        },
    )?;
    arrivals.extend(mutations[first..].iter().filter_map(|event| {
        if let MagicEventKind::EffectCreated(effect) = event {
            Some((**effect).clone())
        } else {
            None
        }
    }));
    Ok(())
}

/// An entry that waited for an answer commits effects that its plan made where
/// the arrival was staged, which is later than the game now is. Such an effect
/// takes the time of the game (rule 613.7). A plan that commits at once keeps
/// its times, so this changes no order there.
pub(super) fn made_by_now(mutations: &mut [ResolutionMutation], now: Timestamp) {
    for mutation in mutations {
        let ResolutionMutation::Events(events) = mutation else {
            continue;
        };
        for event in events {
            let MagicEventKind::EffectCreated(effect) = event else {
                continue;
            };
            if effect.created_at <= now {
                continue;
            }
            effect.created_at = now;
            if let EffectKind::Continuous(continuous) = &mut effect.kind {
                for part in &mut continuous.parts {
                    part.timestamp = now;
                }
            }
        }
    }
}

/// The captured values, with the moved object replaced by its arrival.
fn arrived(
    captures: &[ProgramCapture],
    departing: ObjectId,
    successor: ObjectId,
) -> Vec<ProgramCapture> {
    let mut captures = captures.to_vec();
    for capture in &mut captures {
        if let ProgramCaptureValue::Target(TargetRef::Object(object))
        | ProgramCaptureValue::Object(ObjectReference::Live(object)) = &mut capture.value
            && *object == departing
        {
            *object = successor;
        }
    }
    captures
}

/// Read the rules as they apply to the objects that enter with these effects
/// (rule 614.12).
pub(super) fn with_arrivals<T>(
    engine: RulesQuery<'_>,
    arrivals: &[EffectState],
    read: impl FnOnce(RulesQuery<'_>) -> Result<T, EngineFault>,
) -> Result<T, EngineFault> {
    if arrivals.is_empty() {
        return read(engine);
    }
    // Only this preview holds the effects, so it gives them free identities
    // and needs none of the other planned effects.
    let staged: Vec<_> = arrivals
        .iter()
        .zip(engine.next_effect_ids(arrivals.len())?)
        .map(|(effect, id)| {
            let mut effect = effect.clone();
            effect.id = id;
            MagicEventKind::EffectCreated(Box::new(effect))
        })
        .collect();
    engine.with_staged_changes(
        &RulesSource::Rule(RULE),
        CauseRef::Rule(RULE),
        &staged,
        read,
    )
}

/// The move of one object, as the arrival effects present it.
pub(super) fn plan_move(
    engine: RulesQuery<'_>,
    arrivals: &[EffectState],
    movement: &EvaluatedZoneMove,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let now = engine.next_timestamp();
    let mut request = with_arrivals(engine, arrivals, |engine| {
        super::zone_move::plan_evaluated(engine, movement)
    })?;
    if let Some(request) = &mut request {
        entering_at(request, now);
    }
    Ok(request)
}

/// The moves of a set, as the arrival effects present them.
pub(super) fn plan_batch(
    engine: RulesQuery<'_>,
    arrivals: &[EffectState],
    moves: Vec<EvaluatedZoneMove>,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let now = engine.next_timestamp();
    let mut requests = with_arrivals(engine, arrivals, |engine| {
        super::zone_move::plan_batch(engine, moves)
    })?;
    for request in &mut requests {
        entering_at(request, now);
    }
    Ok(requests)
}

/// A move that was planned where the arrival effects are staged has the time
/// of that preview, which is one later for each effect. The move commits at
/// the time of the plan, and a permanent cannot enter after it (rule 613.7d).
pub(super) fn entering_at(request: &mut ZoneChangeRequest, now: Timestamp) {
    if let ZoneDestination::Move { role, .. } = &mut request.destination
        && let ObjectRole::Permanent(permanent) = role.as_mut()
    {
        permanent.controlled_since = now;
        permanent.tap_state_epoch = now;
        permanent.battlefield_timestamp = now;
    }
}
