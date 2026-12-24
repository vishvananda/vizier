//! Typed answers for recipient-visible program value prompts.

use super::simulation_actions::Context;
use super::{SemanticDecisionKind, SimulationError};
use crate::state::DecisionValue;
use crate::{BoundedDecisionChoices, MagicCommand};

pub(super) fn answers(
    context: &Context,
    limit: usize,
) -> Result<BoundedDecisionChoices<SemanticDecisionKind>, SimulationError> {
    let request = context
        .view
        .value_choice
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if request.authority != context.view.viewer || request.candidates.is_empty() {
        return Err(SimulationError::UnsupportedProfile);
    }
    if request.candidates.as_slice() != [DecisionValue::Bool(false), DecisionValue::Bool(true)] {
        return Ok(BoundedDecisionChoices {
            choices: request
                .candidates
                .iter()
                .copied()
                .take(limit)
                .map(SemanticDecisionKind::Scalar)
                .collect(),
            complete: limit >= request.candidates.len(),
        });
    }
    Ok(BoundedDecisionChoices {
        choices: [false, true]
            .into_iter()
            .take(limit)
            .map(SemanticDecisionKind::Boolean)
            .collect(),
        complete: limit >= 2,
    })
}

pub(super) fn command(context: &Context, value: bool) -> Result<MagicCommand, SimulationError> {
    command_value(context, DecisionValue::Bool(value))
}

pub(super) fn command_value(
    context: &Context,
    value: DecisionValue,
) -> Result<MagicCommand, SimulationError> {
    let request = context
        .view
        .value_choice
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    // A card name question lists no candidate: every card name is its domain,
    // and the engine checks the named one (rules 201.3 and 201.4).
    let named = matches!(value, DecisionValue::CardName(_)) && request.candidates.is_empty();
    if request.authority != context.view.viewer || !(named || request.candidates.contains(&value)) {
        return Err(SimulationError::InvalidAction);
    }
    Ok(MagicCommand::ChooseValue {
        decision_id: request.id,
        decision_revision: request.revision,
        value,
    })
}
