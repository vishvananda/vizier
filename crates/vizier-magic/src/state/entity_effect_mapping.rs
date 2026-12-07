//! Structural effect mapping; production reducers/evaluators remain the rules owners.
//! Callers establish visibility, bounds, pinned content and local identity validity.
use super::{
    AffectedSetPolicy, ContinuousEffect, EffectKind, EffectMappingResult, EffectState,
    PartAffectedSet, ScheduledEffect,
};

impl<I, G, F, S, T, D, K, V> EffectState<I, G, F, S, T, D, K, V> {
    /// Rebind an occurrence without evaluating it, replaying its cause or renewing it.
    /// Scope is mapped together because flow identities are local to a game.
    ///
    /// # Errors
    /// Returns the first mapping error, leaving this effect unchanged.
    pub fn try_map_parts<I2, G2, F2, S2, T2, D2, K2, V2, X>(
        &self,
        mut identity: impl FnMut(&I, &G, &Option<F>) -> Result<(I2, G2, Option<F2>), X>,
        mut source: impl FnMut(&S) -> Result<S2, X>,
        mut timestamp: impl FnMut(&T) -> Result<T2, X>,
        mut duration: impl FnMut(&D) -> Result<D2, X>,
        mut kind: impl FnMut(&K) -> Result<K2, X>,
        mut value: impl FnMut(&V) -> Result<V2, X>,
    ) -> EffectMappingResult<I2, G2, F2, S2, T2, D2, K2, V2, X> {
        let (id, game, flow) = identity(&self.id, &self.game, &self.flow)?;
        Ok(EffectState {
            id,
            game,
            flow,
            source: source(&self.source)?,
            controller: self.controller,
            created_at: timestamp(&self.created_at)?,
            duration: duration(&self.duration)?,
            program: self.program,
            kind: kind(&self.kind)?,
            captured: self
                .captured
                .iter()
                .map(&mut value)
                .collect::<Result<_, _>>()?,
        })
    }
}

impl<O, T, I, E> EffectKind<O, T, I, E> {
    /// Preserve all effect families, mapping only identity-bearing fields.
    ///
    /// # Errors
    /// Propagates an object, timestamp, dependency or event binding failure.
    pub fn try_map_references<O2, T2, I2, E2, X>(
        &self,
        mut object: impl FnMut(&O) -> Result<O2, X>,
        mut timestamp: impl FnMut(&T) -> Result<T2, X>,
        mut effect: impl FnMut(&I) -> Result<I2, X>,
        mut event: impl FnMut(&E) -> Result<E2, X>,
    ) -> Result<EffectKind<O2, T2, I2, E2>, X> {
        Ok(match self {
            Self::Continuous(value) => EffectKind::Continuous(value.try_map_references(
                &mut object,
                &mut timestamp,
                &mut effect,
            )?),
            Self::Replacement(value) => EffectKind::Replacement(value.clone()),
            Self::Prevention(value) => EffectKind::Prevention(value.clone()),
            Self::Query(value) => EffectKind::Query(*value),
            Self::DelayedTrigger(value) => EffectKind::DelayedTrigger(*value),
            Self::Scheduled(value) => EffectKind::Scheduled(ScheduledEffect {
                operation: value.operation,
                event_kind: value.event_kind,
                armed_at: event(&value.armed_at)?,
                tracked: value
                    .tracked
                    .iter()
                    .map(&mut object)
                    .collect::<Result<_, _>>()?,
            }),
        })
    }
}

impl<O, T, I> ContinuousEffect<O, T, I> {
    /// Rebind recipients, timestamps and dependencies while retaining part grouping.
    ///
    /// # Errors
    /// Propagates a binding failure without mutating this effect.
    pub fn try_map_references<O2, T2, I2, X>(
        &self,
        mut object: impl FnMut(&O) -> Result<O2, X>,
        mut timestamp: impl FnMut(&T) -> Result<T2, X>,
        mut effect: impl FnMut(&I) -> Result<I2, X>,
    ) -> Result<ContinuousEffect<O2, T2, I2>, X> {
        Ok(ContinuousEffect {
            affected: self.affected.try_map_references(&mut object)?,
            duration_conditions: self.duration_conditions.clone(),
            parts: self
                .parts
                .iter()
                .map(|part| part.try_map_references(&mut timestamp, &mut effect))
                .collect::<Result<_, _>>()?,
        })
    }
}

impl<O> AffectedSetPolicy<O> {
    /// Keep dynamic, locked, successor-tracking and per-part policies distinct.
    ///
    /// # Errors
    /// Propagates a recipient binding failure.
    pub fn try_map_references<O2, X>(
        &self,
        mut object: impl FnMut(&O) -> Result<O2, X>,
    ) -> Result<AffectedSetPolicy<O2>, X> {
        Ok(match self {
            Self::Dynamic(selector) => AffectedSetPolicy::Dynamic(*selector),
            Self::Locked(objects) => AffectedSetPolicy::Locked(
                objects.iter().map(&mut object).collect::<Result<_, _>>()?,
            ),
            Self::LockedSpellToPermanent(objects) => AffectedSetPolicy::LockedSpellToPermanent(
                objects.iter().map(&mut object).collect::<Result<_, _>>()?,
            ),
            Self::PerPart(parts) => AffectedSetPolicy::PerPart(
                parts
                    .iter()
                    .map(|part| {
                        Ok(PartAffectedSet {
                            part: part.part,
                            objects: part
                                .objects
                                .iter()
                                .map(&mut object)
                                .collect::<Result<_, X>>()?,
                        })
                    })
                    .collect::<Result<_, X>>()?,
            ),
        })
    }
}

#[cfg(test)]
#[path = "entity_effect_mapping_tests.rs"]
mod tests;
