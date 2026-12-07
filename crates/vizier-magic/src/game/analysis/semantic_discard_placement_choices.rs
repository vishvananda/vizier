//! Ordered subsets for chooser-visible Library of Leng placements.

use std::collections::BTreeSet;

use super::simulation_actions::Context;
use super::{SemanticDecisionKind, SimulationError};
use crate::{BoundedDecisionChoices, MagicCommand};

pub(super) fn answers(
    context: &Context,
    limit: usize,
) -> Result<BoundedDecisionChoices<SemanticDecisionKind>, SimulationError> {
    let request = context
        .view
        .discard_placement
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if request.authority != context.view.viewer
        || request.cards.is_empty()
        || request.cards.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
    {
        return Err(SimulationError::UnsupportedProfile);
    }
    let mut cards = request
        .cards
        .iter()
        .map(|handle| context.handle(*handle))
        .collect::<Result<Vec<_>, _>>()?;
    cards.sort_unstable();
    if cards.iter().copied().collect::<BTreeSet<_>>().len() != cards.len() {
        return Err(SimulationError::InvalidAction);
    }
    let mut choices = Vec::new();
    let complete =
        super::simulation_choice_actions::ordered(&cards, 0, cards.len(), limit, |cards| {
            choices.push(SemanticDecisionKind::DiscardPlacement(cards));
        });
    Ok(BoundedDecisionChoices { choices, complete })
}

pub(super) fn command(
    context: &Context,
    cards: &[crate::AnalysisHandle],
) -> Result<MagicCommand, SimulationError> {
    let request = context
        .view
        .discard_placement
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if request.authority != context.view.viewer
        || cards.len() > request.cards.len()
        || cards.iter().copied().collect::<BTreeSet<_>>().len() != cards.len()
    {
        return Err(SimulationError::InvalidAction);
    }
    let offered = request
        .cards
        .iter()
        .map(|visible| context.handle(*visible))
        .collect::<Result<BTreeSet<_>, _>>()?;
    if !cards.iter().all(|handle| offered.contains(handle)) {
        return Err(SimulationError::InvalidAction);
    }
    let objects = cards
        .iter()
        .map(|handle| context.object(*handle))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(MagicCommand::ChooseDiscardPlacement {
        decision_id: request.id,
        decision_revision: request.revision,
        library_top: objects,
    })
}
