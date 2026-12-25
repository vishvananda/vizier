//! Mill each live top through the checked zone owner and use only its arrivals.

use vizier_content_magic::PermanentType;
use vizier_core::{ObjectId, PlayerId};

use super::{Step, context::Context, resolution_prefix, stage_prepared};
use crate::game::command::InitialPlan;
use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
use crate::game::query::RulesQuery;
use crate::game::{BoundaryWork, EngineFault, MagicEngine, sacrifice, zone_move};
use crate::state::{
    CauseRef, EvaluationRequest, LibraryMillWalk, MagicEventKind, ObjectLocation, ObjectReference,
    ProgramEvaluation, RulesSource, TargetRef, ZoneKind, ZoneSuccessor,
};

const INVALID: EngineFault = EngineFault::InvalidInFlightCursor;

pub(super) fn begin(
    view: &MagicEngine,
    controller: PlayerId,
    evaluation: &mut ProgramEvaluation,
    effects: &[ProgramEffect],
) -> Result<Option<Step>, EngineFault> {
    let [
        ProgramEffect::CoreAction(CoreActionEffect::MillUntilAndReanimate {
            player,
            maximum_arrivals,
        }),
    ] = effects
    else {
        return Ok(None);
    };
    let (program, _) = view
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if !vizier_content_magic::library_mill_walk::matches_program(program)
        || !view
            .rules_query()
            .players_are_opponents(controller, *player)
    {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    evaluation
        .requests
        .push_back(EvaluationRequest::LibraryMillWalk(instruction(
            *player,
            *maximum_arrivals,
        )));
    Ok(Some(Step {
        state: view.state.clone(),
        initial: InitialPlan::default(),
        events: Vec::new(),
        decision: None,
        pending: None,
        complete: false,
        work_required: None,
    }))
}

fn instruction(player: PlayerId, maximum_arrivals: i64) -> LibraryMillWalk {
    LibraryMillWalk {
        player,
        maximum_arrivals,
        visits: 0,
        arrivals: 0,
        creature: None,
    }
}

pub(super) fn pending(evaluation: &ProgramEvaluation) -> Option<&LibraryMillWalk> {
    let EvaluationRequest::LibraryMillWalk(request) = evaluation.requests.front()? else {
        return None;
    };
    Some(request)
}

pub(in crate::game) fn entry_receipt(evaluation: &ProgramEvaluation) -> Option<LibraryMillWalk> {
    let mut requests = evaluation.requests.iter();
    if !matches!(
        requests.next(),
        Some(EvaluationRequest::EntryInteger(_) | EvaluationRequest::EntryDevour(_))
    ) {
        return None;
    }
    let EvaluationRequest::LibraryMillWalk(walk) = requests.next()? else {
        return None;
    };
    (requests.next().is_none() && walk.creature.is_some()).then_some(*walk)
}

pub(super) fn charged(evaluation: &ProgramEvaluation) -> u64 {
    pending(evaluation).map_or(0, |request| request.visits)
}

fn stopped(request: LibraryMillWalk) -> bool {
    request.creature.is_some() || request.arrivals >= request.maximum_arrivals
}

fn observe_arrival(
    query: RulesQuery<'_>,
    request: &mut LibraryMillWalk,
    arrival: Option<&ZoneSuccessor>,
) -> Result<(), EngineFault> {
    request.visits = request.visits.checked_add(1).ok_or(INVALID)?;
    if let Some(arrival) = arrival {
        request.arrivals = request.arrivals.checked_add(1).ok_or(INVALID)?;
        if query.object_has_permanent_type(arrival.object.id, PermanentType::Creature)? {
            request.creature = Some(arrival.object.id);
        }
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    context: &Context<'_>,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    available: u64,
) -> Result<Step, EngineFault> {
    let Some(EvaluationRequest::LibraryMillWalk(request)) = evaluation.requests.front_mut() else {
        return Err(INVALID);
    };
    let query = view.rules_query();
    let library = query.location(ZoneKind::Library, Some(request.player));
    // "Mills a card" can be replaced by a mill of more cards.
    let window = crate::game::counted_replacement::milled_cards(query, request.player, 1)?;
    let cards: Vec<_> = query
        .objects_in(library)
        .iter()
        .rev()
        .take(if stopped(*request) { 0 } else { window })
        .copied()
        .collect();
    if cards.is_empty() {
        return finish(view, object, context, evaluation, cause, available);
    }
    if available == 0 {
        return Ok(yield_work(view, 1));
    }
    let graveyard = query.location(ZoneKind::Graveyard, Some(request.player));
    let movements = cards
        .iter()
        .map(|card| {
            zone_move::plan(query, &TargetRef::Object(*card), graveyard, request.player)?
                .ok_or(INVALID)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut plan = resolution_prefix(view, object);
    plan.before_zone_change_batches.push(movements);
    let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
    let after = view.query_environment().query(&state);
    // The supported library departures all remove an object. A replacement
    // that returns it to the library needs the mandatory-loop procedure.
    if after.objects_in(library).len() >= query.objects_in(library).len() {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    for card in &cards {
        let origin = std::slice::from_ref(card);
        let arrival = zone_move::committed_arrivals(&events, origin, graveyard)
            .next()
            .map(|(_, arrival)| arrival);
        observe_arrival(after, request, arrival)?;
    }
    Ok(Step {
        state,
        initial,
        events,
        decision: None,
        pending: None,
        complete: false,
        work_required: None,
    })
}

fn finish(
    view: &MagicEngine,
    object: ObjectId,
    context: &Context<'_>,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    available: u64,
) -> Result<Step, EngineFault> {
    let required = required(view, evaluation)?;
    if available < required {
        return Ok(yield_work(view, required));
    }
    let Some(request) = pending(evaluation).copied() else {
        return Err(INVALID);
    };
    let query = view.rules_query();
    if request.creature.is_some()
        && let ObjectReference::Live(source) = context.source(query, object)?
        && query.controller(source) == Some(context.controller())
        && let Some(movement) = sacrifice::request(query, &TargetRef::Object(source))?
    {
        let mut plan = resolution_prefix(view, object);
        plan.before_zone_change_batches.push(vec![movement]);
        let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
        return Ok(Step {
            state,
            initial,
            events,
            decision: None,
            pending: None,
            complete: false,
            work_required: None,
        });
    }
    let before_payoff = evaluation.clone();
    if let Ok(initial) = payoff(view, object, context, evaluation, request)? {
        let (state, events) = view.preview_initial_mutations(
            &view.state,
            RulesSource::Object(ObjectReference::Live(object)),
            cause,
            initial.mutations.clone(),
        )?;
        return Ok(Step {
            state,
            initial,
            events,
            decision: None,
            pending: None,
            complete: true,
            work_required: None,
        });
    }
    // The committed mill and sacrifice are already staged. The prompt
    // opens a new boundary, so compute entry against its timestamp.
    let mut entry_view = view.clone();
    entry_view.state.next_timestamp =
        crate::state::Timestamp(view.state.next_timestamp.0.checked_add(1).ok_or(INVALID)?);
    *evaluation = before_payoff;
    let Err(entry) = payoff(&entry_view, object, context, evaluation, request)? else {
        return Err(INVALID);
    };
    evaluation.requests.push_back(entry);
    evaluation
        .requests
        .push_back(EvaluationRequest::LibraryMillWalk(request));
    super::request::step(view, object, context, evaluation, cause)
}

fn payoff(
    view: &MagicEngine,
    object: ObjectId,
    context: &Context<'_>,
    evaluation: &mut ProgramEvaluation,
    request: LibraryMillWalk,
) -> Result<Result<InitialPlan, EvaluationRequest>, EngineFault> {
    evaluation.requests.clear();
    let query = view.rules_query();
    let work = required(view, evaluation)?;
    let chunk = context.resume(query, object, evaluation, work)?;
    if !chunk.complete || !chunk.effects.is_empty() {
        return Err(INVALID);
    }
    let mut plan = context.plan_evaluation(view, object, evaluation, Vec::new(), true)?;
    if let Some(card) = request.creature
        && let Some(movement) = zone_move::plan(
            query,
            &TargetRef::Object(card),
            query.location(ZoneKind::Battlefield, None),
            context.controller(),
        )?
    {
        plan.middle_zone_change_batches.push(vec![movement]);
    }
    super::freeze_entry_plan(view, super::initial_mutations(plan), true, &[])
}

fn yield_work(view: &MagicEngine, required: u64) -> Step {
    Step {
        state: view.state.clone(),
        initial: InitialPlan::default(),
        events: Vec::new(),
        decision: None,
        pending: None,
        complete: false,
        work_required: Some(required),
    }
}

pub(super) fn required(
    view: &MagicEngine,
    evaluation: &ProgramEvaluation,
) -> Result<u64, EngineFault> {
    let (program, _) = view
        .pack
        .verified_program(evaluation.program)
        .ok_or(INVALID)?;
    evaluation
        .continuation
        .next_operation_work(view.pack.ruleset(), program)
        .map_err(|_| INVALID)
}

pub(super) fn validate_work(
    engine: &MagicEngine,
    work: &BoundaryWork,
    object: ObjectId,
    request: LibraryMillWalk,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    let context = Context::load(query, object)?;
    let (_, mut expected) = rebuild(engine, object, &context)?;
    let after = engine.query_environment().query(&work.working_state);
    let library = query.location(ZoneKind::Library, Some(expected.player));
    let graveyard = query.location(ZoneKind::Graveyard, Some(expected.player));
    validate_arrivals(
        work,
        after,
        query.objects_in(library),
        library,
        graveyard,
        &mut expected,
    )?;
    if request != expected || !request.valid_progress() {
        return Err(INVALID);
    }
    Ok(())
}

fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    context: &Context<'_>,
) -> Result<(ProgramEvaluation, LibraryMillWalk), EngineFault> {
    use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
    let query = engine.rules_query();
    let mut evaluation = context.new_evaluation(query)?;
    let chunk = context.resume(query, object, &mut evaluation, u64::MAX)?;
    let [
        ProgramEffect::CoreAction(CoreActionEffect::MillUntilAndReanimate {
            player,
            maximum_arrivals,
        }),
    ] = chunk.effects.as_slice()
    else {
        return Err(INVALID);
    };
    Ok((evaluation, instruction(*player, *maximum_arrivals)))
}

pub(in crate::game) fn rebuild_entry(
    engine: &MagicEngine,
    object: ObjectId,
    request: LibraryMillWalk,
) -> Result<ProgramEvaluation, EngineFault> {
    let query = engine.rules_query();
    let context = Context::load(query, object)?;
    let (mut evaluation, expected) = rebuild(engine, object, &context)?;
    let creature = request.creature.ok_or(INVALID)?;
    if expected.player != request.player
        || expected.maximum_arrivals != request.maximum_arrivals
        || !request.valid_progress()
        || !query.is_resolving_object(object)
        || !query.object(creature).is_some_and(|row| {
            row.location == query.location(ZoneKind::Graveyard, Some(request.player))
        })
        || !query.object_has_permanent_type(creature, PermanentType::Creature)?
    {
        return Err(INVALID);
    }
    let Err(entry) = payoff(engine, object, &context, &mut evaluation, request)? else {
        return Err(INVALID);
    };
    evaluation.requests.push_back(entry);
    evaluation
        .requests
        .push_back(EvaluationRequest::LibraryMillWalk(request));
    Ok(evaluation)
}

pub(in crate::game) fn restore_entry(
    engine: &MagicEngine,
    stack: ObjectId,
    player: PlayerId,
    creature: ObjectId,
    visits: u64,
    arrivals: i64,
) -> Result<ProgramEvaluation, EngineFault> {
    let context = Context::load(engine.rules_query(), stack)?;
    let (_, mut request) = rebuild(engine, stack, &context)?;
    if request.player != player {
        return Err(INVALID);
    }
    request.creature = Some(creature);
    request.visits = visits;
    request.arrivals = arrivals;
    rebuild_entry(engine, stack, request)
}

pub(in crate::game) fn rebuild_retained_entry(
    engine: &MagicEngine,
    stack: ObjectId,
) -> Result<Option<ProgramEvaluation>, EngineFault> {
    let Some(cursor) = engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject.object_opt() == Some(stack))
    else {
        return Ok(None);
    };
    cursor
        .evaluation
        .as_ref()
        .and_then(entry_receipt)
        .map(|receipt| rebuild_entry(engine, stack, receipt))
        .transpose()
}

fn validate_arrivals(
    work: &BoundaryWork,
    after: RulesQuery<'_>,
    starting_objects: &[ObjectId],
    library: ObjectLocation,
    graveyard: ObjectLocation,
    expected: &mut LibraryMillWalk,
) -> Result<(), EngineFault> {
    let mut tops = starting_objects.iter().rev();
    for event in &work.events {
        if let MagicEventKind::ZoneChanged(batch) = &event.kind {
            if stopped(*expected) {
                return Err(INVALID);
            }
            for transition in &batch.transitions {
                if transition.from.location != library
                    || tops.next() != Some(&transition.old_object)
                {
                    return Err(INVALID);
                }
                let arrival = transition
                    .successors
                    .iter()
                    .find(|row| row.to.location == graveyard);
                observe_arrival(after, expected, arrival)?;
            }
        }
    }
    if after.objects_in(library) != &starting_objects[..tops.len()] {
        return Err(INVALID);
    }
    Ok(())
}

pub(in crate::game) fn validate_committed(engine: &MagicEngine) -> Result<(), EngineFault> {
    if let Some(cursor) = &engine.in_flight
        && let Some(request) = cursor.evaluation.as_ref().and_then(entry_receipt)
    {
        committed_entry(engine, cursor, request)?;
    }
    Ok(())
}

fn committed_entry(
    engine: &MagicEngine,
    cursor: &crate::game::in_flight::InFlightAction,
    receipt: LibraryMillWalk,
) -> Result<(), EngineFault> {
    let stack = cursor.subject.object_opt().ok_or(INVALID)?;
    rebuild_entry(engine, stack, receipt)?;
    let query = engine.rules_query();
    let library = query.location(ZoneKind::Library, Some(receipt.player));
    let graveyard = query.location(ZoneKind::Graveyard, Some(receipt.player));
    let mut expected = instruction(receipt.player, receipt.maximum_arrivals);
    let batch = engine
        .batches()
        .iter()
        .rev()
        .find(|batch| {
            batch.command == cursor.meta.command_id
                && batch.actor == cursor.meta.actor
                && batch.events.iter().any(|event| {
                    matches!(&event.kind, MagicEventKind::ZoneChanged(batch)
                if batch.transitions.iter().any(|transition| transition.from.location == library))
                })
        })
        .ok_or(INVALID)?;
    for event in &batch.events {
        if let MagicEventKind::ZoneChanged(batch) = &event.kind {
            let mill_stopped = stopped(expected);
            for transition in batch
                .transitions
                .iter()
                .filter(|transition| transition.from.location == library)
            {
                if mill_stopped
                    || event.provenance.source != RulesSource::Object(ObjectReference::Live(stack))
                {
                    return Err(INVALID);
                }
                let arrival = transition
                    .successors
                    .iter()
                    .find(|row| row.to.location == graveyard);
                observe_arrival(query, &mut expected, arrival)?;
            }
        }
    }
    if receipt != expected {
        return Err(INVALID);
    }
    Ok(())
}
