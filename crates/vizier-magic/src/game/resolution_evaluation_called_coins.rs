//! Ask for the call before each draw and hand the first loss's exact count to the payoff.

use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityKind, AbilityLinkRole, AbilityZone, DefinitionCatalog,
    TriggerEventKind, TriggerSubject,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Operation, Program, ProgramKind, ProposalKind, ValueType};

use super::{Step, context::Context, resolution_prefix, run, stage_prepared};
use crate::game::command::{BoundaryPlan, faulted};
use crate::game::evaluator::{ProgramEffect, RuntimeValue};
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::{EngineFault, MagicEngine, MagicOutcome, random_outcome};
use crate::state::{
    CalledCoinFlipEvent, CalledCoinSeriesInstruction, CauseRef, DecisionValue, EvaluationRequest,
    MagicEventKind, ObjectReference, ObjectRole, ProgramEvaluation, RulesSource, StackAbilityState,
    TargetRef,
};

const INVALID: EngineFault = EngineFault::InvalidInFlightCursor;
pub(in crate::game) const CALLS: &[DecisionValue] =
    &[DecisionValue::Bool(false), DecisionValue::Bool(true)];

pub(in crate::game) fn current(cursor: &InFlightAction) -> Option<CalledCoinSeriesInstruction> {
    let EvaluationRequest::CalledCoinSeries(series) =
        cursor.evaluation.as_ref()?.requests.front()?
    else {
        return None;
    };
    Some(*series)
}

pub(super) fn pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().and_then(current).is_some()
}

pub(super) fn instruction(
    engine: &MagicEngine,
    object: ObjectId,
    evaluation: &ProgramEvaluation,
    primary: AbilityDefId,
) -> Result<CalledCoinSeriesInstruction, EngineFault> {
    let ability = triggered(engine, object)?;
    let program = engine
        .pack
        .catalog()
        .program(evaluation.program)
        .ok_or(INVALID)?;
    if ability.definition != primary
        || evaluation.program != ability.program
        || evaluation.continuation.cursor.root_next != 1
        || !evaluation.continuation.cursor.frames.is_empty()
        || !producer_program(program)
    {
        return Err(INVALID);
    }
    verified_counter_payoff(engine.pack.catalog(), primary)
        .ok_or(EngineFault::AbilityDefinition)?;
    Ok(CalledCoinSeriesInstruction {
        player: ability.controller,
        primary,
        wins: 0,
        last_win: None,
    })
}

fn triggered(engine: &MagicEngine, object: ObjectId) -> Result<&StackAbilityState, EngineFault> {
    let Some(ObjectRole::StackAbility(ability)) = engine
        .state
        .active_object(object)
        .map(|object| &object.role)
    else {
        return Err(INVALID);
    };
    if !matches!(
        ability.kind,
        crate::state::StackAbilityKind::Triggered { .. }
    ) {
        return Err(INVALID);
    }
    Ok(ability)
}

fn producer_program(program: &Program) -> bool {
    let [ability] = program.parameters.as_slice() else {
        return false;
    };
    program.kind == ProgramKind::TriggerResolution
        && ability.value_type == ValueType::Ability
        && program.captures.is_empty()
        && matches!(
            program.operations.as_slice(),
            [Operation::ApplyAction {
                kind: ActionKind::StartCalledCoinSeries,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            }, Operation::Return] if inputs.as_slice() == [*ability]
        )
}

fn verified_counter_payoff(
    catalog: &DefinitionCatalog,
    primary: AbilityDefId,
) -> Option<&AbilityDefinition> {
    let linked = catalog.ability(catalog.linked_ability_pair(primary)?)?;
    let program = catalog.program(linked.programs.resolution?)?;
    let [wins, source] = program.parameters.as_slice() else {
        return None;
    };
    (program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && (wins.value_type, source.value_type) == (ValueType::Int, ValueType::Target)
        && matches!(
            program.operations.as_slice(),
            [Operation::ConstInt { out: kind, value }, Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs,
            }, Operation::Return] if inputs.as_slice() == [*source, *kind, *wins]
                && vizier_content_magic::CounterKind::from_runtime_tag(*value).is_some()
        ))
    .then_some(linked)
}

