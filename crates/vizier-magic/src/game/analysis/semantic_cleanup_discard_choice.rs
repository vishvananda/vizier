//! Chooser-only turn-boundary discard, with unordered hand candidates.

use super::{AnalysisHandle, SimulationError};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::{CommandOrigin, MagicEngine, ObjectGroupChoiceKind};
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingCleanupDiscard {
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub count: u32,
    pub candidates: Vec<AnalysisHandle>,
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingCleanupDiscard>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::ObjectGroupChoice {
        source: None,
        kind: ObjectGroupChoiceKind::CleanupDiscard,
        minimum,
        maximum,
        ordered: false,
        candidates,
    } = &cursor.stage
    else {
        return Ok(None);
    };
    if cursor.subject != InFlightSubject::TurnBoundary
        || engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || engine.active_player() != Some(cursor.decision_player)
        || cursor.meta.origin != CommandOrigin::Player
        || engine.boundary_work.is_some()
        || cursor.evaluation.is_some()
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.spent_floating.is_empty()
        || cursor.mana_ability.is_some()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
        || *minimum == 0
        || minimum != maximum
        || candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let hand = engine
        .objects_in(engine.location(crate::state::ZoneKind::Hand, Some(cursor.decision_player)));
    if hand.len() != candidates.len() || candidates.iter().any(|object| !hand.contains(object)) {
        return Ok(None);
    }
    let mut bound = candidates
        .iter()
        .map(|object| context.bound_object(*object))
        .collect::<Result<Vec<_>, _>>()?;
    bound.sort_unstable();
    Ok(Some(SemanticPendingCleanupDiscard {
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        count: *minimum,
        candidates: bound,
    }))
}
