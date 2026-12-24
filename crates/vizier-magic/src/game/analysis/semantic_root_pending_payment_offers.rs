//! A fresh root must reproduce the current payment offers, not only its
//! announcement and earlier selected sources.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    AnalysisHandle, MagicEngine, PendingManaPaymentDecision, SemanticPendingPayment,
    SemanticReferenceGraph, SimulationError,
};
use vizier_core::ObjectId;

pub(super) fn validate(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    expected: &SemanticPendingPayment,
    pending: &PendingManaPaymentDecision,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let remaining = engine
        .pending_payment_requirements()
        .ok_or(Error::InvalidObservation)?
        .1;
    let available_sources: BTreeSet<_> = pending
        .sources
        .iter()
        .map(|source| {
            (
                source.source,
                source.ability_ordinal,
                source.mana_kind,
                source.sacrifice,
            )
        })
        .collect();
    let offered_sources: BTreeSet<_> = expected
        .offered_sources
        .iter()
        .map(|source| {
            let bound = bindings.get(&source.source).copied()?;
            let sacrifice = match source.sacrifice {
                Some(handle) => Some(bindings.get(&handle).copied()?),
                None => None,
            };
            Some((bound, source.ability_ordinal, source.mana_kind, sacrifice))
        })
        .collect::<Option<_>>()
        .ok_or(Error::InvalidObservation)?;
    let available_sacrifices: BTreeSet<_> = pending.sacrifices.iter().copied().collect();
    let offered_sacrifices: BTreeSet<_> = expected
        .offered_sacrifices
        .iter()
        .map(|handle| bindings.get(handle).copied())
        .collect::<Option<_>>()
        .ok_or(Error::InvalidObservation)?;
    let available_counters: BTreeSet<_> = pending
        .counters
        .iter()
        .map(|pick| (pick.object, pick.kind))
        .collect();
    let offered_counters: BTreeSet<_> = expected
        .offered_counters
        .iter()
        .map(|offer| Some((bindings.get(&offer.object).copied()?, offer.kind)))
        .collect::<Option<_>>()
        .ok_or(Error::InvalidObservation)?;
    if available_counters.len() != pending.counters.len()
        || offered_counters.len() != expected.offered_counters.len()
        || available_counters != offered_counters
    {
        return Err(Error::InvalidObservation);
    }
    if pending.cancelable != expected.cancelable
        || remaining != expected.remaining
        || available_sources.len() != pending.sources.len()
        || offered_sources.len() != expected.offered_sources.len()
        || available_sources != offered_sources
        || available_sacrifices.len() != pending.sacrifices.len()
        || offered_sacrifices.len() != expected.offered_sacrifices.len()
        || available_sacrifices != offered_sacrifices
        || engine.choosable_floating() != expected.choosable_floating
    {
        return Err(Error::InvalidObservation);
    }
    let handles = if pending.special_sources.is_empty() {
        BTreeMap::new()
    } else {
        super::super::super::effect_handles(engine)?
    };
    let available_special_sources: BTreeSet<_> = pending
        .special_sources
        .iter()
        .map(|effect| {
            let permission = crate::game::life_paid_mana::permission(engine, *effect)
                .ok_or(Error::InvalidObservation)?;
            let handle = handles
                .get(effect)
                .copied()
                .ok_or(Error::InvalidObservation)?;
            if !graph.effects.iter().any(|row| row.id == handle) {
                return Err(Error::InvalidObservation);
            }
            Ok((handle, permission.mana_kind))
        })
        .collect::<Result<_, SimulationError>>()?;
    let offered_special_sources: BTreeSet<_> = expected
        .offered_special_sources
        .iter()
        .map(|offer| (offer.effect, offer.mana_kind))
        .collect();
    if available_special_sources.len() != pending.special_sources.len()
        || offered_special_sources.len() != expected.offered_special_sources.len()
        || available_special_sources != offered_special_sources
    {
        return Err(Error::InvalidObservation);
    }
    Ok(())
}

/// Rebind only a current public effect with the native payment permission.
pub(super) fn special_subject(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    handle: crate::SemanticEffectHandle,
    player: vizier_core::PlayerId,
) -> Result<crate::game::in_flight::InFlightSubject, SimulationError> {
    use SimulationError as Error;
    if !graph.effects.iter().any(|effect| effect.id == handle) {
        return Err(Error::InvalidObservation);
    }
    let effect = super::super::super::effect_handles(engine)?
        .into_iter()
        .find_map(|(effect, bound)| (bound == handle).then_some(effect))
        .ok_or(Error::InvalidObservation)?;
    if crate::game::effect_action::payment_permission(engine, effect)
        .is_none_or(|permission| permission.controller != player)
    {
        return Err(Error::InvalidObservation);
    }
    Ok(crate::game::in_flight::InFlightSubject::SpecialAction(
        effect,
    ))
}
