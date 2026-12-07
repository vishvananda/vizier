//! Recipient-bound tap/untap choice while a spell or stack ability resolves.

use super::{SemanticPendingTapState, pending_subject};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::{CommandOrigin, MagicEngine, SimulationError};

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingTapState>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::TapStateChoice {
        target,
        optional_untap: None,
    } = &cursor.stage
    else {
        return Ok(None);
    };
    if !matches!(
        cursor.subject,
        InFlightSubject::ResolutionSpell(_) | InFlightSubject::ResolutionAbility(_)
    ) || engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || engine.boundary_work.is_some()
        || cursor.meta.origin != CommandOrigin::Player
        || cursor.evaluation.is_some()
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
        || engine.current_tap_state_choice(cursor.subject.object())
            != Some((cursor.decision_player, *target))
    {
        return Ok(None);
    }
    let Some(subject) = pending_subject(cursor, context)? else {
        return Ok(None);
    };
    let target = match context.bound_object(*target) {
        Ok(handle) => handle,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    Ok(Some(SemanticPendingTapState {
        subject,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        target,
    }))
}
