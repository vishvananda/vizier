//! Recipient-bound continuation for a suspended text-word replacement.

use super::{SemanticPendingTextWord, pending_subject};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::{AnalysisHandle, CommandOrigin, MagicEngine, SimulationError};

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingTextWord>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::TextWordChoice { target, domain } = &cursor.stage else {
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
    {
        return Ok(None);
    }
    let Some(object) = cursor.subject.object_opt() else {
        return Ok(None);
    };
    if engine.current_text_word_choice(object) != Some((cursor.decision_player, *target, *domain)) {
        return Ok(None);
    }
    let Some(subject) = pending_subject(cursor, context)? else {
        return Ok(None);
    };
    let target: AnalysisHandle = match context.bound_object(*target) {
        Ok(handle) => handle,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    Ok(Some(SemanticPendingTextWord {
        subject,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        target,
        domain: *domain,
    }))
}
