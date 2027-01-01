#![forbid(clippy::wildcard_enum_match_arm)]
//! Mixed public selection and its exact, chooser-only evaluator continuation.
use super::{AnalysisHandle, SemanticPendingSubject, SimulationError, pending_resolution_subject};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::state::EvaluationRequest;
use crate::{CommandOrigin, MagicEngine};
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingProliferate {
    /// One-based position among the selected modes, including repetitions.
    pub mode_position: Option<u32>,
    pub subject: SemanticPendingSubject,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub objects: Vec<AnalysisHandle>,
    pub players: Vec<PlayerId>,
    pub remaining: i64,
    pub completed: i64,
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingProliferate>, SimulationError> {
    let Some(cursor) = &engine.in_flight else {
        return Ok(None);
    };
    let InFlightStage::ProliferateChoice { objects, players } = &cursor.stage else {
        return Ok(None);
    };
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || !matches!(
            cursor.subject,
            InFlightSubject::ResolutionAbility(_) | InFlightSubject::ResolutionSpell(_)
        )
        || cursor.meta.origin != CommandOrigin::Player
        || engine.boundary_work.is_some()
        || cursor.boundary_damage.is_some()
        || cursor.mana_ability.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.spent_floating.is_empty()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let Some(evaluation) = &cursor.evaluation else {
        return Ok(None);
    };
    let Some(EvaluationRequest::Proliferate(request)) = evaluation.requests.front() else {
        return Ok(None);
    };
    let Ok(rebuilt) = crate::game::resolution_evaluation::rebuild_proliferate_prefix(
        engine,
        cursor.subject.object(),
        cursor.decision_player,
        request.remaining,
        request.completed,
    ) else {
        return Ok(None);
    };
    // Complete equality rejects stale captures, changed historical query
    // results and any prefix this bounded production replay cannot retain.
    if !crate::game::resolution_evaluation::same_pending(engine, &rebuilt, evaluation) {
        return Ok(None);
    }
    let Some(subject) = pending_resolution_subject(engine, cursor, context)? else {
        return Ok(None);
    };
    let mut objects = objects
        .iter()
        .map(|id| context.bound_object(*id))
        .collect::<Result<Vec<_>, _>>()?;
    // The offered set retains its order across renumbering of native IDs.
    objects.sort_unstable();
    Ok(Some(SemanticPendingProliferate {
        mode_position: evaluation.mode_ordinal,
        subject,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        objects,
        players: players.clone(),
        remaining: request.remaining,
        completed: request.completed,
    }))
}
