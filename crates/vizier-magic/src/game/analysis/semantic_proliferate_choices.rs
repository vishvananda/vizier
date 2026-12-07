//! Any subset of the current mixed prompt, with canonical handles and explicit bounds.
use super::simulation_actions::Context;
use super::{SemanticDecisionKind, SimulationError};
use crate::{AnalysisHandle, BoundedDecisionChoices, MagicCommand};
use std::collections::BTreeSet;
use vizier_core::PlayerId;

pub(super) fn answers(
    context: &Context,
    limit: usize,
) -> Result<BoundedDecisionChoices<SemanticDecisionKind>, SimulationError> {
    let request = context
        .view
        .proliferate
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if request.authority != context.view.viewer {
        return Err(SimulationError::InvalidAction);
    }
    let mut objects = request
        .objects
        .iter()
        .map(|h| context.handle(*h))
        .collect::<Result<Vec<_>, _>>()?;
    let mut players = request.players.clone();
    objects.sort();
    players.sort();
    let count = objects
        .len()
        .checked_add(players.len())
        .ok_or(SimulationError::WorkBudget)?;
    if count > crate::MAX_ENUMERATED_OBJECT_POSITIONS
        || limit > crate::MAX_ENUMERATED_DECISION_CHOICES
    {
        return Err(SimulationError::WorkBudget);
    }
    if objects.iter().collect::<BTreeSet<_>>().len() != objects.len()
        || players.iter().collect::<BTreeSet<_>>().len() != players.len()
    {
        return Err(SimulationError::InvalidObservation);
    }
    let mut indices = crate::game::decision_indices::prefix(
        crate::game::decision_indices::Shape {
            count,
            minimum: 0,
            maximum: count,
            ordered: false,
            repeated: false,
        },
        limit + 1,
    );
    let complete = indices.len() <= limit;
    indices.truncate(limit);
    Ok(BoundedDecisionChoices {
        complete,
        choices: indices
            .into_iter()
            .map(|indices| {
                let chosen_objects = indices
                    .iter()
                    .filter_map(|i| objects.get(*i).copied())
                    .collect();
                let chosen_players = indices
                    .iter()
                    .filter_map(|i| {
                        i.checked_sub(objects.len())
                            .and_then(|i| players.get(i).copied())
                    })
                    .collect();
                SemanticDecisionKind::Proliferate {
                    objects: chosen_objects,
                    players: chosen_players,
                }
            })
            .collect(),
    })
}

pub(super) fn command(
    context: &Context,
    actor: PlayerId,
    objects: &[AnalysisHandle],
    players: &[PlayerId],
) -> Result<MagicCommand, SimulationError> {
    let request = context
        .view
        .proliferate
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    let offered = request
        .objects
        .iter()
        .map(|h| context.handle(*h))
        .collect::<Result<Vec<_>, _>>()?;
    if actor != request.authority
        || objects.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS
        || objects.iter().collect::<BTreeSet<_>>().len() != objects.len()
        || players.iter().collect::<BTreeSet<_>>().len() != players.len()
        || !objects.iter().all(|h| offered.contains(h))
        || !players.iter().all(|p| request.players.contains(p))
    {
        return Err(SimulationError::InvalidAction);
    }
    Ok(MagicCommand::ChooseProliferate {
        decision_id: request.id,
        decision_revision: request.revision,
        objects: objects
            .iter()
            .map(|h| context.object(*h))
            .collect::<Result<_, _>>()?,
        players: players.to_vec(),
    })
}
