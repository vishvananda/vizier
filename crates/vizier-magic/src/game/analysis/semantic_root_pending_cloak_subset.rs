//! Restore a cloak subset at its public mode position without replaying prior effects.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{pending_meta, record_pending_command};
use crate::game::in_flight::InFlightAction;
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, MagicOutcome, SemanticPendingObjectChoice,
    SemanticPendingSubject, SemanticReferenceGraph, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingObjectChoice,
    mode_position: Option<u32>,
) -> Result<(), SimulationError> {
    use SimulationError::InvalidObservation as invalid;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || choice.candidates.is_empty()
        || choice.candidates.windows(2).any(|pair| pair[0] >= pair[1])
        || !choice.inspected.is_empty()
        || !choice.ordered_inspection.is_empty()
        || !choice.retained_candidates.is_empty()
    {
        return Err(invalid);
    }
    let handle = match choice.subject {
        SemanticPendingSubject::ResolutionSpell(handle)
        | SemanticPendingSubject::ResolutionAbility(handle) => handle,
        SemanticPendingSubject::Cast(_)
        | SemanticPendingSubject::CastBack(_)
        | SemanticPendingSubject::CastFace { .. }
        | SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::SpecialAction(_)
        | SemanticPendingSubject::ActivatedAbility { .. }
        | SemanticPendingSubject::ReturnEntry(_)
        | SemanticPendingSubject::TurnBoundary
        | SemanticPendingSubject::CombatDeclaration => return Err(invalid),
    };
    let object = *bindings.get(&handle).ok_or(invalid)?;
    if !graph.stack.iter().any(|entry| {
        entry.object == handle
            && entry.spell.is_some()
                == matches!(choice.subject, SemanticPendingSubject::ResolutionSpell(_))
    }) {
        return Err(invalid);
    }
    let mut candidates = choice
        .candidates
        .iter()
        .map(|handle| bindings.get(handle).copied().ok_or(invalid))
        .collect::<Result<Vec<_>, _>>()?;
    candidates.sort_unstable();
    let evaluation = crate::game::resolution_evaluation::rebuild_cloak_subset(
        engine,
        object,
        choice.decision_player,
        mode_position,
    )
    .map_err(|_| invalid)?;
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_resolution_object_choice(
        &engine.state,
        meta,
        object,
        choice.decision_player,
        candidates,
    )
    .map_err(|_| invalid)?;
    let chosen = choice
        .chosen
        .iter()
        .map(|handle| bindings.get(handle).copied().ok_or(invalid))
        .collect::<Result<Vec<_>, _>>()?;
    let crate::game::in_flight::InFlightStage::ObjectChoice {
        chosen: selected, ..
    } = &mut cursor.stage
    else {
        return Err(invalid);
    };
    *selected = chosen;
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|_| invalid)?;
    let pending = engine.pending_object_choice_decision().ok_or(invalid)?;
    record_pending_command(
        engine,
        meta,
        MagicCommand::PassPriority,
        MagicOutcome::SuspendedObjectChoice(pending),
    );
    Ok(())
}
