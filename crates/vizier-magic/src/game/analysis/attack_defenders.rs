#![forbid(clippy::wildcard_enum_match_arm)]

use super::simulation_actions::Context;
use crate::state::{DefenderRef, ObjectReference};
use crate::{AnalysisHandle, AttackerDefender, SimulationError, SimulationTarget};
use vizier_core::ObjectId;

pub(super) fn export(
    context: &Context,
    choices: &[AttackerDefender],
) -> Result<Vec<(AnalysisHandle, SimulationTarget)>, SimulationError> {
    choices
        .iter()
        .map(|choice| {
            let target = match &choice.defender {
                DefenderRef::Player(player) => SimulationTarget::Player(*player),
                DefenderRef::Planeswalker(ObjectReference::Live(object))
                | DefenderRef::Battle(ObjectReference::Live(object)) => {
                    SimulationTarget::Card(context.bound_object(*object)?)
                }
                DefenderRef::Planeswalker(ObjectReference::LastKnown(_))
                | DefenderRef::Battle(ObjectReference::LastKnown(_)) => {
                    return Err(SimulationError::InvalidAction);
                }
            };
            Ok((context.bound_object(choice.attacker)?, target))
        })
        .collect()
}

pub(super) fn bind(
    choices: &[(AnalysisHandle, SimulationTarget)],
    object: impl Fn(AnalysisHandle) -> Result<ObjectId, SimulationError>,
) -> Result<Vec<AttackerDefender>, SimulationError> {
    choices
        .iter()
        .map(|(attacker, target)| {
            let defender = match target {
                SimulationTarget::Player(player) => DefenderRef::Player(*player),
                SimulationTarget::Card(handle) => {
                    DefenderRef::Planeswalker(ObjectReference::Live(object(*handle)?))
                }
            };
            Ok(AttackerDefender {
                attacker: object(*attacker)?,
                defender,
            })
        })
        .collect()
}
