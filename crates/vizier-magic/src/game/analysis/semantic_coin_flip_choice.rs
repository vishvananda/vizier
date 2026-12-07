//! Public repeated coin-flip stake and chooser, without the private RNG.

use super::{AnalysisHandle, SimulationError};
use crate::MagicEngine;
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingCoinFlip {
    pub spell: AnalysisHandle,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub controller: PlayerId,
    pub target: PlayerId,
    pub stake: i64,
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingCoinFlip>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let (
        InFlightSubject::ResolutionSpell(spell),
        InFlightStage::CoinFlipDecision {
            target,
            controller,
            stake,
        },
    ) = (&cursor.subject, &cursor.stage)
    else {
        return Ok(None);
    };
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || engine.boundary_work.is_some()
        || cursor.evaluation.is_some()
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let spell = match context.bound_object(*spell) {
        Ok(spell) => spell,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    Ok(Some(SemanticPendingCoinFlip {
        spell,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        controller: *controller,
        target: *target,
        stake: *stake,
    }))
}
