//! Recover an ordered library remainder from the resolving occurrence's grants.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::evaluator::EvaluationContinuationExt as _;
use vizier_content_magic::bound_library_remainder::{self, RemainderOrder};
use vizier_core::{ObjectId, PlayerId};

use crate::game::{EngineFault, MagicEngine, knowledge::ObjectKnowledgeSpec};
use crate::state::{EvaluationValue, ObjectReference, ProgramEvaluation, RulesSource, ZoneKind};

pub(in crate::game) fn pending(engine: &MagicEngine, evaluation: &ProgramEvaluation) -> bool {
    super::object_selection::current(evaluation.requests.front())
        .is_ok_and(|choice| choice.policy.ordered)
        && evaluation.continuation.cursor.frames.is_empty()
        && descriptor(engine, evaluation).is_some_and(|order| {
            usize::try_from(evaluation.continuation.cursor.root_next) == Ok(order.resume)
        })
}

fn descriptor(engine: &MagicEngine, evaluation: &ProgramEvaluation) -> Option<RemainderOrder> {
    let (program, _) = engine.pack.verified_program(evaluation.program)?;
    bound_library_remainder::decode(program)
}

/// The initial offer of a private hand selection in an announced mode.
/// The offer is the complete window, including cards which will later be
/// ordered. Its source must survive reconstruction of the first pause.
pub(in crate::game) fn modal_hand_window(
    engine: &MagicEngine,
    object: ObjectId,
    mode: u32,
) -> Option<vizier_content_magic::bound_library_inspection::InspectedSelection> {
    let evaluation = super::modal_prefix::rebuild(engine, object, Some(mode)).ok()?;
    let (program, _) = engine.pack.verified_program(evaluation.program)?;
    bound_library_remainder::private_hand_window(program)
}

pub(in crate::game) fn mode_bound(
    engine: &MagicEngine,
    object: ObjectId,
    mode_position: Option<u32>,
) -> Option<u16> {
    let evaluation = super::modal_prefix::rebuild(engine, object, mode_position).ok()?;
    Some(descriptor(engine, &evaluation)?.maximum)
}

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    mode_position: Option<u32>,
) -> Result<ProgramEvaluation, EngineFault> {
    let query = engine.rules_query();
    let context = super::context::Context::load(query, object)?;
    let mut evaluation = super::modal_prefix::rebuild(engine, object, mode_position)?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let order = bound_library_remainder::decode(program)
        .filter(|_| context.controller() == chooser)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let remaining = live_observation(engine, object, chooser, order.maximum)?;
    let continuation = &mut evaluation.continuation;
    // The cursor skips the capture of the controller that `decode` admits.
    if let Some(vizier_rules::Operation::Capture { capture_tag, .. }) = program.operations.first() {
        continuation
            .state
            .captures
            .insert(*capture_tag, EvaluationValue::Player(chooser));
    }
    continuation.cursor.root_next =
        u32::try_from(order.start).map_err(|_| EngineFault::InvalidInFlightCursor)?;
    let register = usize::from(order.remaining.index);
    if register >= continuation.registers.values.len() {
        continuation
            .registers
            .values
            .resize_with(register + 1, || None);
    }
    continuation.registers.values[register] = Some(EvaluationValue::ObjectSet(remaining));
    // Moving the ordered cards can visit a loop inside a simultaneous batch.
    // Budget only the suffix, including every nested operation.
    continuation.state.remaining_work =
        super::work::block_work(engine.pack.ruleset(), &program.operations[order.start..])
            .ok_or(EngineFault::ProgramEvaluation)?;
    for _ in order.start..order.resume {
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        let chunk = context.resume(query, object, &mut evaluation, work)?;
        if chunk.complete || chunk.fizzled {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if let Some(requests) = super::request::evaluated_requests(&chunk.effects, chooser) {
            evaluation.requests = requests;
        }
    }
    super::staged_prefix::restore_recorded(engine, &mut evaluation)?;
    if !pending(engine, &evaluation) || evaluation.requests.len() != 1 {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    super::request::validate(engine, &evaluation)?;
    Ok(evaluation)
}

fn live_observation(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    maximum: u16,
) -> Result<Vec<ObjectReference>, EngineFault> {
    let query = engine.rules_query();
    let library = engine.location(ZoneKind::Library, Some(chooser));
    let source = RulesSource::Object(ObjectReference::Live(object));
    let knowledge = &query.active_game().knowledge.viewers;
    let grants = &knowledge
        .get(&chooser)
        .ok_or(EngineFault::InvalidInFlightChoices)?
        .object_grants;
    let mut remaining = grants
        .iter()
        .filter(|grant| {
            grant.source == source
                && grant
                    .facts
                    .contains(ObjectKnowledgeSpec::SELECTED_POSITION.facts)
                && query
                    .object(grant.object)
                    .is_some_and(|state| state.location == library)
        })
        .collect::<Vec<_>>();
    remaining.sort_unstable_by_key(|grant| grant.id);
    if !(2..=usize::from(maximum)).contains(&remaining.len()) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(remaining
        .into_iter()
        .map(|grant| ObjectReference::Live(grant.object))
        .collect())
}

pub(in crate::game) fn equivalent(
    engine: &MagicEngine,
    left: &ProgramEvaluation,
    right: &ProgramEvaluation,
) -> bool {
    // The initial choice still holds the entire observed set. Only an
    // exact replay of that mode may supply the pending hand selection.
    if left.mode_ordinal.is_some()
        && super::object_selection::current(left.requests.front()).is_ok_and(|choice| {
            !choice.policy.ordered && choice.library_owner == Some(choice.player)
        })
        && left == right
        && engine
            .pack
            .verified_program(left.program)
            .and_then(|(program, _)| bound_library_remainder::private_hand_window(program))
            .is_some()
    {
        return true;
    }
    if left.program != right.program || !pending(engine, left) || !pending(engine, right) {
        return false;
    }
    let Some((program, _)) = engine.pack.verified_program(left.program) else {
        return false;
    };
    let Some(order) = bound_library_remainder::decode(program) else {
        return false;
    };
    let Some(required) =
        super::work::block_work(engine.pack.ruleset(), &program.operations[order.resume..])
    else {
        return false;
    };
    if left.continuation.state.remaining_work < required
        || right.continuation.state.remaining_work < required
    {
        return false;
    }
    // Only the controller is live across LoadCapture. The earlier selection
    // and the temporary order operands have no later reads.
    let canonical = |value: &ProgramEvaluation| {
        let mut value = value.clone();
        let state = &mut value.continuation.state;
        state.remaining_work = 0;
        state
            .captures
            .remove(&vizier_rules::SELECTED_OBJECTS_CAPTURE);
        state
            .invalid_captures
            .remove(&vizier_rules::SELECTED_OBJECTS_CAPTURE);
        state
            .invalid_registers
            .retain(|index| *index == order.chooser.index);
        let chooser = usize::from(order.chooser.index);
        value.continuation.registers.values.truncate(chooser + 1);
        value.continuation.registers.values[..chooser].fill(None);
        value
    };
    canonical(left) == canonical(right)
}
