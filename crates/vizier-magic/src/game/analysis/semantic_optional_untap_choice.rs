//! Recipient-bound optional untap after public skip-turn answers.

use super::{AnalysisHandle, SemanticPriorObjectGroup, SimulationError};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{
    InFlightAction, InFlightStage, InFlightSubject, RuleReplacementProposal,
};
use crate::{MagicEngine, ObjectGroupChoiceKind, ReplacementChoiceKind};
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingOptionalUntap {
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub target: AnalysisHandle,
    pub constrained_choices: Vec<AnalysisHandle>,
    pub remaining: Vec<AnalysisHandle>,
    pub kept_tapped: Vec<AnalysisHandle>,
    /// Ordered earlier skip-turn answers; None means the final decline.
    pub turn_replacements: Vec<Option<AnalysisHandle>>,
    /// Cleanup discards answered earlier in the same turn-boundary command.
    pub prior_cleanup: Vec<SemanticPriorObjectGroup>,
    /// An earlier opponent choice remains private until the discard commits.
    /// The count is public from the hand size; the chosen cards are sampled in
    /// each recipient root rather than disclosed here.
    pub hidden_cleanup_discard_count: Option<u32>,
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingOptionalUntap>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::TapStateChoice {
        target,
        optional_untap: Some(progress),
    } = &cursor.stage
    else {
        return Ok(None);
    };
    if cursor.subject != InFlightSubject::TurnUntap(*target)
        || engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || engine.boundary_work.is_some()
        || cursor.evaluation.is_some()
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || cursor.object_group_selections.len() > 64
        || !cursor.discard_placement_selections.is_empty()
        || progress.constrained_choices.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || progress.remaining.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || progress.kept_tapped.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || cursor.rule_replacement_selections.len() > 64
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let bind = |object| context.bound_object(object);
    let bound = (|| {
        let (prior_cleanup, hidden_cleanup_discard_count) =
            bind_prior_cleanup(engine, context, cursor)?;
        Ok::<_, SimulationError>(SemanticPendingOptionalUntap {
            command_player: cursor.meta.player,
            decision_player: cursor.decision_player,
            target: bind(*target)?,
            constrained_choices: progress
                .constrained_choices
                .iter()
                .copied()
                .map(bind)
                .collect::<Result<_, _>>()?,
            remaining: progress
                .remaining
                .iter()
                .copied()
                .map(bind)
                .collect::<Result<_, _>>()?,
            kept_tapped: progress
                .kept_tapped
                .iter()
                .copied()
                .map(bind)
                .collect::<Result<_, _>>()?,
            turn_replacements: bind_turn_replacements(cursor, context)?,
            prior_cleanup,
            hidden_cleanup_discard_count,
        })
    })();
    match bound {
        Ok(bound) => Ok(Some(bound)),
        Err(SimulationError::IncompleteKnowledge) => Ok(None),
        Err(error) => Err(error),
    }
}

pub(super) fn bind_prior_cleanup(
    engine: &MagicEngine,
    context: &Context,
    cursor: &InFlightAction,
) -> Result<(Vec<SemanticPriorObjectGroup>, Option<u32>), SimulationError> {
    let cleanup_player = engine
        .active_player()
        .ok_or(SimulationError::IncompleteKnowledge)?;
    let hand =
        engine.objects_in(engine.location(crate::state::ZoneKind::Hand, Some(cleanup_player)));
    if cursor.object_group_selections.len() > 1 {
        return Err(SimulationError::IncompleteKnowledge);
    }
    let mut hidden_cleanup_discard_count = None;
    let prior_cleanup = cursor
        .object_group_selections
        .iter()
        .map(|selection| {
            let choice = &selection.choice;
            if choice.source.is_some()
                || choice.kind != ObjectGroupChoiceKind::CleanupDiscard
                || choice.ordered
                || choice.minimum == 0
                || choice.minimum != choice.maximum
                || choice.candidates != hand
                || selection.objects.len() != choice.minimum as usize
                || selection
                    .objects
                    .iter()
                    .any(|object| !hand.contains(object))
            {
                return Err(SimulationError::IncompleteKnowledge);
            }
            if cleanup_player != context.view.viewer {
                hidden_cleanup_discard_count = Some(choice.minimum);
                return Ok(None);
            }
            Ok(Some(SemanticPriorObjectGroup {
                decision_player: cleanup_player,
                source: None,
                kind: choice.kind,
                minimum: choice.minimum,
                maximum: choice.maximum,
                ordered: choice.ordered,
                candidates: choice
                    .candidates
                    .iter()
                    .copied()
                    .map(|object| context.bound_object(object))
                    .collect::<Result<_, _>>()?,
                selected: selection
                    .objects
                    .iter()
                    .copied()
                    .map(|object| context.bound_object(object))
                    .collect::<Result<_, _>>()?,
            }))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let prior_cleanup = prior_cleanup.into_iter().flatten().collect();
    Ok((prior_cleanup, hidden_cleanup_discard_count))
}

pub(super) fn bind_turn_replacements(
    cursor: &InFlightAction,
    context: &Context,
) -> Result<Vec<Option<AnalysisHandle>>, SimulationError> {
    cursor
        .rule_replacement_selections
        .iter()
        .map(|selection| {
            if !matches!(selection.proposal, RuleReplacementProposal::Turn { .. })
                || selection.applied_program.is_some()
                || selection
                    .selected
                    .is_some_and(|option| option.kind != ReplacementChoiceKind::SkipTurn)
            {
                return Err(SimulationError::IncompleteKnowledge);
            }
            selection
                .selected
                .map(|option| {
                    option
                        .source
                        .ok_or(SimulationError::IncompleteKnowledge)
                        .and_then(|source| context.bound_object(source))
                })
                .transpose()
        })
        .collect()
}
