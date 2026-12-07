//! Recipient-bound replacement answers, including the production decline.

use std::collections::BTreeSet;

use super::semantic_choices::{SemanticDecisionAnswer, SemanticDecisionKind};
use super::simulation_actions::Context;
use super::{SimulationError, simulation_prompt_actions};
use crate::{BoundedDecisionChoices, MagicCommand};

pub(super) fn answers(
    context: &Context,
    limit: usize,
) -> Result<BoundedDecisionChoices<SemanticDecisionKind>, SimulationError> {
    simulation_prompt_actions::one_prompt(&context.view)?;
    let request = context
        .view
        .replacement
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if request.authority != context.view.viewer || request.options.is_empty() {
        return Err(SimulationError::InvalidAction);
    }
    if request.options.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(SimulationError::WorkBudget);
    }
    if request.death_order() {
        return Ok(BoundedDecisionChoices {
            choices: request
                .options
                .iter()
                .take(limit)
                .map(|option| SemanticDecisionKind::DeathReplacement(option.id))
                .collect(),
            complete: limit >= request.options.len(),
        });
    }
    let mut offered = request
        .options
        .iter()
        .map(|option| {
            if option.id == 0 {
                return Err(SimulationError::InvalidAction);
            }
            context.handle(option.source.ok_or(SimulationError::UnsupportedProfile)?)
        })
        .collect::<Result<Vec<_>, _>>()?;
    if offered.iter().copied().collect::<BTreeSet<_>>().len() != offered.len() {
        return Err(SimulationError::UnsupportedProfile);
    }
    offered.sort_unstable();
    let decline = usize::from(!request.mandatory_order());
    let total = offered.len() + decline;
    let mut choices = Vec::with_capacity(limit.min(total));
    if decline == 1 && limit > 0 {
        choices.push(SemanticDecisionKind::DeclineReplacement);
    }
    choices.extend(
        offered
            .into_iter()
            .take(limit.saturating_sub(decline))
            .map(SemanticDecisionKind::Replacement),
    );
    Ok(BoundedDecisionChoices {
        choices,
        complete: limit >= total,
    })
}

pub(super) fn command(
    context: &Context,
    answer: &SemanticDecisionAnswer,
) -> Result<MagicCommand, SimulationError> {
    simulation_prompt_actions::one_prompt(&context.view)?;
    let request = context
        .view
        .replacement
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if request.authority != answer.player {
        return Err(SimulationError::InvalidAction);
    }
    let option = match &answer.kind {
        SemanticDecisionKind::DeclineReplacement if !request.mandatory_order() => 0,
        SemanticDecisionKind::DeathReplacement(id)
            if request.death_order() && request.options.iter().any(|option| option.id == *id) =>
        {
            *id
        }
        SemanticDecisionKind::Replacement(source) if !request.death_order() => {
            let matches = request
                .options
                .iter()
                .filter_map(|option| option.source.map(|handle| (option.id, handle)))
                .map(|(id, handle)| Ok((id, context.handle(handle)?)))
                .collect::<Result<Vec<_>, SimulationError>>()?;
            let mut ids = matches
                .into_iter()
                .filter_map(|(id, handle)| (handle == *source).then_some(id));
            let id = ids.next().ok_or(SimulationError::InvalidAction)?;
            if ids.next().is_some() {
                return Err(SimulationError::UnsupportedProfile);
            }
            id
        }
        _ => return Err(SimulationError::InvalidAction),
    };
    Ok(MagicCommand::ChooseReplacement {
        decision_id: request.id,
        decision_revision: request.revision,
        option,
    })
}
