//! A commander return and the host of a permanent turned face up are public
//! even while only one player can answer.
use super::{pending_meta, record_pending, record_pending_command};
use crate::game::in_flight::{InFlightAction, InFlightSubject, ObjectGroupSelection};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, MagicOutcome, SemanticPendingObjectGroup,
    SemanticPendingSubject, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::ObjectId;

pub(super) fn restore(
    engine: &mut MagicEngine,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    group: &SemanticPendingObjectGroup,
) -> Result<(), SimulationError> {
    use SimulationError::InvalidObservation as Invalid;
    let choose = if group.kind == crate::ObjectGroupChoiceKind::FaceUpHost {
        crate::game::face_up_choice::choice
    } else {
        crate::game::commander_return::choice
    };
    let (player, expected) = choose(&engine.state, engine.query_environment()).ok_or(Invalid)?;
    let candidates = group
        .candidates
        .iter()
        .map(|handle| bindings.get(handle).copied().ok_or(Invalid))
        .collect::<Result<Vec<_>, _>>()?;
    if group.subject != SemanticPendingSubject::TurnBoundary
        || group.decision_player != player
        || group.source.is_some()
        || group.minimum != expected.minimum
        || group.maximum != expected.maximum
        || group.ordered
        || !group.prior.is_empty()
        || !group.prior_placements.is_empty()
        || !group.inspected.is_empty()
        || group.resource_payment.is_some()
        || group.mode_position.is_some()
        || group.optional_sacrifice_or_damage
        || group.mandatory_payment
        || !crate::game::object_choice::same_candidate_set(&candidates, &expected.candidates)
    {
        return Err(Invalid);
    }
    let meta = pending_meta(engine, group.command_player);
    let cursor = InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        player,
        InFlightSubject::TurnBoundary,
        expected,
    )
    .map_err(|_| Invalid)?;
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|_| Invalid)?;
    let pending = engine.pending_object_group_decision().ok_or(Invalid)?;
    record_pending_command(
        engine,
        meta,
        MagicCommand::PassPriority,
        MagicOutcome::SuspendedObjectGroup(pending),
    );
    Ok(())
}

/// CR 903.9b. The question of a resolving object. Each recipient who sees the
/// commanders restores it. For the others it is a private wait.
pub(super) fn restore_redirect(
    engine: &mut MagicEngine,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    group: &SemanticPendingObjectGroup,
    subject: InFlightSubject,
    prior: Vec<ObjectGroupSelection>,
) -> Result<(), SimulationError> {
    use SimulationError::InvalidObservation as Invalid;
    let candidates = group
        .candidates
        .iter()
        .map(|handle| bindings.get(handle).copied().ok_or(Invalid))
        .collect::<Result<Vec<_>, _>>()?;
    let meta = pending_meta(engine, group.command_player);
    let mut cursor = InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        group.decision_player,
        subject,
        crate::ObjectGroupChoiceSpec {
            source: None,
            kind: group.kind,
            minimum: group.minimum,
            maximum: group.maximum,
            ordered: group.ordered,
            candidates,
        },
    )
    .map_err(|_| Invalid)?;
    cursor.object_group_selections = prior;
    crate::game::resolution_evaluation::commander::restore(
        engine,
        &mut cursor,
        group.mode_position,
    )
    .map_err(|_| Invalid)?;
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|_| Invalid)?;
    let pending = engine.pending_object_group_decision().ok_or(Invalid)?;
    record_pending(engine, meta, MagicOutcome::SuspendedObjectGroup(pending));
    Ok(())
}
