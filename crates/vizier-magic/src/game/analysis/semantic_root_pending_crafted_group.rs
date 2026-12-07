//! Restore a linked Craft return from its completed sacrifices and live link.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;
use vizier_core::ObjectId;

use super::{pending_meta, record_pending_command};
use crate::game::crafted_attack_selection;
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::game::resolution_evaluation;
use crate::state::{LastKnownId, ObjectReference, SacrificeAnswer};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, ObjectGroupChoiceKind, SemanticObjectReference,
    SemanticPendingObjectGroup, SemanticSnapshotHandle, SimulationError,
};

pub(super) fn restore(
    engine: &mut MagicEngine,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    snapshots: &BTreeMap<SemanticSnapshotHandle, LastKnownId>,
    choice: &SemanticPendingObjectGroup,
    subject: InFlightSubject,
) -> Result<bool, SimulationError> {
    let InFlightSubject::ResolutionAbility(stack) = subject else {
        return Ok(false);
    };
    let typed = engine
        .stack_ability(stack)
        .and_then(|ability| engine.pack.catalog().program(ability.program))
        .is_some_and(vizier_content_magic::crafted_attacker_program::matches);
    if !typed || choice.kind == ObjectGroupChoiceKind::SacrificePermanents {
        return Ok(false);
    }
    let invalid = SimulationError::InvalidObservation;
    if choice.kind != ObjectGroupChoiceKind::LibrarySelection
        || choice.minimum != 0
        || choice.maximum != 1
        || choice.ordered
        || choice.mode_position.is_some()
        || choice.resource_payment.is_some()
        || choice.mandatory_payment
        || choice.optional_sacrifice_or_damage
        || !choice.inspected.is_empty()
        || !choice.prior.is_empty()
        || !choice.prior_placements.is_empty()
    {
        return Err(invalid);
    }
    let completed = choice
        .completed_sacrifice_slots
        .iter()
        .map(|slot| {
            if slot.role != 0 || !slot.newly_eligible.is_empty() {
                return Err(invalid);
            }
            let selected = match slot.selected {
                Some(SemanticObjectReference::Snapshot(handle)) => Some(
                    ObjectReference::LastKnown(*snapshots.get(&handle).ok_or(invalid)?),
                ),
                Some(SemanticObjectReference::Present(_)) => return Err(invalid),
                None => None,
            };
            Ok((
                slot.player,
                slot.role,
                SacrificeAnswer {
                    selected,
                    newly_eligible: Vec::new(),
                },
            ))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let evaluation = crafted_attack_selection::rebuild_from_public(
        engine,
        stack,
        choice.decision_player,
        &completed,
    )
    .map_err(|_| invalid)?;
    let request = resolution_evaluation::object_selection::current(evaluation.requests.front())
        .map_err(|_| invalid)?;
    let expected = resolution_evaluation::object_selection::choice(engine, stack, request)
        .map_err(|_| invalid)?;
    let mut reported = choice
        .candidates
        .iter()
        .map(|handle| bindings.get(handle).copied().ok_or(invalid))
        .collect::<Result<Vec<_>, _>>()?;
    reported.sort_unstable();
    if reported != expected.candidates
        || choice.source.and_then(|id| bindings.get(&id)).copied() != expected.source
        || expected.maximum != choice.maximum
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
    let outcome =
        resolution_evaluation::pending_outcome(engine, engine.in_flight.as_ref().ok_or(invalid)?);
    record_pending_command(engine, meta, MagicCommand::PassPriority, outcome);
    Ok(true)
}
