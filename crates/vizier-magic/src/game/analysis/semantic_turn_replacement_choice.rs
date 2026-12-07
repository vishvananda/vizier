//! Recipient-bound turn replacement before the untap continuation.

use super::{AnalysisHandle, SemanticPriorObjectGroup, SimulationError, optional_untap_choice};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightStage, InFlightSubject, RuleReplacementProposal};
use crate::{MagicEngine, ReplacementChoiceKind};
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingTurnReplacement {
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    /// Production option order, excluding the always available decline.
    pub options: Vec<AnalysisHandle>,
    /// Earlier public skip-turn answers, in order.
    pub turn_replacements: Vec<Option<AnalysisHandle>>,
    /// A completed cleanup discard when the recipient made that choice.
    pub prior_cleanup: Vec<SemanticPriorObjectGroup>,
    /// The required count for another player's still-private cleanup answer.
    pub hidden_cleanup_discard_count: Option<u32>,
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingTurnReplacement>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let (InFlightSubject::TurnBoundary, InFlightStage::ReplacementChoice { proposal, options }) =
        (&cursor.subject, &cursor.stage)
    else {
        return Ok(None);
    };
    if !matches!(proposal, RuleReplacementProposal::Turn { .. })
        || engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || engine.boundary_work.is_some()
        || cursor.evaluation.is_some()
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || options.is_empty()
        || options.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || cursor.rule_replacement_selections.len() > 64
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let bound = (|| {
        let (prior_cleanup, hidden_cleanup_discard_count) =
            optional_untap_choice::bind_prior_cleanup(engine, context, cursor)?;
        Ok::<_, SimulationError>(SemanticPendingTurnReplacement {
            command_player: cursor.meta.player,
            decision_player: cursor.decision_player,
            options: options
                .iter()
                .map(|option| {
                    if option.kind != ReplacementChoiceKind::SkipTurn {
                        return Err(SimulationError::IncompleteKnowledge);
                    }
                    option
                        .source
                        .ok_or(SimulationError::IncompleteKnowledge)
                        .and_then(|source| context.bound_object(source))
                })
                .collect::<Result<_, _>>()?,
            turn_replacements: optional_untap_choice::bind_turn_replacements(cursor, context)?,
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
