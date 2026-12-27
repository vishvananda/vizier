//! Shared turn-state identity mapping, without advancing time or applying grants.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{PhaseGrant, ScheduledPart, TurnGrant, TurnMachineState, TurnScheduleExtras};
use std::collections::{BTreeMap, BTreeSet};

/// Root-owned bindings; visibility, ordering and admission belong to the caller.
pub trait TurnMapper<U, T, R> {
    type Turn: Ord;
    type Timestamp;
    type Reference;
    type Error;
    /// # Errors
    /// Rejects a missing or unauthorized turn binding.
    fn turn(&mut self, value: &U) -> Result<Self::Turn, Self::Error>;
    /// # Errors
    /// Rejects a missing or unauthorized timestamp binding.
    fn timestamp(&mut self, value: &T) -> Result<Self::Timestamp, Self::Error>;
    /// # Errors
    /// Rejects a missing or unauthorized source binding.
    fn reference(&mut self, value: &R) -> Result<Self::Reference, Self::Error>;
}

pub type MappedTurn<U, T, R, M> = TurnMachineState<
    <M as TurnMapper<U, T, R>>::Turn,
    <M as TurnMapper<U, T, R>>::Timestamp,
    <M as TurnMapper<U, T, R>>::Reference,
>;
pub type TurnMappingResult<U, T, R, M> =
    Result<MappedTurn<U, T, R, M>, TurnMapError<<M as TurnMapper<U, T, R>>::Error>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnMapError<E> {
    Binding(E),
    CollapsedSkippedParts,
}
impl<E> From<E> for TurnMapError<E> {
    fn from(error: E) -> Self {
        Self::Binding(error)
    }
}

impl<U, T, R> TurnMachineState<U, T, R> {
    /// Preserve current turn position, queues and skipped parts under new names.
    /// No grant is consumed and no phase or turn transition is replayed.
    /// The source is unchanged on failure; mutable binding tables need caller staging.
    /// # Errors
    /// Rejects failed bindings and merging distinct skipped turns.
    pub fn try_map_references<M: TurnMapper<U, T, R>>(
        &self,
        mapper: &mut M,
    ) -> TurnMappingResult<U, T, R, M> {
        let Self {
            turn,
            ordinal,
            started_at,
            player_turn_starts,
            player_upkeep_starts,
            previous_player_upkeep_starts,
            player,
            normal_turn_player,
            phase,
            step,
            step_ordinal,
            cleanup_iteration,
            past_second_main,
            schedule,
        } = self;
        let current = mapper.turn(turn)?;
        let started = mapper.timestamp(started_at)?;
        let mapped_schedule = if let Some(schedule) = schedule.as_deref() {
            let mut mapped_skips = BTreeSet::new();
            for part in &schedule.skipped {
                let part = match part {
                    ScheduledPart::Turn(value) => ScheduledPart::Turn(mapper.turn(value)?),
                    ScheduledPart::Phase(value) => ScheduledPart::Phase(*value),
                    ScheduledPart::Step(value) => ScheduledPart::Step(*value),
                };
                if !mapped_skips.insert(part) {
                    return Err(TurnMapError::CollapsedSkippedParts);
                }
            }
            let mut grant_mapped = |grant: &TurnGrant<R, T>| {
                let TurnGrant {
                    player,
                    source,
                    created_at,
                } = grant;
                Ok(TurnGrant {
                    player: *player,
                    source: source
                        .as_ref()
                        .map(|value| mapper.reference(value))
                        .transpose()?,
                    created_at: mapper.timestamp(created_at)?,
                })
            };
            let extras = TurnScheduleExtras {
                upcoming_turns: schedule
                    .upcoming_turns
                    .iter()
                    .map(&mut grant_mapped)
                    .collect::<Result<_, M::Error>>()?,
                turns_after_next: schedule
                    .turns_after_next
                    .iter()
                    .map(&mut grant_mapped)
                    .collect::<Result<_, M::Error>>()?,
                skipped: mapped_skips,
                extra_phases: schedule
                    .extra_phases
                    .iter()
                    .map(|grant| {
                        let PhaseGrant {
                            phase,
                            upkeep_only,
                            source,
                            created_at,
                        } = grant;
                        Ok(PhaseGrant {
                            phase: *phase,
                            upkeep_only: *upkeep_only,
                            source: mapper.reference(source)?,
                            created_at: mapper.timestamp(created_at)?,
                        })
                    })
                    .collect::<Result<_, M::Error>>()?,
                resume_phase: schedule.resume_phase,
                pending_skips: schedule.pending_skips.clone(),
                phase_upkeep_only: schedule.phase_upkeep_only,
                controls: schedule
                    .controls
                    .iter()
                    .map(|control| {
                        let crate::state::PlayerControl {
                            controller,
                            controlled,
                            span,
                            source,
                            active,
                        } = control;
                        Ok(crate::state::PlayerControl {
                            controller: *controller,
                            controlled: *controlled,
                            span: *span,
                            source: mapper.reference(source)?,
                            active: *active,
                        })
                    })
                    .collect::<Result<_, M::Error>>()?,
            };
            (!extras.is_empty()).then(|| Box::new(extras))
        } else {
            None
        };
        Ok(TurnMachineState {
            turn: current,
            ordinal: *ordinal,
            started_at: started,
            player_turn_starts: player_turn_starts
                .iter()
                .map(|(player, time)| Ok((*player, mapper.timestamp(time)?)))
                .collect::<Result<BTreeMap<_, _>, M::Error>>()?
                .into(),
            player_upkeep_starts: player_upkeep_starts
                .iter()
                .map(|(player, time)| Ok((*player, mapper.timestamp(time)?)))
                .collect::<Result<BTreeMap<_, _>, M::Error>>()?
                .into(),
            previous_player_upkeep_starts: previous_player_upkeep_starts
                .iter()
                .map(|(player, time)| Ok((*player, mapper.timestamp(time)?)))
                .collect::<Result<BTreeMap<_, _>, M::Error>>()?
                .into(),
            player: *player,
            normal_turn_player: *normal_turn_player,
            phase: *phase,
            step: *step,
            step_ordinal: *step_ordinal,
            cleanup_iteration: *cleanup_iteration,
            past_second_main: *past_second_main,
            schedule: mapped_schedule,
        })
    }
}

#[cfg(test)]
#[path = "entity_turn_mapping_tests.rs"]
mod tests;