pub(in crate::game) fn source_counter_series(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
) -> bool {
    ability
        .link
        .is_some_and(|link| link.role == AbilityLinkRole::LinkedReference)
        && ability.kind == AbilityKind::Triggered
        && ability.targets.is_empty()
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::ZoneChange
                && trigger.additional_events.is_empty()
                && trigger.subject == TriggerSubject::Source
                && trigger.from_zone.is_none()
                && trigger.to_zone == Some(AbilityZone::Battlefield)
                && trigger.captures.is_empty()
        })
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(producer_program)
        && verified_counter_payoff(catalog, ability.id).is_some()
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: CalledCoinSeriesInstruction,
) -> Result<(), EngineFault> {
    let InFlightSubject::ResolutionAbility(object) = cursor.subject else {
        return Err(INVALID);
    };
    let InFlightStage::ValueChoice { candidates } = &cursor.stage else {
        return Err(INVALID);
    };
    let evaluation = cursor.evaluation.as_ref().ok_or(INVALID)?;
    let expected = instruction(engine, object, evaluation, request.primary)?;
    if request.player != expected.player
        || cursor.decision_player != expected.player
        || candidates != CALLS
        || evaluation.requests.len() != 1
        || (request.wins == 0 && request.last_win.is_some())
    {
        return Err(INVALID);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    request: CalledCoinSeriesInstruction,
) -> Result<Step, EngineFault> {
    let (state, initial, events) =
        stage_prepared(view, object, cause, resolution_prefix(view, object))?;
    Ok(Step {
        state,
        initial,
        events,
        decision: Some((
            request.player,
            InFlightStage::ValueChoice {
                candidates: CALLS.to_vec(),
            },
        )),
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    cursor: &InFlightAction,
    selected: DecisionValue,
) -> MagicOutcome {
    let result = plan_call(engine, cursor, selected);
    let (evaluation, plan) = match result {
        Ok(result) => result,
        Err(error) => return faulted(error),
    };
    let object = cursor.subject.object();
    run(
        engine,
        cursor.meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(plan)),
    )
}

fn plan_call(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    selected: DecisionValue,
) -> Result<(ProgramEvaluation, BoundaryPlan), EngineFault> {
    let DecisionValue::Bool(call_heads) = selected else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    let mut request = current(cursor).ok_or(INVALID)?;
    validate(engine, cursor, request)?;
    let object = cursor.subject.object();
    let mut evaluation = cursor.evaluation.clone().ok_or(INVALID)?;
    let ordinal = request
        .wins
        .checked_add(1)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let (_, _, event) = random_outcome::binary(engine, engine.state.rng)?;
    let MagicEventKind::RandomOutcome(random) = event else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let settled = CalledCoinFlipEvent {
        random,
        player: request.player,
        call_heads,
        ordinal,
    };
    let mut plan = if settled.won() {
        request.last_win = Some(engine.state.next_event);
        request.wins = ordinal;
        *evaluation.requests.front_mut().ok_or(INVALID)? =
            EvaluationRequest::CalledCoinSeries(request);
        BoundaryPlan::default()
    } else {
        evaluation.requests.pop_front();
        let context = Context::load(engine.rules_query(), object)?;
        let effects = payoff(engine, object, request)?;
        context.plan_evaluation(engine, object, &evaluation, effects, false)?
    };
    plan.before
        .insert(0, MagicEventKind::CalledCoinFlip(settled));
    Ok((evaluation, plan))
}

fn payoff(
    engine: &MagicEngine,
    object: ObjectId,
    request: CalledCoinSeriesInstruction,
) -> Result<Vec<ProgramEffect>, EngineFault> {
    let ability = triggered(engine, object)?;
    let linked = verified_counter_payoff(engine.pack.catalog(), request.primary)
        .ok_or(EngineFault::AbilityDefinition)?;
    let program_id = linked
        .programs
        .resolution
        .ok_or(EngineFault::AbilityProgram)?;
    let (program, report) = engine
        .pack
        .verified_program(program_id)
        .ok_or(EngineFault::AbilityProgram)?;
    let ObjectReference::Live(source) = ability.source else {
        return Ok(Vec::new());
    };
    if request.wins == 0 || !engine.state.active_object(source).is_some_and(|object| {
        matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
    }) {
        return Ok(Vec::new());
    }
    let mut linked_state = ability.clone();
    linked_state.definition = linked.id;
    linked_state.program = program_id;
    let count = i64::try_from(request.wins).map_err(|_| EngineFault::ProgramEvaluation)?;
    super::super::triggers::evaluate_stack_program(
        engine.rules_query(),
        &linked_state,
        linked,
        program,
        report,
        vec![
            RuntimeValue::Int(count),
            RuntimeValue::Target(TargetRef::Object(source)),
        ],
    )
    .map_err(|_| EngineFault::ProgramEvaluation)
}

pub(in crate::game) fn verify_committed(
    engine: &MagicEngine,
) -> Result<Option<&CalledCoinFlipEvent>, EngineFault> {
    let Some(cursor) = &engine.in_flight else {
        return Ok(None);
    };
    let Some(request) = current(cursor) else {
        return Ok(None);
    };
    validate(engine, cursor, request)?;
    let Some(anchor) = request.last_win else {
        return if request.wins == 0 {
            Ok(None)
        } else {
            Err(INVALID)
        };
    };
    // Each answer commits a batch. Seek its receipt directly to keep prompt
    // reissue logarithmic in the retained journal size.
    let batches = engine.batches();
    let batch = batches
        .partition_point(|batch| batch.first_event <= anchor)
        .checked_sub(1)
        .and_then(|index| batches.get(index))
        .ok_or(INVALID)?;
    let index = batch
        .events
        .binary_search_by_key(&anchor, |event| event.sequence)
        .map_err(|_| INVALID)?;
    let event = &batch.events[index];
    let MagicEventKind::CalledCoinFlip(flip) = &event.kind else {
        return Err(INVALID);
    };
    if event.provenance.source
        != RulesSource::Object(ObjectReference::Live(cursor.subject.object()))
        || flip.player != request.player
        || flip.ordinal != request.wins
        || !flip.won()
    {
        return Err(INVALID);
    }
    Ok(Some(flip))
}

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    wins: u64,
) -> Result<ProgramEvaluation, EngineFault> {
    let query = engine.rules_query();
    if !query.is_resolving_object(object) {
        return Err(INVALID);
    }
    let context = Context::load(query, object)?;
    let mut evaluation = context.new_evaluation(query)?;
    let chunk = context.resume(query, object, &mut evaluation, u64::MAX)?;
    let [ProgramEffect::StartCalledCoinSeries { ability }] = chunk.effects.as_slice() else {
        return Err(INVALID);
    };
    let mut request = instruction(engine, object, &evaluation, *ability)?;
    if request.player != player {
        return Err(INVALID);
    }
    request.wins = wins;
    evaluation
        .requests
        .push_back(EvaluationRequest::CalledCoinSeries(request));
    Ok(evaluation)
}
