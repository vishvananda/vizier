//! Stage ordinary zone transitions and source-less ability retirement together.
#[allow(
    clippy::wildcard_imports,
    reason = "this private implementation shard shares its parent module's imports"
)]
use super::*;

pub(super) fn stage_zone_changes(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    requests: &[ZoneChangeRequest],
) -> Result<Vec<CommittedEvent>, EngineFault> {
    stage_zone_changes_with_attachment(transaction, context, cause, parent, requests, None)
}

pub(super) fn stage_zone_changes_with_attachment(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    requests: &[ZoneChangeRequest],
    attachment: Option<(vizier_core::ObjectId, &crate::state::TargetRef)>,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let grant = super::super::top_exile_grant::observe_attempt(
        context.queries.query(transaction.state()),
        &context.source,
        requests,
    );
    let requests = super::super::damage_death_replacement::replace_death_requests(
        transaction.state(),
        context.pack,
        context.rules,
        requests,
    )?;
    let requests = super::super::madness::replace_discard_requests(
        transaction.state(),
        context.pack,
        context.rules,
        &requests,
    );
    let mut requests = super::super::aftermath::replace_stack_departures(
        transaction.state(),
        context.pack,
        &requests,
    );
    let mut removals = super::super::speed::retirement_events(transaction.state(), &mut requests)?;
    if requests.is_empty() {
        return stage_boundary_events(transaction, context, cause, parent, removals);
    }
    let information = super::super::attachment_information::captures(
        transaction.state(),
        context.pack.catalog(),
        context.rules,
        &requests,
    )?;
    let mut events = if information.is_empty() {
        Vec::new()
    } else {
        stage_boundary_events(transaction, context, cause, parent, information)?
    };
    let mut batch = propose_zone_changes(
        transaction.state(),
        &ZoneChangeContext {
            catalog: context.pack.catalog(),
            characteristic_rules: context.rules,
        },
        &requests,
    )
    .map_err(|_| EngineFault::ZoneChange)?;
    if let Some((aura, host)) = attachment {
        match super::super::aura_entry::bind(
            transaction.state(),
            context.queries,
            &mut batch,
            aura,
            host,
        )? {
            super::super::aura_entry::EntryBinding::Continue => {}
            super::super::aura_entry::EntryBinding::Prohibited => return Ok(events),
        }
    }
    let mut mutations = vec![MagicEventKind::ZoneChanged(batch.clone())];
    mutations.append(&mut removals);
    mutations.extend(super::super::lingering_static::events(
        transaction.state(),
        context.pack.catalog(),
        &batch,
    )?);
    // Capturing last-known attachment information is part of this same batch.
    // Continue its causal chain rather than starting another command root.
    let (cause, parent) = events.last().map_or((cause, parent), |event| {
        (CauseRef::Event(event.sequence), Some(event.sequence))
    });
    let mut completed = requests.iter().filter(|request| request.completed_cast);
    let completed_cast = completed.next().map(|request| request.object);
    if completed.next().is_some() {
        return Err(EngineFault::ZoneChange);
    }
    events = stage_boundary_events_with_buffer(
        transaction,
        context,
        cause,
        parent,
        mutations,
        events,
        completed_cast,
    )?;
    for request in &requests {
        if let Some(mutation) = super::super::graveyard_spell_permission::use_for_staged_cast(
            context.queries.query(transaction.state()),
            request,
            &batch,
        )? {
            let sequence = events
                .last()
                .ok_or(EngineFault::EmptyEventTransaction)?
                .sequence;
            events.extend(stage_boundary_events(
                transaction,
                context,
                CauseRef::Event(sequence),
                Some(sequence),
                vec![mutation],
            )?);
        }
    }
    if let Some(grant) = grant
        && let Some(mutation) =
            grant.after_arrival(context.queries.query(transaction.state()), &events)?
    {
        let sequence = events
            .last()
            .ok_or(EngineFault::EmptyEventTransaction)?
            .sequence;
        events.extend(stage_boundary_events(
            transaction,
            context,
            CauseRef::Event(sequence),
            Some(sequence),
            vec![mutation],
        )?);
    }
    let rebound = super::super::rebound::exile_events(
        transaction.state(),
        context.pack,
        context.rules,
        &batch,
    )?;
    if !rebound.is_empty() {
        let sequence = events
            .last()
            .ok_or(EngineFault::EmptyEventTransaction)?
            .sequence;
        events.extend(stage_boundary_events(
            transaction,
            context,
            CauseRef::Event(sequence),
            Some(sequence),
            rebound,
        )?);
    }
    Ok(events)
}
