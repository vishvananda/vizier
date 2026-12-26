use super::simulation_actions::Context;
use super::{SemanticDecisionAnswer, SemanticDecisionKind, SimulationError};
use crate::{BoundedDecisionChoices, MagicCommand};
use vizier_core::{DecisionId, PlayerId, StateRevision};

fn values<T>(
    domain: BoundedDecisionChoices<T>,
    limit: usize,
    cancelable: bool,
    cancel: SemanticDecisionKind,
    map: impl Fn(T) -> SemanticDecisionKind,
) -> BoundedDecisionChoices<SemanticDecisionKind> {
    let mut choices = Vec::new();
    if cancelable && limit > 0 {
        choices.push(cancel);
    }
    choices.extend(domain.choices.into_iter().map(map));
    BoundedDecisionChoices {
        choices,
        complete: domain.complete && (!cancelable || limit > 0),
    }
}

pub(super) fn answers(
    context: &Context,
    limit: usize,
) -> Result<BoundedDecisionChoices<SemanticDecisionKind>, SimulationError> {
    if limit > crate::MAX_ENUMERATED_DECISION_CHOICES {
        return Err(SimulationError::WorkBudget);
    }
    let view = &context.view;
    if let Some(request) = &view.tap_state {
        authority(context, request.authority)?;
        let target = context.handle(request.target)?;
        let domain = request
            .bounded_values(limit.saturating_sub(usize::from(request.cancelable)))
            .map_err(super::semantic_choices::error)?;
        Ok(values(
            domain,
            limit,
            request.cancelable,
            SemanticDecisionKind::CancelTappedState,
            |tapped| SemanticDecisionKind::TappedState { target, tapped },
        ))
    } else if let Some(request) = &view.basic_land_type {
        authority(context, request.authority)?;
        let domain = request
            .bounded_values(limit.saturating_sub(usize::from(request.cancelable)))
            .map_err(super::semantic_choices::error)?;
        Ok(values(
            domain,
            limit,
            request.cancelable,
            SemanticDecisionKind::CancelBasicLandType,
            SemanticDecisionKind::BasicLandType,
        ))
    } else if let Some(request) = &view.text_word {
        authority(context, request.authority)?;
        let target = context.handle(request.target)?;
        let mut domain = request
            .bounded_values(limit.saturating_sub(usize::from(request.cancelable)))
            .map_err(super::semantic_choices::error)?;
        // A substitution whose word the target does not contain changes
        // nothing, so every such choice is one decision. Magical Hack offers
        // twenty, of which four reach a basic land; searching all twenty on
        // every target spent a browser opponent's whole budget deciding to
        // pass. The first unchanging choice stays to stand for the rest: the
        // spell has to resolve, and when every change would hurt, changing
        // nothing is the answer.
        if let Some(changing) = &context.text_word_changes {
            let mut kept_unchanging = false;
            domain.choices.retain(|substitution| {
                changing.contains(substitution) || !std::mem::replace(&mut kept_unchanging, true)
            });
        }
        Ok(values(
            domain,
            limit,
            request.cancelable,
            SemanticDecisionKind::CancelTextWord,
            |substitution| SemanticDecisionKind::TextWord {
                target,
                substitution,
            },
        ))
    } else {
        Err(SimulationError::InvalidAction)
    }
}

fn authority(context: &Context, authority: PlayerId) -> Result<(), SimulationError> {
    if context.view.viewer == authority {
        Ok(())
    } else {
        Err(SimulationError::InvalidAction)
    }
}

fn cancel(
    cancelable: bool,
    id: DecisionId,
    revision: StateRevision,
) -> Result<MagicCommand, SimulationError> {
    if !cancelable {
        return Err(SimulationError::InvalidAction);
    }
    Ok(MagicCommand::DecisionCancellation {
        decision_id: id,
        decision_revision: revision,
    })
}

pub(super) fn command(
    context: &Context,
    answer: &SemanticDecisionAnswer,
) -> Result<MagicCommand, SimulationError> {
    match &answer.kind {
        SemanticDecisionKind::TappedState { .. } | SemanticDecisionKind::CancelTappedState => {
            let request = context
                .view
                .tap_state
                .as_ref()
                .ok_or(SimulationError::InvalidAction)?;
            authority(context, request.authority)?;
            if let SemanticDecisionKind::TappedState { target, tapped } = &answer.kind {
                if *target != context.handle(request.target)? {
                    return Err(SimulationError::InvalidAction);
                }
                Ok(MagicCommand::ChooseTappedState {
                    decision_id: request.id,
                    decision_revision: request.revision,
                    tapped: *tapped,
                })
            } else {
                cancel(request.cancelable, request.id, request.revision)
            }
        }
        SemanticDecisionKind::BasicLandType(_) | SemanticDecisionKind::CancelBasicLandType => {
            let request = context
                .view
                .basic_land_type
                .as_ref()
                .ok_or(SimulationError::InvalidAction)?;
            authority(context, request.authority)?;
            if let SemanticDecisionKind::BasicLandType(land_type) = &answer.kind {
                if !request.options.contains(land_type) {
                    return Err(SimulationError::InvalidAction);
                }
                Ok(MagicCommand::ChooseBasicLandType {
                    decision_id: request.id,
                    decision_revision: request.revision,
                    land_type: *land_type,
                })
            } else {
                cancel(request.cancelable, request.id, request.revision)
            }
        }
        SemanticDecisionKind::TextWord { .. } | SemanticDecisionKind::CancelTextWord => {
            let request = context
                .view
                .text_word
                .as_ref()
                .ok_or(SimulationError::InvalidAction)?;
            authority(context, request.authority)?;
            if let SemanticDecisionKind::TextWord {
                target,
                substitution,
            } = &answer.kind
            {
                if *target != context.handle(request.target)?
                    || !request.domain.admits(substitution.domain())
                    || !substitution.has_distinct_words()
                {
                    return Err(SimulationError::InvalidAction);
                }
                Ok(MagicCommand::ChooseTextWordSubstitution {
                    decision_id: request.id,
                    decision_revision: request.revision,
                    substitution: *substitution,
                })
            } else {
                cancel(request.cancelable, request.id, request.revision)
            }
        }
        _ => Err(SimulationError::InvalidAction),
    }
}
