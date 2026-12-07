//! Outside-game choices are keyed by definition for search, never by the
//! engine's physical component allocator. Duplicate definitions are one
//! rules-equivalent answer; the host's visible choice retains exact identity.

use super::simulation_actions::Context;
use super::{SemanticDecisionKind, SimulationError};
use crate::{BoundedDecisionChoices, MagicCommand};
use vizier_content_magic::CardDefId;

pub(super) fn answers(
    context: &Context,
    limit: usize,
) -> Result<BoundedDecisionChoices<SemanticDecisionKind>, SimulationError> {
    let request = context
        .view
        .component
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if request.authority != context.view.viewer
        || request.cancelable
        || request.candidates.is_empty()
    {
        return Err(SimulationError::InvalidAction);
    }
    let mut definitions = request
        .candidates
        .iter()
        .map(|candidate| candidate.definition)
        .collect::<Vec<_>>();
    definitions.sort_unstable();
    definitions.dedup();
    let complete = definitions.len() <= limit;
    Ok(BoundedDecisionChoices {
        choices: definitions
            .into_iter()
            .take(limit)
            .map(SemanticDecisionKind::Component)
            .collect(),
        complete,
    })
}

pub(super) fn command(
    context: &Context,
    definition: CardDefId,
) -> Result<MagicCommand, SimulationError> {
    let request = context
        .view
        .component
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if request.authority != context.view.viewer || request.cancelable {
        return Err(SimulationError::InvalidAction);
    }
    let component = request
        .candidates
        .iter()
        .find_map(|candidate| {
            (candidate.definition == definition).then_some(match candidate.component {
                crate::VisibleComponentId::Host(component) => Ok(component),
                crate::VisibleComponentId::Recipient(_) => Err(SimulationError::InvalidAction),
            })
        })
        .ok_or(SimulationError::InvalidAction)?;
    Ok(MagicCommand::ChooseComponent {
        decision_id: request.id,
        decision_revision: request.revision,
        component: component?,
    })
}
