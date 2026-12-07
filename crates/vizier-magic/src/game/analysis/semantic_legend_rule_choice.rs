//! A state-based legend choice, independent of a resolving stack object.
use super::SimulationError;
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::{AnalysisHandle, CommandOrigin, MagicEngine};
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingLegendRule {
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    /// All unanswered name groups for this controller, in presentation order.
    pub candidates: Vec<AnalysisHandle>,
    /// Earlier public survivor answers, in APNAP decision order.
    pub chosen: Vec<AnalysisHandle>,
    pub prior_protections: Vec<crate::SemanticDestructionProtectionAnswer>,
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingLegendRule>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let (InFlightSubject::TurnBoundary, InFlightStage::ObjectChoice { candidates, chosen }) =
        (&cursor.subject, &cursor.stage)
    else {
        return Ok(None);
    };
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || cursor.meta.origin != CommandOrigin::Player
        || engine.boundary_work.is_some()
        || cursor.evaluation.is_some()
        || cursor.boundary_damage.is_some()
        || cursor.mana_ability.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.spent_floating.is_empty()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || cursor.rule_replacement_selections.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || chosen.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    Ok(Some(SemanticPendingLegendRule {
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        prior_protections: super::export_destruction_answers(
            engine,
            context,
            &cursor.rule_replacement_selections,
        )?,
        chosen: chosen
            .iter()
            .map(|object| context.bound_object(*object))
            .collect::<Result<_, _>>()?,
        candidates: candidates
            .iter()
            .map(|object| context.bound_object(*object))
            .collect::<Result<_, _>>()?,
    }))
}
