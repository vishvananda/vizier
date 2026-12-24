//! Settle the verified battlefield selection in deterministic, resumable slices.

use vizier_core::{ObjectId, PlayerId};

use super::{Step, resolution_prefix, stage_prepared};
use crate::game::command::InitialPlan;
use crate::game::{BoundaryWork, EngineFault, MagicEngine, random_outcome};
use crate::state::{
    CauseRef, CommittedEvent, EvaluationRequest, MagicEventKind, ObjectCoinFlipEvent,
    ObjectCoinFlipInstruction, ObjectReference, ProgramEvaluation, RulesSource,
};

const INVALID: EngineFault = EngineFault::InvalidInFlightCursor;

pub(super) fn terminal(
    view: &MagicEngine,
    evaluation: &ProgramEvaluation,
) -> Result<(), EngineFault> {
    use vizier_rules::{ActionKind, Operation};
    let program = view
        .pack
        .catalog()
        .program(evaluation.program)
        .ok_or(INVALID)?;
    let cursor = &evaluation.continuation.cursor;
    let next = usize::try_from(cursor.root_next).map_err(|_| INVALID)?;
    if !cursor.frames.is_empty()
        || !matches!(
            next.checked_sub(1)
                .and_then(|start| program.operations.get(start..)),
            Some([
                Operation::ApplyAction {
                    kind: ActionKind::SampleUncalledCoinsPerObject,
                    ..
                },
                Operation::Return,
            ])
        )
    {
        return Err(INVALID);
    }
    Ok(())
}

pub(super) fn instruction(
    objects: &[ObjectReference],
    player: PlayerId,
    regeneration_allowed: bool,
) -> Result<ObjectCoinFlipInstruction, EngineFault> {
    let mut objects = objects
        .iter()
        .map(|object| match object {
            &ObjectReference::Live(id) => Ok(id),
            ObjectReference::LastKnown(_) => Err(INVALID),
        })
        .collect::<Result<Vec<_>, _>>()?;
    objects.sort_unstable();
    let request = ObjectCoinFlipInstruction {
        player,
        objects,
        regeneration_allowed,
        next: 0,
        tails: Vec::new(),
    };
    if !request.valid_progress() {
        return Err(INVALID);
    }
    Ok(request)
}

pub(in crate::game) fn pending(
    evaluation: &ProgramEvaluation,
) -> Option<&ObjectCoinFlipInstruction> {
    match evaluation.requests.front()? {
        EvaluationRequest::ObjectCoinFlips(request) => Some(request),
        _ => None,
    }
}

