//! Recipient-bound constrained untap after public skip-turn answers.

use super::{AnalysisHandle, SemanticPriorObjectGroup, SimulationError, optional_untap_choice};
use crate::MagicEngine;
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingConstrainedUntap {
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub source: AnalysisHandle,
    pub candidates: Vec<AnalysisHandle>,
    pub chosen: Vec<AnalysisHandle>,
    /// Ordered earlier skip-turn answers; None means the final decline.
    pub turn_replacements: Vec<Option<AnalysisHandle>>,
    /// Recipient-visible cleanup answers earlier in the same boundary command.
    pub prior_cleanup: Vec<SemanticPriorObjectGroup>,
    /// Public cardinality of an opponent's still-private cleanup selection.
    pub hidden_cleanup_discard_count: Option<u32>,
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingConstrainedUntap>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let (InFlightSubject::TurnUntap(source), InFlightStage::ObjectChoice { candidates, chosen }) =
        (&cursor.subject, &cursor.stage)
    else {
        return Ok(None);
    };
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || engine.boundary_work.is_some()
        || cursor.evaluation.is_some()
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || cursor.object_group_selections.len() > 1
        || !cursor.discard_placement_selections.is_empty()
        || candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || chosen.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || cursor.rule_replacement_selections.len() > 64
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let bound = (|| {
        let bind = |object| context.bound_object(object);
        let (prior_cleanup, hidden_cleanup_discard_count) =
            optional_untap_choice::bind_prior_cleanup(engine, context, cursor)?;
        Ok::<_, SimulationError>(SemanticPendingConstrainedUntap {
            command_player: cursor.meta.player,
            decision_player: cursor.decision_player,
            source: bind(*source)?,
            candidates: candidates
                .iter()
                .copied()
                .map(bind)
                .collect::<Result<_, _>>()?,
            chosen: chosen.iter().copied().map(bind).collect::<Result<_, _>>()?,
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
