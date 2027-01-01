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

fn replace_zone_change_requests<'a>(
    transaction: &EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    requests: &'a [ZoneChangeRequest],
) -> Result<
    (
        std::borrow::Cow<'a, [ZoneChangeRequest]>,
        Vec<MagicEventKind>,
    ),
    EngineFault,
> {
    let requests = if !transaction.state().effects().is_empty()
        || !transaction.state().relations().is_empty()
        || context.pack.catalog().programs.replaces_graveyard_moves()
        || requests.iter().any(|request| {
            transaction
                .state()
                .objects()
                .get(request.object)
                .is_some_and(|object| !object.counters.is_empty())
        }) {
        super::super::damage_death_replacement::replace_death_requests(
            transaction.state(),
            context.pack,
            context.rules,
            requests,
        )?
    } else {
        std::borrow::Cow::Borrowed(requests)
    };
    let requests = if context.pack.has_madness() {
        super::super::madness::replace_discard_requests(
            transaction.state(),
            context.pack,
            context.rules,
            requests,
        )
    } else {
        requests
    };
    let requests = if context.pack.has_discard_to_battlefield() {
        super::super::discard_to_battlefield::replace_requests(
            transaction.state(),
            context.pack,
            context.rules,
            requests,
        )?
    } else {
        requests
    };
    let requests = if requests.iter().any(|request| {
        transaction
            .state()
            .active_object(request.object)
            .is_some_and(|object| {
                matches!(
                    &object.role,
                    ObjectRole::Spell(spell)
                        if spell.cast_via != crate::state::CastMethod::Copy
                            && transaction
                                .state()
                                .active_instance()
                                .regions
                                .get(spell.cast_from.region)
                                .is_some_and(|region| region.kind == crate::state::ZoneKind::Graveyard)
                )
            })
    }) {
        super::super::aftermath::replace_stack_departures_cow(
            transaction.state(),
            context.pack,
            requests,
        )
    } else {
        requests
    };
    let mut requests =
        if context.pack.has_uncast_entry_exile() || !transaction.state().effects().is_empty() {
            match super::super::uncast_entry::replace_requests(
                transaction.state(),
                context.pack,
                context.rules,
                &requests,
            )? {
                std::borrow::Cow::Borrowed(_) => requests,
                std::borrow::Cow::Owned(owned) => std::borrow::Cow::Owned(owned),
            }
        } else {
            requests
        };
    // A permanent that can't be sacrificed stays where it is, and so does a
    // permanent or card that the source can't make its player lose (rule
    // 101.2). This holds also for a move that no player chose.
    if requests.iter().any(|request| {
        matches!(
            request.reason,
            crate::state::ZoneMoveReason::Sacrifice | crate::state::ZoneMoveReason::Discard(_)
        )
    }) {
        let kept = context.queries.query(transaction.state());
        if !requests.iter().all(|request| {
            super::super::forbidden_change::admits_move(kept, &context.source, request)
        }) {
            requests.to_mut().retain(|request| {
                super::super::forbidden_change::admits_move(kept, &context.source, request)
            });
        }
    }
    let removals = if context.pack.has_start_your_engines()
        || transaction
            .state()
            .active_instance()
            .players
            .values()
            .any(|player| player.speed.value > 0)
    {
        super::super::speed::retirement_events_cow(transaction.state(), &mut requests)?
    } else {
        Vec::new()
    };
    Ok((requests, removals))
}

pub(super) fn stage_zone_changes_with_attachment(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    requests: &[ZoneChangeRequest],
    attachment: Option<(vizier_core::ObjectId, &crate::state::TargetRef)>,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let holder = if context.pack.reads_exile_record() {
        super::super::exile_record::holder(transaction.state(), context.pack, &context.source)
    } else {
        None
    };
    let instructed = requests;
    let grant = if context.pack.has_top_exile_grant()
        && matches!(
            context.source,
            RulesSource::Object(crate::state::ObjectReference::Live(_))
        ) {
        super::super::top_exile_grant::observe_attempt(
            context.queries.query(transaction.state()),
            &context.source,
            requests,
        )
    } else {
        None
    };
    let (mut requests, mut removals) =
        replace_zone_change_requests(transaction, context, requests)?;
    if requests.is_empty() {
        return stage_boundary_events(transaction, context, cause, parent, removals);
    }
    if transaction.state().has_objects_with_designations() {
        super::super::exile_record::carry_cow(transaction.state(), &mut requests);
    }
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
    let information = if context.pack.has_attachment_information() {
        super::super::attachment_information::captures(
            transaction.state(),
            context.pack,
            context.rules,
            &requests,
        )?
    } else {
        Vec::new()
    };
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
    let shuffle_owners = if context.pack.catalog().programs.replaces_graveyard_moves() {
        super::super::graveyard_exile_rule::shuffled_library_owners(
            transaction.state(),
            context.pack.catalog(),
            context.rules,
            instructed,
            &batch,
        )?
    } else {
        Vec::new()
    };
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
    let mut mutations = if transaction.state().effects().is_empty() {
        Vec::new()
    } else {
        let query = context.queries.query(transaction.state());
        let mut mutations = super::super::play_grant::spend_staged_casts(query, &requests);
        mutations.extend(super::super::play_permission::timed::spent(
            query, &requests,
        ));
        mutations
    };
    if context.pack.has_event_bodies() {
        let query = context.queries.query(transaction.state());
        super::super::event_body::exiles(query, &mut mutations, &requests)?;
    }
    let attachments = if requests.iter().any(|request| request.entry_host.is_some()) {
        super::super::aura_entry::requested_attachments(
            transaction.state(),
            context.queries,
            &batch,
            &requests,
        )?
    } else {
        Vec::new()
    };
    let lingering = if context.pack.has_lingering_static() {
        super::super::lingering_static::events(transaction.state(), context.pack.catalog(), &batch)?
    } else {
        Vec::new()
    };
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
    let has_request_followup = requests.iter().any(|request| {
        matches!(
            request.exile_body,
            Some(crate::state::ExileBody::DelayedReturn(_))
        ) || request.graveyard_cast_grant.is_some()
            || request.resolved_epic
            || request.exiled_with.is_some()
    });
    let has_marked_spell_exile = events
        .iter()
        .skip(pre_events_len)
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(batch),
            _ => None,
        })
        .nth(nth_zone_change)
        .is_some_and(|batch| {
            batch.transitions.iter().any(|transition| {
                matches!(transition.last_known.object.role, ObjectRole::Spell(_))
                    && transition.successors.iter().any(|successor| {
                        successor
                            .object
                            .representation
                            .card_like()
                            .and_then(|card| card.face.cast_method)
                            .is_some()
                    })
            })
        });
    if !shuffle_owners.is_empty()
        || grant.is_some()
        || holder.is_some()
        || has_request_followup
        || has_marked_spell_exile
    {
        stage_zone_change_followups(
            transaction,
            context,
            &mut events,
            pre_events_len,
            nth_zone_change,
            shuffle_owners,
            grant,
            holder,
            instructed,
            &requests,
        )?;
    }
    Ok(events)
}