pub(super) fn charged(evaluation: &ProgramEvaluation) -> u64 {
    pending(evaluation).map_or(0, |request| u64::from(request.next))
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    available: u64,
) -> Result<Step, EngineFault> {
    let Some(EvaluationRequest::ObjectCoinFlips(request)) = evaluation.requests.front_mut() else {
        return Err(INVALID);
    };
    if available == 0 {
        return Ok(Step {
            state: view.state.clone(),
            initial: InitialPlan::default(),
            events: Vec::new(),
            decision: None,
            pending: None,
            complete: false,
            work_required: Some(1),
        });
    }
    if request.complete() {
        return super::destruction::step_coin_batch(view, object, evaluation, cause);
    }
    let resume = usize::from(request.next);
    let count =
        (request.objects.len() - resume).min(usize::try_from(available).unwrap_or(usize::MAX));
    let mut plan = resolution_prefix(view, object);
    let mut rng = view.state.rng;
    for &candidate in &request.objects[resume..resume + count] {
        let (heads, after, event) = random_outcome::binary(view, rng)?;
        let MagicEventKind::RandomOutcome(random) = event else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        plan.before.push(MagicEventKind::ObjectCoinFlip(Box::new(
            ObjectCoinFlipEvent {
                random: *random,
                player: request.player,
                object: candidate,
                ordinal: request.next,
            },
        )));
        if !heads {
            request.tails.push(candidate);
        }
        request.next += 1;
        rng = after;
    }
    let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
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

/// Rebuild the verified choice operands without consuming an RNG position.
pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<(ProgramEvaluation, ObjectCoinFlipInstruction), EngineFault> {
    let query = engine.rules_query();
    let context = super::context::Context::load(query, object)?;
    let mut evaluation = context.new_evaluation(query)?;
    let chunk = context.resume(query, object, &mut evaluation, u64::MAX)?;
    let [
        crate::game::evaluator::ProgramEffect::SampleUncalledCoinsPerObject {
            objects,
            regeneration_allowed,
        },
    ] = chunk.effects.as_slice()
    else {
        return Err(INVALID);
    };
    terminal(engine, &evaluation)?;
    let request = instruction(objects, context.controller(), *regeneration_allowed)?;
    Ok((evaluation, request))
}

/// At checkpoint validation the private boundary journal authenticates every
/// already consumed incarnation and corresponding RNG result.
pub(super) fn validate_work(
    engine: &MagicEngine,
    work: &BoundaryWork,
    object: ObjectId,
    request: &ObjectCoinFlipInstruction,
) -> Result<(), EngineFault> {
    let (_, expected) = rebuild(engine, object)?;
    if expected.objects != request.objects
        || expected.player != request.player
        || expected.regeneration_allowed != request.regeneration_allowed
        || !request.valid_progress()
    {
        return Err(INVALID);
    }
    validate_prefix(request, object, &work.events)
}

fn validate_prefix(
    request: &ObjectCoinFlipInstruction,
    object: ObjectId,
    events: &[CommittedEvent],
) -> Result<(), EngineFault> {
    let mut tails = request.tails.iter().copied().peekable();
    let mut count = 0;
    for event in events {
        let MagicEventKind::ObjectCoinFlip(flip) = &event.kind else {
            continue;
        };
        if event.provenance.source != RulesSource::Object(ObjectReference::Live(object))
            || flip.player != request.player
            || flip.ordinal != count
            || request.objects.get(usize::from(count)) != Some(&flip.object)
            || flip.heads() == (tails.peek() == Some(&flip.object))
        {
            return Err(INVALID);
        }
        if !flip.heads() {
            tails.next();
        }
        count += 1;
    }
    if count != request.next || tails.next().is_some() {
        return Err(INVALID);
    }
    Ok(())
}

/// A trusted checkpoint still verifies the completed request against its
/// committed prefix. Recipient roots obtain the corresponding proof from
/// their admitted view and never import this private journal.
pub(in crate::game) fn validate_committed(engine: &MagicEngine) -> Result<(), EngineFault> {
    if let Some(cursor) = &engine.in_flight
        && let Some(request) = cursor.evaluation.as_ref().and_then(pending)
    {
        committed_events(engine, cursor, request)?;
    }
    Ok(())
}

pub(in crate::game) fn committed_events<'a>(
    engine: &'a MagicEngine,
    cursor: &crate::game::in_flight::InFlightAction,
    request: &ObjectCoinFlipInstruction,
) -> Result<&'a [CommittedEvent], EngineFault> {
    let subject = cursor.subject.object_opt().ok_or(INVALID)?;
    if !request.complete() || !request.valid_progress() {
        return Err(INVALID);
    }
    let (_, expected) = rebuild(engine, subject)?;
    if request.objects != expected.objects
        || request.player != expected.player
        || request.regeneration_allowed != expected.regeneration_allowed
    {
        return Err(INVALID);
    }
    let events = &engine
        .batches()
        .iter()
        .rev()
        .find(|batch| {
            batch.command == cursor.meta.command_id
                && batch.actor == cursor.meta.actor
                && batch
                    .events
                    .iter()
                    .any(|event| matches!(event.kind, MagicEventKind::ObjectCoinFlip(_)))
        })
        .ok_or(INVALID)?
        .events;
    validate_prefix(request, subject, events)?;
    Ok(events)
}
