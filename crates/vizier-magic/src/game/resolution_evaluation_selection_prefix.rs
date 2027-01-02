//! Rebuild an initial object selection from its typed operands and retained state.
//! Rebuild committed public choices without reapplying earlier effects.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::ProgramEvaluation;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Operation};

#[path = "resolution_evaluation_optional_hand_prefix.rs"]
mod optional_hand;

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild_for(engine, object, Some(chooser), None)
}

/// `rebuild` for an offer that names its mode.
pub(in crate::game) fn rebuild_in_mode(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    mode_position: Option<u32>,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild_for(engine, object, Some(chooser), mode_position)
}

/// The selection, and a check of its chooser if the caller knows the player.
pub(super) fn rebuild_for(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
    mode_position: Option<u32>,
) -> Result<ProgramEvaluation, EngineFault> {
    if mode_position.is_none()
        && let Some(chooser) = chooser
        && let Some(evaluation) = optional_hand::try_rebuild(engine, object, chooser)
    {
        return Ok(evaluation);
    }
    if let Some(result) = super::attached_choice_prefix::try_rebuild(engine, object, chooser) {
        return result;
    }
    let context = super::context::Context::load(engine.rules_query(), object)?;
    let selects = |operation: &Operation| selects_objects(operation);
    let mut evaluation =
        if let Some(spliced) = super::splice::waiting(engine, &context, object, &selects)? {
            spliced
        } else {
            let position =
                super::modal_prefix::position(engine, &context, object, mode_position, &selects)?;
            super::modal_prefix::rebuild(engine, object, position)?
        };
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let committed_pump = super::optional_equipment::has_committed_pump(engine, object, program)?;
    // Below, only a committed pump repeats. The state has each other effect.
    super::staged_prefix::start_past(
        engine,
        &context,
        object,
        &mut evaluation,
        &selects,
        &|operation| {
            super::read_only_operation(operation)
                || committed_pump && super::committed_prefix_operation(operation)
        },
    )?;
    let mut available = evaluation.continuation.state.remaining_work;
    for _ in 0..128 {
        let operation = evaluation
            .continuation
            .next_instruction(program)
            .map_err(|_| EngineFault::InvalidInFlightCursor)?;
        let selection = selects(operation);
        let committed = committed_pump && super::committed_prefix_operation(operation);
        if !selection
            && !committed
            && !super::read_only_operation(operation)
            && !matches!(operation, Operation::If { .. })
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        available = available
            .checked_sub(work)
            .ok_or(EngineFault::ProgramEvaluation)?;
        // A loop stops at its first selection, which costs more than the loop.
        let budget = if selection && matches!(operation, Operation::ForEach { .. }) {
            available + work
        } else {
            work
        };
        let chunk = context.resume(engine.rules_query(), object, &mut evaluation, budget)?;
        if chunk.fizzled || chunk.complete {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if selection {
            let request = super::object_selection::evaluated_request(&chunk.effects)
                .ok_or(EngineFault::InvalidInFlightCursor)?;
            evaluation.requests.push_back(request);
            let player = super::object_selection::current(evaluation.requests.front())?.player;
            if chooser.is_some_and(|chooser| chooser != player) {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            super::request::validate(engine, &evaluation)?;
            return Ok(evaluation);
        }
        if committed_pump && let Operation::ValidateTarget { target, .. } = operation {
            // The exact existing effect already witnesses successful validation
            // before the pump could change the target's characteristics.
            evaluation
                .continuation
                .state
                .invalid_registers
                .remove(&target.index);
        }
        if !committed && !chunk.effects.is_empty() {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}

/// A private look at a chosen set leaves the original hand in place. At
/// the offer a recipient must account for the entire selection, including
/// lands and cards that cannot be cast. Recheck the original decision on
/// the hand before accepting the recorded set as authority for a play.
pub(super) fn verify_hand_offer(
    engine: &MagicEngine,
    context: &super::context::Context<'_>,
    object: ObjectId,
    program: &vizier_rules::Program,
    offer: &crate::state::DrawCastInstruction,
    drawn: &[ObjectId],
) -> Result<(), EngineFault> {
    let named = program.operations.iter().any(|op| {
        matches!(op, Operation::ApplyAction {
            kind: ActionKind::InspectHand, inputs, ..
        } if matches!(inputs.as_slice(), [_, _, set]
            if set.value_type == vizier_rules::ValueType::ObjectSet))
    });
    if !named {
        return Ok(());
    }
    let partial = partial_hand_choice(engine, context, object, program, drawn)?;
    let holder = if let Some(holder) = partial {
        holder
    } else {
        let mut initial = context.new_evaluation(engine.rules_query())?;
        let work = initial.continuation.state.remaining_work;
        let first = context.resume(engine.rules_query(), object, &mut initial, work)?;
        if first.fizzled || first.complete {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let request = super::object_selection::evaluated_request(&first.effects)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        initial.requests.push_back(request);
        let holder = super::object_selection::current(initial.requests.front())?.player;
        super::object_selection::replay_answer(engine, object, &mut initial, drawn)?;
        holder
    };
    let hand = engine.location(crate::state::ZoneKind::Hand, Some(holder));
    let visible = engine
        .retained_region_definitions(offer.player, hand.region)
        .map(|(_, card, _)| card)
        .collect::<std::collections::BTreeSet<_>>();
    if offer.player != context.controller()
        || drawn.is_empty()
        || drawn.len() != offer.drawn.len()
        || drawn.iter().any(|&card| {
            !visible.contains(&card)
                || !engine.object_in_player_region(card, crate::state::ZoneKind::Hand, holder)
        })
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

/// A payment preview can know the size of a hand and every card of the
/// completed choice without knowing the rest of the hand. For a mandatory
/// choice directly from that region, the size proves how many were required
/// (rule 609.3). Only observed incarnations can witness the answer. Never
/// supply the observed subset as the region to the evaluator.
fn partial_hand_choice(
    engine: &MagicEngine,
    context: &super::context::Context<'_>,
    object: ObjectId,
    program: &vizier_rules::Program,
    drawn: &[ObjectId],
) -> Result<Option<PlayerId>, EngineFault> {
    use crate::game::evaluator::RuntimeQueries;
    use crate::state::{EvaluationValue, ZoneKind};
    use vizier_engine::mode_selection::SelectionPolicy;

    let Some(regions) = engine.cost_query_regions.as_deref() else {
        return Ok(None);
    };
    let reads = program
        .operations
        .iter()
        .take_while(|op| super::read_only_operation(op))
        .count();
    let (prefix, choice) = program.operations.split_at(reads);
    let Some((selector, before)) = prefix.split_last() else {
        return Ok(None);
    };
    let Operation::Select {
        out,
        selector: vizier_rules::SelectorKind::ObjectsInRegion,
        inputs: source,
        maximum,
    } = selector
    else {
        return Ok(None);
    };
    let Some(Operation::ApplyAction {
        kind: ActionKind::ObjectSelection,
        inputs,
        ..
    }) = choice.first()
    else {
        return Ok(None);
    };
    let ([region], [chooser, domain, amount]) = (source.as_slice(), inputs.as_slice()) else {
        return Ok(None);
    };
    if out != domain {
        return Ok(None);
    }
    let query = engine.rules_query();
    let mut initial = context.new_evaluation(query)?;
    for _ in before {
        let work = initial
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        let chunk = context.resume(query, object, &mut initial, work)?;
        if chunk.fizzled || chunk.complete || !chunk.effects.is_empty() {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    let continuation = &initial.continuation;
    if !continuation.cursor.frames.is_empty()
        || usize::try_from(continuation.cursor.root_next).ok() != Some(before.len())
        || !continuation.state.invalid_registers.is_empty()
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let value = |r: &vizier_rules::Register| {
        continuation
            .registers
            .values
            .get(usize::from(r.index))
            .and_then(Option::as_ref)
    };
    let (
        Some(&EvaluationValue::Player(holder)),
        Some(&EvaluationValue::Region(hand)),
        Some(&EvaluationValue::Int(count)),
    ) = (value(chooser), value(region), value(amount))
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if hand != engine.location(ZoneKind::Hand, Some(holder)) || !regions.has(hand) {
        return Ok(None);
    }
    let size = query
        .objects_in_region(hand)
        .and_then(|region| region.count())
        .filter(|&size| size <= u32::from(*maximum))
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let required = u32::try_from(count.min(i64::from(size)))
        .map_err(|_| EngineFault::InvalidInFlightChoices)?;
    let policy = SelectionPolicy {
        minimum: required,
        maximum: required,
        allow_repetition: false,
    };
    if !policy.accepts(engine.objects_in(hand), drawn) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(Some(holder))
}

/// A choice of objects, or a loop that makes one for each of its items.
fn selects_objects(operation: &Operation) -> bool {
    if let Operation::ForEach { operations, .. } = operation {
        return operations.iter().any(selects_objects);
    }
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ObjectSelection,
            ..
        }
    )
}

/// Turn-boundary decisions have no stack object and use their own root owner.
pub(in crate::game) fn matches_retained(
    engine: &MagicEngine,
    cursor: &crate::game::in_flight::InFlightAction,
) -> bool {
    let Some(object) = cursor.subject.object_opt() else {
        return false;
    };
    cursor.evaluation.as_ref().is_some_and(|retained| {
        rebuild(engine, object, cursor.decision_player)
            .is_ok_and(|rebuilt| super::same_pending(engine, &rebuilt, retained))
    })
}
