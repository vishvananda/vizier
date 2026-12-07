//! Suspend a scalar instruction and install its typed answer in the retained register.

use super::Step;
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, Color, DecisionValue, EvaluationRequest, EvaluationValue, ProgramEvaluation,
    ValueChoiceInstruction,
};
use vizier_core::ObjectId;
use vizier_rules::{Operation, ScalarChoiceKind};

pub(super) fn program_chooses(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| match operation {
        Operation::Choose { .. } => true,
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => program_chooses(then_operations) || program_chooses(else_operations),
        Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } => program_chooses(operations),
        _ => false,
    })
}

pub(super) fn candidates(
    engine: &MagicEngine,
    request: ValueChoiceInstruction,
) -> Vec<DecisionValue> {
    match request.domain {
        ScalarChoiceKind::CounterKind => request.counter_source
            .and_then(|object| engine.rules_query().object(object))
            .filter(|object| matches!(&object.role, crate::state::ObjectRole::Permanent(permanent) if !permanent.phased_out)
                && object.counters.len() <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
            .map_or_else(Vec::new, |object| object.counters.keys().copied().map(DecisionValue::CounterKind).collect()),
        ScalarChoiceKind::VoteOption => Vec::new(),
        ScalarChoiceKind::Color => Color::ALL.into_iter().map(DecisionValue::Color).collect(),
        ScalarChoiceKind::Boolean => [false, true].into_iter().map(DecisionValue::Bool).collect(),
        ScalarChoiceKind::CreatureType => engine
            .pack
            .creature_types
            .iter()
            .copied()
            .map(DecisionValue::CreatureType)
            .collect(),
        ScalarChoiceKind::BasicLandType => vizier_content_magic::BasicLandType::ALL
            .into_iter()
            .map(DecisionValue::BasicLandType)
            .collect(),
        ScalarChoiceKind::LandType => vizier_content_magic::LandType::ALL
            .into_iter()
            .map(DecisionValue::LandType)
            .collect(),
        ScalarChoiceKind::CardName => engine
            .pack
            .catalog()
            .registries
            .card_names
            .entries()
            .iter()
            .enumerate()
            .map(|(index, _)| {
                DecisionValue::CardName(vizier_content_magic::CardNameId::from_index(
                    u32::try_from(index).expect("card name count"),
                ))
            })
            .collect(),
    }
}

pub(super) fn validate_instruction(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    request: ValueChoiceInstruction,
) -> Result<(), EngineFault> {
    if !engine.active_game().players.contains_key(&request.player)
        || (request.domain == ScalarChoiceKind::CounterKind) != request.counter_source.is_some()
        || evaluation
            .continuation
            .registers
            .values
            .get(usize::from(request.result))
            != Some(&Some(EvaluationValue::PendingChoice(request.domain)))
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    if let Some(source) = request.counter_source {
        validate_counter_source(engine, evaluation, request, source)?;
    }
    Ok(())
}

fn validate_counter_source(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    request: ValueChoiceInstruction,
    source: ObjectId,
) -> Result<(), EngineFault> {
    let invalid = EngineFault::InvalidInFlightCursor;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(invalid)?;
    let cursor = &evaluation.continuation.cursor;
    let registers = &evaluation.continuation.registers.values;
    // A dynamic domain is admitted at its verified, linear choice point. Bind
    // both the persisted domain and the donor register before offering answers.
    let selection_and_choice = usize::try_from(cursor.root_next)
        .ok()
        .and_then(|next| next.checked_sub(2))
        .and_then(|start| program.operations.get(start..start + 2));
    let Some(
        [
            Operation::Select {
                out: selected_options,
                selector: vizier_rules::SelectorKind::CounterKindsForTransfer,
                inputs,
                ..
            },
            Operation::Choose {
                out,
                options,
                kind: vizier_rules::DecisionKind::CounterKind,
                ..
            },
        ],
    ) = selection_and_choice
    else {
        return Err(invalid);
    };
    let [donor, _recipient] = inputs.as_slice() else {
        return Err(invalid);
    };
    if !cursor.frames.is_empty()
        || out.index != request.result
        || options != selected_options
        || registers.get(usize::from(options.index))
            != Some(&Some(EvaluationValue::CounterKindOptions(Some(source))))
        || registers.get(usize::from(donor.index))
            != Some(&Some(EvaluationValue::Target(
                crate::state::TargetRef::Object(source),
            )))
    {
        return Err(invalid);
    }
    Ok(())
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: ValueChoiceInstruction,
) -> Result<(), EngineFault> {
    let InFlightStage::ValueChoice {
        candidates: retained,
    } = &cursor.stage
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if cursor.decision_player != request.player
        || retained.is_empty()
        || *retained != candidates(engine, request)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: ValueChoiceInstruction,
) -> Result<Step, EngineFault> {
    validate_instruction(view, evaluation, request)?;
    let candidates = candidates(view, request);
    if candidates.is_empty() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let (state, initial, events) =
        super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
    Ok(Step {
        state,
        initial,
        events,
        decision: Some((request.player, InFlightStage::ValueChoice { candidates })),
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    _meta: MagicCommandMeta,
    cursor: &InFlightAction,
    selected: DecisionValue,
) -> MagicOutcome {
    if matches!(
        cursor.evaluation.as_ref().and_then(|e| e.requests.front()),
        Some(EvaluationRequest::Vote(_))
    ) {
        return super::voting::resume_value(engine, cursor, selected);
    }
    if super::called_coins::current(cursor).is_some() {
        return super::called_coins::resume(engine, cursor, selected);
    }
    if super::public_library_piles::current(engine).is_some() {
        return super::public_library_piles::resume_value(engine, cursor, selected);
    }
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    if matches!(
        evaluation.requests.front(),
        Some(EvaluationRequest::AdjustExistingCounters(_))
    ) {
        return super::counter_adjustment::resume(engine, cursor, evaluation, selected);
    }
    let Some(EvaluationRequest::ValueChoice(request)) = evaluation.requests.front().cloned() else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    if validate_instruction(engine, &evaluation, request).is_err()
        || selected.domain() != request.domain
        || !candidates(engine, request).contains(&selected)
    {
        return crate::game::command::faulted(EngineFault::InvalidInFlightChoices);
    }
    evaluation.continuation.registers.values[usize::from(request.result)] =
        Some(selected.evaluation_value());
    evaluation.requests.pop_front();
    engine.in_flight = Some(cursor.clone());
    let object = cursor.subject.object();
    let prefix = super::resolution_prefix(engine, object);
    // Each scalar answer resumes the command that opened the retained
    // resolution. The answerer can change between requests, so using its
    // metadata here would orphan the original idempotency record.
    super::run(
        engine,
        cursor.meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(prefix)),
    )
}