#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "outlined rare zone-change followup passes"
)]
fn stage_zone_change_followups(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    events: &mut Vec<CommittedEvent>,
    pre_events_len: usize,
    nth_zone_change: usize,
    shuffle_owners: Vec<vizier_core::PlayerId>,
    grant: Option<super::super::top_exile_grant::ExileAttempt>,
    holder: Option<vizier_core::ObjectId>,
    instructed: &[ZoneChangeRequest],
    requests: &[ZoneChangeRequest],
) -> Result<(), EngineFault> {
    for owner in shuffle_owners {
        let shuffle = super::super::shuffle::library_event(transaction.state(), owner)?;
        append_followup_events(transaction, context, events, vec![shuffle])?;
    }
    let Some(batch_index) = events
        .iter()
        .enumerate()
        .skip(pre_events_len)
        .filter(|(_, event)| matches!(event.kind, MagicEventKind::ZoneChanged(_)))
        .nth(nth_zone_change)
        .map(|(index, _)| index)
    else {
        return Ok(());
    };
    for request in requests {
        let MagicEventKind::ZoneChanged(batch) = &events[batch_index].kind else {
            unreachable!("validated zone change batch index");
        };
        let mutation = super::super::graveyard_spell_permission::use_for_staged_cast(
            context.queries.query(transaction.state()),
            request,
            batch,
        )?;
        if let Some(mutation) = mutation {
            append_followup_events(transaction, context, events, vec![mutation])?;
        }
    }
    for request in requests {
        let MagicEventKind::ZoneChanged(batch) = &events[batch_index].kind else {
            unreachable!("validated zone change batch index");
        };
        let mutation = super::super::graveyard_spell_permission::entry_for_staged_cast(
            context.queries.query(transaction.state()),
            request,
            batch,
        )?;
        if let Some(mutation) = mutation {
            append_followup_events(transaction, context, events, vec![mutation])?;
        }
    }
    for request in requests {
        let MagicEventKind::ZoneChanged(batch) = &events[batch_index].kind else {
            unreachable!("validated zone change batch index");
        };
        let mutation = super::super::play_rider::for_staged_cast(
            context.queries.query(transaction.state()),
            request,
            batch,
        )?;
        if let Some(mutation) = mutation {
            append_followup_events(transaction, context, events, vec![mutation])?;
        }
    }
    if let Some(grant) = grant
        && let Some(mutation) =
            grant.after_arrival(context.queries.query(transaction.state()), events)?
    {
        append_followup_events(transaction, context, events, vec![mutation])?;
    }
    let returns = {
        let MagicEventKind::ZoneChanged(batch) = &events[batch_index].kind else {
            unreachable!("validated zone change batch index");
        };
        super::super::damage_death_replacement::registrations(
            context.queries.query(transaction.state()),
            requests,
            batch,
        )?
    };
    if !returns.is_empty() {
        append_followup_events(transaction, context, events, returns)?;
    }
    let records = {
        let MagicEventKind::ZoneChanged(batch) = &events[batch_index].kind else {
            unreachable!("validated zone change batch index");
        };
        super::super::exile_record::arrivals(
            transaction.state(),
            holder,
            instructed,
            requests,
            batch,
        )
    };
    for (holder, cards) in records {
        let Some(mutation) =
            super::super::exile_record::entries(transaction.state(), holder, &cards)
        else {
            continue;
        };
        append_followup_events(transaction, context, events, vec![mutation])?;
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
        append_followup_events(transaction, context, events, replaced)?;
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
        append_followup_events(transaction, context, events, rebound)?;
    }
    let epic = {
        let MagicEventKind::ZoneChanged(batch) = &events[batch_index].kind else {
            unreachable!("validated zone change batch index");
        };
        super::super::epic::resolved_events(
            transaction.state(),
            context.pack,
            context.rules,
            requests,
            batch,
        )?
    };
    if !epic.is_empty() {
        append_followup_events(transaction, context, events, epic)?;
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
        append_followup_events(transaction, context, events, paradigm)?;
    }
    Ok(())
}

#[cold]
#[inline(never)]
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
