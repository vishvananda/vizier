//! Rebuild an evaluated public object sequence from its complete typed history.

use std::collections::{BTreeMap, BTreeSet};

use super::{pending_meta, record_pending_command, restore_prior_groups};
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, ObjectGroupChoiceKind, ObjectGroupChoiceSpec,
    SemanticObjectReference, SemanticPendingObjectGroup, SemanticReferenceGraph,
    SemanticSnapshotHandle, SimulationError,
};
use vizier_core::ObjectId;

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    snapshots: &BTreeMap<SemanticSnapshotHandle, crate::state::LastKnownId>,
    choice: &SemanticPendingObjectGroup,
    subject: InFlightSubject,
) -> Result<bool, SimulationError> {
    use SimulationError as Error;
    let sacrifice = choice.kind == ObjectGroupChoiceKind::SacrificePermanents
        && crate::game::resolution_evaluation::simultaneous_sacrifice::supports(
            engine,
            subject.object(),
        );
    if (!sacrifice && choice.kind != ObjectGroupChoiceKind::CoordinatedLandSelection)
        || !matches!(
            subject,
            InFlightSubject::ResolutionAbility(_) | InFlightSubject::ResolutionSpell(_)
        )
        || crate::game::multiplayer_group_history::supports(engine, subject.object())
    {
        return Ok(false);
    }
    if choice.source.is_some()
        || !choice.inspected.is_empty()
        || choice.candidates.is_empty() && choice.maximum != 0
        || choice.candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || choice.candidates.iter().collect::<BTreeSet<_>>().len() != choice.candidates.len()
    {
        return Err(Error::InvalidObservation);
    }
    let candidates = choice
        .candidates
        .iter()
        .map(|handle| super::bound_battlefield(graph, bindings, *handle))
        .collect::<Result<Vec<_>, _>>()?;
    let prior = restore_prior_groups(graph, bindings, &choice.prior)?;
    let evaluation = if choice.completed_sacrifice_slots.is_empty() {
        let (evaluation, players) =
            crate::game::resolution_evaluation::rebuild_object_group_prefix(
                engine,
                subject.object(),
                choice.decision_player,
                choice.kind,
                &prior,
            )
            .map_err(|error| {
                crate::fault_capture::note_subject(|| format!("evaluated group prefix: {error:?}"));
                Error::InvalidObservation
            })?;
        if !players
            .into_iter()
            .eq(choice.prior.iter().map(|answer| answer.decision_player))
        {
            return Err(Error::InvalidObservation);
        }
        evaluation
    } else {
        if !sacrifice || !prior.is_empty() {
            return Err(Error::InvalidObservation);
        }
        let completed = choice
            .completed_sacrifice_slots
            .iter()
            .map(|slot| {
                let selected = match slot.selected {
                    Some(SemanticObjectReference::Present(handle)) => {
                        Some(crate::state::ObjectReference::Live(
                            super::bound_battlefield(graph, bindings, handle)?,
                        ))
                    }
                    Some(SemanticObjectReference::Snapshot(handle)) => {
                        Some(crate::state::ObjectReference::LastKnown(
                            *snapshots.get(&handle).ok_or(Error::InvalidObservation)?,
                        ))
                    }
                    None => None,
                };
                let newly_eligible = slot
                    .newly_eligible
                    .iter()
                    .map(|handle| {
                        snapshots
                            .get(handle)
                            .copied()
                            .ok_or(Error::InvalidObservation)
                    })
                    .collect::<Result<_, _>>()?;
                Ok((
                    slot.player,
                    slot.role,
                    crate::state::SacrificeAnswer {
                        selected,
                        newly_eligible,
                    },
                ))
            })
            .collect::<Result<Vec<_>, Error>>()?;
        crate::game::resolution_evaluation::simultaneous_sacrifice::rebuild_completed(
            engine,
            subject.object(),
            choice.decision_player,
            &completed,
        )
        .map_err(|error| {
            crate::fault_capture::note_subject(|| format!("completed sacrifice roles: {error:?}"));
            Error::InvalidObservation
        })?
    };
    let meta = pending_meta(engine, choice.command_player);
    // The evaluator uses the same resolution cursor for spells and abilities.
    let mut cursor = InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        choice.decision_player,
        InFlightSubject::ResolutionAbility(subject.object()),
        ObjectGroupChoiceSpec {
            source: None,
            kind: choice.kind,
            minimum: choice.minimum,
            maximum: choice.maximum,
            ordered: choice.ordered,
            candidates,
        },
    )
    .map_err(|_| Error::InvalidObservation)?;
    cursor.evaluation = Some(evaluation);
    cursor.object_group_selections = prior;
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|error| {
        crate::fault_capture::note_subject(|| format!("coordinated group cursor: {error:?}"));
        Error::InvalidObservation
    })?;
    let outcome = crate::game::resolution_evaluation::pending_outcome(
        engine,
        engine.in_flight.as_ref().ok_or(Error::InvalidObservation)?,
    );
    record_pending_command(engine, meta, MagicCommand::PassPriority, outcome);
    Ok(true)
}
