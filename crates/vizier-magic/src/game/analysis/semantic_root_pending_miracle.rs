//! Admit only the actual first drawn hand incarnation and rebuild its typed draw.
use super::{pending_meta, record_pending_command, restore_subject};
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, ObjectGroupChoiceKind, SemanticPendingObjectGroup,
    SemanticPendingSubject, SemanticReferenceGraph, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::ObjectId;

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingObjectGroup,
) -> Result<bool, SimulationError> {
    use SimulationError::InvalidObservation as invalid;
    if choice.kind != ObjectGroupChoiceKind::MiracleReveal {
        return Ok(false);
    }
    let source = choice.source.ok_or(invalid)?;
    if choice.minimum != 0
        || choice.ordered
        || !choice.prior.is_empty()
        || !choice.prior_placements.is_empty()
        || !choice.inspected.is_empty()
        || choice.combat_declaration.is_some()
        || choice.resource_payment.is_some()
        || !graph.recipient_hand.iter().any(|row| row.handle == source)
    {
        return Err(invalid);
    }
    let card = *bindings.get(&source).ok_or(invalid)?;
    let offered = crate::game::miracle::draw::choice(engine.rules_query(), &engine.pack, card)
        .map_err(|_| invalid)?;
    let mut candidates = choice
        .candidates
        .iter()
        .map(|handle| bindings.get(handle).copied().ok_or(invalid))
        .collect::<Result<Vec<_>, _>>()?;
    candidates.sort_unstable();
    if candidates != offered.candidates || choice.maximum != offered.maximum {
        return Err(invalid);
    }
    let (subject, evaluation) = if choice.subject == SemanticPendingSubject::TurnBoundary {
        if engine.active_flow().turn.step != Some(crate::state::StepKind::Draw) {
            return Err(invalid);
        }
        (InFlightSubject::TurnBoundary, None)
    } else {
        let subject = restore_subject(engine, graph, bindings, choice.subject)?;
        let evaluation = match &graph.bounded_draw_progress {
            Some(progress) => crate::game::resolution_evaluation::bounded_draws::rebuild_miracle(
                engine,
                subject.object(),
                progress,
                choice.decision_player,
                card,
            ),
            None => crate::game::miracle::draw::prefix::rebuild(
                engine,
                subject.object(),
                choice.decision_player,
            ),
        }
        .map_err(|_| invalid)?;
        (
            InFlightSubject::ResolutionAbility(subject.object()),
            Some(evaluation),
        )
    };
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        choice.decision_player,
        subject,
        offered,
    )
    .map_err(|_| invalid)?;
    cursor.evaluation = evaluation;
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|_| invalid)?;
    let pending = engine.pending_object_group_decision().ok_or(invalid)?;
    record_pending_command(
        engine,
        meta,
        MagicCommand::PassPriority,
        crate::MagicOutcome::SuspendedObjectGroup(pending),
    );
    Ok(true)
}
