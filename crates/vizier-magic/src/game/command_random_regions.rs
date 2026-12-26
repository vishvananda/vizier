//! Stage random region operations only with complete native collections.
use super::{BoundaryContext, stage_boundary_events, stage_zone_changes};
use crate::game::{EngineFault, library_reorder, query, random_discard, shuffle};
use crate::state::{
    CauseRef, CommittedEvent, EventTransaction, LibraryEdit, LibraryShuffle, ZoneKind,
};
use vizier_core::EventSeq;

pub(super) fn stage_library_edit(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    instruction: &LibraryEdit,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    match instruction {
        LibraryEdit::Shuffle(shuffle) => {
            stage_shuffle(transaction, context, cause, parent, shuffle)
        }
        LibraryEdit::Reorder(reorder) => {
            library_reorder::stage(transaction, context, cause, parent, reorder)
        }
    }
}

fn stage_shuffle(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    instruction: &LibraryShuffle,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    context.queries.require_complete_region(
        transaction.state(),
        query::location(
            transaction.state(),
            ZoneKind::Library,
            Some(instruction.player),
        ),
    )?;
    let event = shuffle::library_event_excluding(transaction.state(), instruction)?;
    stage_boundary_events(transaction, context, cause, parent, vec![event])
}

pub(super) fn stage_random_discard(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    instruction: &random_discard::RandomDiscardInstruction,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    context.queries.require_complete_region(
        transaction.state(),
        query::location(
            transaction.state(),
            ZoneKind::Hand,
            Some(instruction.player),
        ),
    )?;
    // Nothing is chosen for a player whom the source can't make discard
    // (rule 101.2).
    let kept = context.queries.query(transaction.state());
    if !crate::game::forbidden_change::source_can_discard(kept, &context.source, instruction.player)
    {
        return Ok(Vec::new());
    }
    let Some((selection, selected)) =
        random_discard::selection_event(transaction.state(), instruction)?
    else {
        return Ok(Vec::new());
    };
    let mut events = stage_boundary_events(transaction, context, cause, parent, vec![selection])?;
    let sequence = events
        .last()
        .map(|event| event.sequence)
        .ok_or(EngineFault::EmptyEventTransaction)?;
    let requests = random_discard::zone_changes(
        transaction.state(),
        &selected,
        &instruction.library_top,
        instruction.cause,
    )?;
    let mut zone_events = stage_zone_changes(
        transaction,
        context,
        CauseRef::Event(sequence),
        Some(sequence),
        &requests,
    )?;
    events.append(&mut zone_events);
    Ok(events)
}
