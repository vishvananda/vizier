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
    let holder =
        super::super::exile_record::holder(transaction.state(), context.pack, &context.source);
    let instructed = requests;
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
        requests,
    );
    let requests = super::super::discard_to_battlefield::replace_requests(
        transaction.state(),
        context.pack,
        context.rules,
        requests,
    )?;
    let requests = super::super::aftermath::replace_stack_departures_cow(
        transaction.state(),
        context.pack,
        requests,
    );
    let mut requests = match super::super::uncast_entry::replace_requests(
        transaction.state(),
        context.pack,
        context.rules,
        &requests,
    )? {
        std::borrow::Cow::Borrowed(_) => requests,
        std::borrow::Cow::Owned(owned) => std::borrow::Cow::Owned(owned),
    };
    // A permanent that can't be sacrificed stays where it is, and so does a
    // permanent or card that the source can't make its player lose (rule
    // 101.2). This holds also for a move that no player chose.
    let kept = context.queries.query(transaction.state());
    if !requests
        .iter()
        .all(|request| super::super::forbidden_change::admits_move(kept, &context.source, request))
    {
        requests.to_mut().retain(|request| {
            super::super::forbidden_change::admits_move(kept, &context.source, request)
        });
    }
    let mut removals =
        super::super::speed::retirement_events_cow(transaction.state(), &mut requests)?;
    if requests.is_empty() {
        return stage_boundary_events(transaction, context, cause, parent, removals);
    }
    super::super::exile_record::carry_cow(transaction.state(), &mut requests);
    // The replacement names the object whose record takes the card.
    let requests = crate::state::replace_graveyard_requests(
        transaction.state(),
        &ZoneChangeContext {
            catalog: context.pack.catalog(),
            characteristic_rules: context.rules,
        },
        &requests,
    )
    .map_err(|_| EngineFault::ZoneChange)?;
    let information = super::super::attachment_information::captures(
        transaction.state(),
        context.pack,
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
    let shuffle_owners = super::super::graveyard_exile_rule::shuffled_library_owners(
        transaction.state(),
        context.pack.catalog(),
        context.rules,
        instructed,
        &batch,
    )?;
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
    // A cast under a grant with a count of uses takes one of them. The grant
    // is changed before the move, which replaces the card that it names (rule
    // 400.7) and so changes the effect itself.
    let query = context.queries.query(transaction.state());
    let mut mutations = super::super::play_grant::spend_staged_casts(query, &requests);
    mutations.extend(super::super::play_permission::timed::spent(
        query, &requests,
    ));
    super::super::event_body::exiles(query, &mut mutations, &requests)?;
    let attachments = super::super::aura_entry::requested_attachments(
        transaction.state(),
        context.queries,
        &batch,
        &requests,
    )?;
    let lingering = super::super::lingering_static::events(
        transaction.state(),
        context.pack.catalog(),
        &batch,
    )?;
    let pre_events_len = events.len();
    let nth_zone_change = mutations
        .iter()
        .filter(|mutation| matches!(mutation, MagicEventKind::ZoneChanged(_)))
        .count();
    mutations.push(MagicEventKind::ZoneChanged(batch));
    mutations.extend(attachments);
    mutations.append(&mut removals);
    mutations.extend(lingering);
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
    for owner in shuffle_owners {
        let shuffle = super::super::shuffle::library_event(transaction.state(), owner)?;
        append_followup_events(transaction, context, &mut events, vec![shuffle])?;
    }
    let Some(batch_index) = events
        .iter()
        .enumerate()
        .skip(pre_events_len)
        .filter(|(_, event)| matches!(event.kind, MagicEventKind::ZoneChanged(_)))
        .nth(nth_zone_change)
        .map(|(index, _)| index)
    else {
        return Ok(events);
    };
    for request in requests.iter() {
        let MagicEventKind::ZoneChanged(batch) = &events[batch_index].kind else {
            unreachable!("validated zone change batch index");
        };
        let mutation = super::super::graveyard_spell_permission::use_for_staged_cast(
            context.queries.query(transaction.state()),
            request,
            batch,
        )?;
        if let Some(mutation) = mutation {
            append_followup_events(transaction, context, &mut events, vec![mutation])?;
        }
    }
    for request in requests.iter() {
        let MagicEventKind::ZoneChanged(batch) = &events[batch_index].kind else {
            unreachable!("validated zone change batch index");
        };
        let mutation = super::super::graveyard_spell_permission::entry_for_staged_cast(
            context.queries.query(transaction.state()),
            request,
            batch,
        )?;
        if let Some(mutation) = mutation {
            append_followup_events(transaction, context, &mut events, vec![mutation])?;
        }
    }
    for request in requests.iter() {
        let MagicEventKind::ZoneChanged(batch) = &events[batch_index].kind else {
            unreachable!("validated zone change batch index");
        };
        let mutation = super::super::play_rider::for_staged_cast(
            context.queries.query(transaction.state()),
            request,
            batch,
        )?;
        if let Some(mutation) = mutation {
            append_followup_events(transaction, context, &mut events, vec![mutation])?;
        }
    }
    if let Some(grant) = grant
        && let Some(mutation) =
            grant.after_arrival(context.queries.query(transaction.state()), &events)?
    {
        append_followup_events(transaction, context, &mut events, vec![mutation])?;
    }
    let records = {
        let MagicEventKind::ZoneChanged(batch) = &events[batch_index].kind else {
            unreachable!("validated zone change batch index");
        };
        super::super::exile_record::arrivals(
            transaction.state(),
            holder,
            instructed,
            &requests,
            batch,
        )
    };
    for (holder, cards) in records {
        let Some(mutation) =
            super::super::exile_record::entries(transaction.state(), holder, &cards)
        else {
            continue;
        };
        append_followup_events(transaction, context, &mut events, vec![mutation])?;
    }
    let replaced = {
        let MagicEventKind::ZoneChanged(batch) = &events[batch_index].kind else {
            unreachable!("validated zone change batch index");
        };
        super::super::resolves_instead::exile_events(
            transaction.state(),
            context.pack,
            context.rules,
            batch,
        )?
    };
    if !replaced.is_empty() {
        append_followup_events(transaction, context, &mut events, replaced)?;
    }
    let rebound = {
        let MagicEventKind::ZoneChanged(batch) = &events[batch_index].kind else {
            unreachable!("validated zone change batch index");
        };
        super::super::rebound::exile_events(
            transaction.state(),
            context.pack,
            context.rules,
            batch,
        )?
    };
    if !rebound.is_empty() {
        append_followup_events(transaction, context, &mut events, rebound)?;
    }
    let epic = {
        let MagicEventKind::ZoneChanged(batch) = &events[batch_index].kind else {
            unreachable!("validated zone change batch index");
        };
        super::super::epic::resolved_events(
            transaction.state(),
            context.pack,
            context.rules,
            &requests,
            batch,
        )?
    };
    if !epic.is_empty() {
        append_followup_events(transaction, context, &mut events, epic)?;
    }
    let paradigm = {
        let MagicEventKind::ZoneChanged(batch) = &events[batch_index].kind else {
            unreachable!("validated zone change batch index");
        };
        super::super::paradigm::exile_events(
            transaction.state(),
            context.pack,
            context.rules,
            batch,
        )?
    };
    if !paradigm.is_empty() {
        append_followup_events(transaction, context, &mut events, paradigm)?;
    }
    Ok(events)
}

fn append_followup_events(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    events: &mut Vec<CommittedEvent>,
    mutations: Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let sequence = events
        .last()
        .ok_or(EngineFault::EmptyEventTransaction)?
        .sequence;
    events.extend(stage_boundary_events(
        transaction,
        context,
        CauseRef::Event(sequence),
        Some(sequence),
        mutations,
    )?);
    Ok(())
}
