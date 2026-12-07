//! Ordered named-card library consultation in the resolution transaction.

use vizier_content_magic::CardNameId;
use vizier_core::{EventSeq, ObjectId, PlayerId};

use super::{
    BoundaryContext, CauseRef, CommittedEvent, EngineFault, EventTransaction,
    stage_boundary_events, stage_zone_changes,
};
use crate::game::{knowledge::objects_mutations, query::RulesQuery};
use crate::state::{
    MagicEventKind, ObjectLocation, ObjectRole, RegionPlacement, ZoneChangeBatch,
    ZoneChangeRequest, ZoneKind,
};

#[cfg(test)]
#[path = "named_library_consultation_count_tests.rs"]
mod count_tests;

#[cfg(test)]
#[path = "named_library_consultation_tests.rs"]
mod tests;

pub(super) struct Reading {
    pub(super) player: PlayerId,
    pub(super) name: CardNameId,
    pub(super) initial_exile: u64,
}

pub(super) fn stage(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    reading: &Reading,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let query = context.queries.query(transaction.state());
    if query.player(reading.player).is_none() {
        return Err(EngineFault::DrawPlayer);
    }
    if context
        .pack
        .catalog()
        .registries
        .card_names
        .get(reading.name)
        .is_none()
    {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let library = query.location(ZoneKind::Library, Some(reading.player));
    let exile = query.location(ZoneKind::Exile, None);
    context
        .queries
        .require_complete_region(transaction.state(), library)?;
    let initial = initial_requests(query, library, exile, reading.initial_exile);
    let mut events = if initial.is_empty() {
        Vec::new()
    } else {
        stage_zone_changes(transaction, context, cause, parent, &initial)?
    };
    let query = context.queries.query(transaction.state());
    let (observed, named) = observe(query, library, reading.name)?;
    if observed.is_empty() {
        return Ok(events);
    }
    let viewers = query
        .active_game()
        .players
        .keys()
        .copied()
        .collect::<Vec<_>>();
    let reveal = objects_mutations(query, &context.source, &viewers, &observed)?;
    let (cause, parent) = next_cause(&events, cause, parent);
    events.extend(stage_boundary_events(
        transaction,
        context,
        cause,
        parent,
        reveal,
    )?);

    if let Some(named) = named {
        let query = context.queries.query(transaction.state());
        if query
            .object(named)
            .is_some_and(|object| object.location == library)
        {
            let owner = query.owner(named).ok_or(EngineFault::SpellOwner)?;
            let hand = query.location(ZoneKind::Hand, Some(owner));
            let request = move_card(query, named, hand);
            let (cause, parent) = next_cause(&events, cause, parent);
            events.extend(move_revealed(
                transaction,
                context,
                cause,
                parent,
                &viewers,
                &[request],
            )?);
        }
    }

    let query = context.queries.query(transaction.state());
    let misses = observed
        .into_iter()
        .filter(|object| Some(*object) != named)
        .filter(|object| {
            query
                .object(*object)
                .is_some_and(|object| object.location == library)
        })
        .map(|object| move_card(query, object, exile))
        .collect::<Vec<_>>();
    if !misses.is_empty() {
        let (cause, parent) = next_cause(&events, cause, parent);
        events.extend(move_revealed(
            transaction,
            context,
            cause,
            parent,
            &viewers,
            &misses,
        )?);
    }
    Ok(events)
}

fn initial_requests(
    query: RulesQuery<'_>,
    library: ObjectLocation,
    exile: ObjectLocation,
    count: u64,
) -> Vec<ZoneChangeRequest> {
    // Counts greater than the platform can address still consume all available cards.
    query
        .objects_in(library)
        .iter()
        .rev()
        .take(usize::try_from(count).unwrap_or(usize::MAX))
        .map(|object| move_card(query, *object, exile))
        .collect()
}

fn observe(
    query: RulesQuery<'_>,
    library: ObjectLocation,
    wanted: CardNameId,
) -> Result<(Vec<ObjectId>, Option<ObjectId>), EngineFault> {
    let mut observed = Vec::new();
    for object in query.objects_in(library).iter().rev().copied() {
        observed.push(object);
        let card = query
            .current_characteristics(object)
            .map_err(|_| EngineFault::InvalidResolutionEffect)?;
        if card.name == wanted {
            return Ok((observed, Some(object)));
        }
    }
    Ok((observed, None))
}

fn move_card(
    query: RulesQuery<'_>,
    object: ObjectId,
    destination: ObjectLocation,
) -> ZoneChangeRequest {
    ZoneChangeRequest::move_to(
        object,
        query.address().game,
        destination,
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    )
}

fn move_revealed(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    viewers: &[PlayerId],
    requests: &[ZoneChangeRequest],
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let mut events = stage_zone_changes(transaction, context, cause, parent, requests)?;
    // The reveal happened on the observed incarnation. Retain the knowledge
    // of its actual successor, including a move redirected to a private zone.
    let successors = events
        .iter()
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(batch),
            _ => None,
        })
        .flat_map(|batch| revealed_movements(requests, batch))
        .map(|(_, successor)| successor)
        .collect::<Vec<_>>();
    let query = context.queries.query(transaction.state());
    let reveal = objects_mutations(query, &context.source, viewers, &successors)?;
    if !reveal.is_empty() {
        let (cause, parent) = next_cause(&events, cause, parent);
        events.extend(stage_boundary_events(
            transaction,
            context,
            cause,
            parent,
            reveal,
        )?);
    }
    Ok(events)
}

fn next_cause(
    events: &[CommittedEvent],
    cause: CauseRef,
    parent: Option<EventSeq>,
) -> (CauseRef, Option<EventSeq>) {
    events.last().map_or((cause, parent), |event| {
        (CauseRef::Event(event.sequence), Some(event.sequence))
    })
}

fn revealed_movements<'a>(
    revealed_requests: &'a [ZoneChangeRequest],
    batch: &ZoneChangeBatch,
) -> Vec<(&'a ZoneChangeRequest, ObjectId)> {
    if revealed_requests.is_empty() {
        return Vec::new();
    }
    let mut transitions = batch.transitions.iter().enumerate().collect::<Vec<_>>();
    // Keep the first transition for an incarnation, even if malformed input
    // repeats it. The original scan selected that transition, not the first
    // later transition with a successor.
    transitions.sort_unstable_by_key(|(index, transition)| (transition.old_object, *index));
    let mut movements = Vec::with_capacity(revealed_requests.len());
    for request in revealed_requests {
        let index = transitions.partition_point(|(_, row)| row.old_object < request.object);
        if let Some((_, transition)) = transitions.get(index)
            && transition.old_object == request.object
            && let Some(successor) = transition.successors.first()
        {
            movements.push((request, successor.object.id));
        }
    }
    movements
}
