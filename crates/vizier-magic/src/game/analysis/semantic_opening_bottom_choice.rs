#![forbid(clippy::wildcard_enum_match_arm)]
//! Chooser-bound hand cards for an opening-hand bottom decision.

use super::{AnalysisHandle, SimulationError};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::{MagicEngine, ObjectGroupChoiceKind};
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingOpeningBottom {
    /// Optional pregame placement rather than mandatory mulligan bottoming.
    pub begins_on_battlefield: bool,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub count: u32,
    pub candidates: Vec<AnalysisHandle>,
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingOpeningBottom>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::ObjectGroupChoice {
        source,
        kind,
        minimum,
        maximum,
        ordered,
        candidates,
    } = &cursor.stage
    else {
        return Ok(None);
    };
    let begins_on_battlefield = match kind {
        ObjectGroupChoiceKind::OpeningHandBottom if minimum == maximum => false,
        ObjectGroupChoiceKind::PutPermanentFromHand if *minimum == 0 => true,
        ObjectGroupChoiceKind::OpeningHandBottom
        | ObjectGroupChoiceKind::PutPermanentFromHand
        | ObjectGroupChoiceKind::CleanupDiscard
        | ObjectGroupChoiceKind::SacrificePermanents
        | ObjectGroupChoiceKind::LibrarySelection
        | ObjectGroupChoiceKind::CostPayment
        | ObjectGroupChoiceKind::CoordinatedLandSelection
        | ObjectGroupChoiceKind::MiracleReveal
        | ObjectGroupChoiceKind::RevealHandCards
        | ObjectGroupChoiceKind::CommanderReturn
        | ObjectGroupChoiceKind::FaceUpHost
        | ObjectGroupChoiceKind::PlayerOrPlaneswalker
        | ObjectGroupChoiceKind::PhaseOutSubset => return Ok(None),
    };
    if cursor.subject != InFlightSubject::OpeningHand
        || source.is_some()
        || !ordered
        || engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || engine.boundary_work.is_some()
        || cursor.evaluation.is_some()
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
        || candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let mut candidates = match candidates
        .iter()
        .map(|object| context.bound_object(*object))
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(candidates) => candidates,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    // The hand is unordered in the rules. Publish a recipient-local order,
    // independent of the production and reconstructed object allocators.
    candidates.sort_unstable();
    Ok(Some(SemanticPendingOpeningBottom {
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        begins_on_battlefield,
        count: *maximum,
        candidates,
    }))
}
