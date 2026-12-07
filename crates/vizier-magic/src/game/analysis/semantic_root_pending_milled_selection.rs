//! Restore a mandatory, bounded choice from independently admitted mill evidence.

use std::collections::BTreeMap;

use vizier_core::ObjectId;

use super::{pending_meta, record_pending_command};
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::{
    AdmittedMilledSelectionReceipt, AnalysisHandle, MagicCommand, MagicEngine,
    SemanticPendingObjectGroup, SimulationError,
};

pub(super) fn restore(
    engine: &mut MagicEngine,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingObjectGroup,
    subject: InFlightSubject,
    receipt: Option<&AdmittedMilledSelectionReceipt>,
) -> Result<bool, SimulationError> {
    let invalid = SimulationError::InvalidObservation;
    let InFlightSubject::ResolutionAbility(stack) = subject else {
        return if receipt.is_some() {
            Err(invalid)
        } else {
            Ok(false)
        };
    };
    let typed = crate::game::resolution_evaluation::rebuild_milled_selection(
        engine,
        stack,
        choice.decision_player,
    )
    .is_ok();
    let Some(receipt) = receipt.map(AdmittedMilledSelectionReceipt::receipt) else {
        return if typed { Err(invalid) } else { Ok(false) };
    };
    if !typed
        || bindings.get(&receipt.stack_object) != Some(&stack)
        || receipt.player != choice.decision_player
        || choice.mode_position.is_some()
        || choice.resource_payment.is_some()
        || choice.combat_declaration.is_some()
        || choice.mandatory_payment
        || choice.optional_sacrifice_or_damage
        || !choice.inspected.is_empty()
        || !choice.prior.is_empty()
        || !choice.prior_placements.is_empty()
        || !choice.completed_sacrifice_slots.is_empty()
    {
        return Err(invalid);
    }
    let arrivals = receipt
        .arrivals
        .iter()
        .map(|handle| bindings.get(handle).copied().ok_or(invalid))
        .collect::<Result<Vec<_>, _>>()?;
    let evaluation = crate::game::milled_card_selection::rebuild_from_public(
        engine,
        stack,
        choice.decision_player,
        &arrivals,
    )
    .map_err(|_| invalid)?;
    let request =
        crate::game::resolution_evaluation::object_selection::current(evaluation.requests.front())
            .map_err(|_| invalid)?;
    let expected =
        crate::game::resolution_evaluation::object_selection::choice(engine, stack, request)
            .map_err(|_| invalid)?;
    let mut reported = choice
        .candidates
        .iter()
        .map(|handle| bindings.get(handle).copied().ok_or(invalid))
        .collect::<Result<Vec<_>, _>>()?;
    reported.sort_unstable();
    if reported != expected.candidates
        || choice.source.and_then(|h| bindings.get(&h)).copied() != expected.source
        || choice.kind != expected.kind
        || choice.minimum != expected.minimum
        || choice.maximum != expected.maximum
        || choice.ordered != expected.ordered
    {
        return Err(invalid);
    }
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        choice.decision_player,
        subject,
        expected,
    )
    .map_err(|_| invalid)?;
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|_| invalid)?;
    let outcome = crate::game::resolution_evaluation::pending_outcome(
        engine,
        engine.in_flight.as_ref().ok_or(invalid)?,
    );
    record_pending_command(engine, meta, MagicCommand::PassPriority, outcome);
    Ok(true)
}
