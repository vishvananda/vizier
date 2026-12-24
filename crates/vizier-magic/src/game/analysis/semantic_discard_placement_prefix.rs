//! Disclose only the recipient's own retained placement decisions.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::object_group_choice::represented_handle;
use super::{SemanticPriorDiscardPlacement, SimulationError};
use crate::MagicEngine;
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightAction, InFlightSubject};

pub(super) fn bound_prior(
    engine: &MagicEngine,
    context: &Context,
    cursor: &InFlightAction,
) -> Result<Vec<SemanticPriorDiscardPlacement>, SimulationError> {
    if cursor.discard_placement_selections.is_empty() {
        return Ok(Vec::new());
    }
    if cursor.discard_placement_selections.len() > 64 || cursor.evaluation.is_some() {
        return Err(SimulationError::InvalidObservation);
    }
    let (InFlightSubject::ResolutionSpell(spell) | InFlightSubject::ResolutionAbility(spell)) =
        cursor.subject
    else {
        return Err(SimulationError::InvalidObservation);
    };
    let players = crate::game::multiplayer_group_history::prior_placement_players(engine, spell)
        .ok_or(SimulationError::InvalidObservation)?;
    if players.len() != cursor.discard_placement_selections.len() {
        return Err(SimulationError::InvalidObservation);
    }
    let query = engine.rules_query();
    let bind = |object| represented_handle(&query, context, object);
    cursor
        .discard_placement_selections
        .iter()
        .zip(players)
        .filter(|(_, player)| engine.decision_authority(*player) == Some(context.view.viewer))
        .map(|(selection, decision_player)| {
            Ok(SemanticPriorDiscardPlacement {
                decision_player,
                source: bind(
                    selection
                        .source
                        .ok_or(SimulationError::InvalidObservation)?,
                )?,
                cards: selection
                    .cards
                    .iter()
                    .copied()
                    .map(bind)
                    .collect::<Result<_, _>>()?,
                library_top: selection
                    .library_top
                    .iter()
                    .copied()
                    .map(bind)
                    .collect::<Result<_, _>>()?,
            })
        })
        .collect()
}
