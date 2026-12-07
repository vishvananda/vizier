//! Bind explicit scalar choices to their current typed prompt, without search.
use super::simulation_actions::Context;
use crate::{MagicCommand, SimulationActionKind as Kind, SimulationError};

pub(super) fn kind(context: &Context, command: &MagicCommand) -> Result<Kind, SimulationError> {
    Ok(match command {
        MagicCommand::ChooseValue { value, .. } => Kind::ChooseScalar(*value),
        MagicCommand::ChooseTappedState { tapped, .. } => Kind::ChooseTappedState {
            target: context.handle(
                context
                    .view
                    .tap_state
                    .as_ref()
                    .ok_or(SimulationError::InvalidAction)?
                    .target,
            )?,
            tapped: *tapped,
        },
        MagicCommand::ChooseTextWordSubstitution { substitution, .. } => Kind::ChooseTextWord {
            target: context.handle(
                context
                    .view
                    .text_word
                    .as_ref()
                    .ok_or(SimulationError::InvalidAction)?
                    .target,
            )?,
            substitution: *substitution,
        },
        MagicCommand::ChooseComponent { component, .. } => {
            let candidate = context
                .view
                .component
                .as_ref()
                .ok_or(SimulationError::InvalidAction)?
                .candidates
                .iter()
                .find(|candidate| {
                    candidate.component == crate::VisibleComponentId::Host(*component)
                })
                .ok_or(SimulationError::InvalidAction)?;
            Kind::ChooseComponent(candidate.definition)
        }
        MagicCommand::DecisionCancellation { .. } if context.view.decision.is_some() => {
            Kind::CancelTarget
        }
        MagicCommand::DecisionCancellation { .. } => Kind::CancelChoice,
        MagicCommand::TakeSpecialAction { effect } => {
            Kind::ActivateSpecialMana(context.bound_effect(*effect)?)
        }
        _ => return Err(SimulationError::UnsupportedProfile),
    })
}
