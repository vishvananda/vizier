//! Bootstrap an observed cleanup choice through the real final priority pass.

use crate::state::{PhaseKind, StepKind, ZoneKind};
use crate::{MagicCommand, MagicEngine, MagicOutcome};

use super::{SimulationError, SimulationObservation};

pub(super) fn validate(observation: &SimulationObservation) -> Result<(), SimulationError> {
    let Some(choice) = &observation.cleanup else {
        return Ok(());
    };
    let hand = observation
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(choice.player))
        .ok_or(SimulationError::InvalidObservation)?;
    if choice.player != observation.viewer
        || choice.player != observation.timing.active_player
        || observation.timing.phase != PhaseKind::Ending
        || observation.timing.step != Some(StepKind::End)
        || observation.timing.passed.len() != 1
        || observation.timing.priority_holder.is_none()
        || observation.payment.is_some()
        || observation.combat.is_some()
        || !observation.stack.is_empty()
        || choice.minimum == 0
        || choice.minimum != choice.maximum
        || choice.maximum as usize > choice.candidates.len()
        || choice.candidates.len() != hand.count as usize
        || !choice.candidates.windows(2).all(|pair| pair[0] < pair[1])
        || choice
            .candidates
            .iter()
            .any(|handle| !hand.known.iter().any(|card| card.handle == *handle))
    {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(())
}

pub(super) fn replay(
    engine: &mut MagicEngine,
    target: &SimulationObservation,
) -> Result<(), SimulationError> {
    if target.cleanup.is_none() {
        return Ok(());
    }
    let player = engine
        .priority_holder()
        .ok_or(SimulationError::Construction)?;
    let outcome = super::simulation_stack_root::submit(engine, player, MagicCommand::PassPriority)?;
    if matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)) {
        Ok(())
    } else {
        Err(SimulationError::Construction)
    }
}
