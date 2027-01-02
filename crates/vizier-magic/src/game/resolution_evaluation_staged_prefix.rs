//! Rebuild a choice that follows completed effects of any kind.
//!
//! The completed effects are part of the state. The rebuild moves the cursor
//! past them and evaluates only the reads that the choice or a later
//! instruction needs. In a loop over players it also moves to the visit that
//! waits. `vizier_rules::choice_prefix::staged_choice` states
//! which programs permit this, for the compiler and for this module.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::evaluator::EvaluationContinuationExt as _;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    Operation, Program, ProposalKind,
    choice_prefix::{
        ChoiceBranch, ChoicePosition, StagedChoice, entry_positions, entry_start, gathered_capture,
        staged_choice, staged_entry, staged_sequence, visit_captures, waiting_positions,
    },
};

use super::super::evaluator::RuntimeValue;
use crate::game::analysis::SemanticRecordedValue;
use crate::game::in_flight::InFlightAction;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    DecisionValue, EvaluationBlockStep, EvaluationBranch, EvaluationContinuation, EvaluationCursor,
    EvaluationRequest, EvaluationValue, LastKnownId, ObjectReference, ProgramEvaluation, TargetRef,
};

#[path = "resolution_evaluation_staged_act.rs"]
pub(in crate::game) mod act;

/// Where a resolution waits, and what a rebuild cannot evaluate again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) struct ResolutionRecord {
    /// The number of the waiting instruction in [`waiting_positions`], or of
    /// the instruction that waits for an answer before it acts.
    pub wait: u32,
    /// The visit that waits, if a loop over players holds the instruction.
    pub visit: Option<u32>,
    /// The earlier answers of one value, in program order.
    pub answers: Vec<DecisionValue>,
    /// The objects of the earlier object choices, in program order. Each is
    /// the exact incarnation that was chosen (rules 400.7 and 608.2h).
    pub selections: Vec<Vec<ObjectReference>>,
    /// The values of `StagedChoice::kept`, then of its `kept_captures`.
    pub values: Vec<RecordedValue>,
}

/// The value of one register or capture in the record of a pause.
pub(in crate::game) type RecordedValue = SemanticRecordedValue<ObjectReference>;

/// Whether this module rebuilds the waits of the program. A payoff program
/// of a ballot keeps the completed ballots and rebuilds its own waits.
pub(super) fn rebuilds(program: &Program) -> bool {
    staged_sequence(program)
        && !super::retarget::alone(program)
        && vizier_content_magic::voting_payoff_program::decode(program).is_none()
}

/// Whether the held continuation waits where the rebuilt one does. A staged
/// rebuild moves past the completed instructions: it evaluates again only the
/// values that are read later, so the cursor is what the two must share.
pub(super) fn agrees(
    program: &Program,
    held: &EvaluationContinuation,
    rebuilt: &EvaluationContinuation,
) -> bool {
    held == rebuilt
        || rebuilds(program) && held.cursor == rebuilt.cursor && held.failed == rebuilt.failed
}

/// The one instruction that `terminal` selects.
fn only_position(
    program: &Program,
    terminal: &impl Fn(&Operation) -> bool,
) -> Option<ChoicePosition> {
    let mut found = ChoicePosition::find(&program.operations, terminal)?;
    let position = found.pop()?;
    found.is_empty().then_some(position)
}

/// The progress of the resolution that waits in the engine's cursor.
pub(in crate::game) fn progress(engine: &MagicEngine) -> Option<ResolutionRecord> {
    let cursor = engine.in_flight.as_ref()?;
    // The state alone can rebuild a held discard that nothing precedes.
    if super::held_discard::from_state(engine, cursor) {
        return None;
    }
    waiting_progress(engine, cursor, cursor.evaluation.as_ref()?)
}

/// The progress of an evaluation that waits after a choice, or before an
/// instruction whose discard or move is held.
fn waiting_progress(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    evaluation: &ProgramEvaluation,
) -> Option<ResolutionRecord> {
    if evaluation.awaits_discard_placement || super::commander::active(cursor) {
        act::progress(engine, evaluation)
    } else {
        evaluated_progress(engine, evaluation)
    }
}

fn evaluated_progress(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
) -> Option<ResolutionRecord> {
    let (program, _) = engine.pack.verified_program(evaluation.program)?;
    if let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front()
        && request.recorded.is_none()
    {
        let (wait, position, staged) = entry_pause(program, evaluation)?;
        return record(engine, evaluation, wait, &position, staged);
    }
    if !rebuilds(program) {
        return None;
    }
    let reached = waiting_position(&evaluation.continuation.cursor)?;
    let positions = waiting_positions(program)?;
    // An entry question waits after the choice that it records.
    let entry = matches!(
        evaluation.requests.front(),
        Some(EvaluationRequest::EntryInteger(request)) if request.recorded.is_some()
    );
    let wait = positions
        .iter()
        .rposition(|candidate| *candidate == reached || entry && candidate.leads_to(&reached))?;
    let staged = staged_choice(program, &positions[wait])?;
    record(engine, evaluation, wait, &positions[wait], staged)
}

/// Where the entry begins that the cursor waits at for a question, with its
/// number, if completed effects precede it. A payoff program of a ballot
/// rebuilds its own waits.
fn entry_pause(
    program: &Program,
    evaluation: &ProgramEvaluation,
) -> Option<(usize, ChoicePosition, StagedChoice)> {
    if vizier_content_magic::voting_payoff_program::decode(program).is_some() {
        return None;
    }
    let reached = waiting_position(&evaluation.continuation.cursor)?;
    let mut positions = entry_positions(program)?;
    let wait = positions
        .iter()
        .rposition(|candidate| *candidate == reached || candidate.leads_to(&reached))?;
    let wait = entry_start(program, &positions, wait)?;
    let position = positions.swap_remove(wait);
    let staged = staged_entry(program, &position)?;
    Some((wait, position, staged))
}

/// Whether a rebuild of an entry question at this cursor starts past the
/// completed effects.
pub(super) fn starts_past_effects(engine: &MagicEngine, evaluation: &ProgramEvaluation) -> bool {
    engine
        .pack
        .verified_program(evaluation.program)
        .is_some_and(|(program, _)| entry_pause(program, evaluation).is_some())
}

/// The values of the pause at `position`, which is number `wait`.
fn record(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    wait: usize,
    position: &ChoicePosition,
    mut staged: StagedChoice,
) -> Option<ResolutionRecord> {
    let register = |index: u16| {
        evaluation
            .continuation
            .registers
            .values
            .get(usize::from(index))?
            .as_ref()
    };
    let visit = if position.in_loop() {
        Some(waiting_visit(&evaluation.continuation.cursor)?)
    } else {
        None
    };
    let mut answers = super::creature_types::record(engine, evaluation, &mut staged, visit)?;
    for answer in staged.answers {
        answers.push(DecisionValue::from_evaluation(
            register(answer.register.index)?,
            answer.kind,
        )?);
    }
    let selections = staged
        .selections
        .into_iter()
        .map(|earlier| {
            let EvaluationValue::ObjectSet(objects) = register(earlier.register.index)? else {
                return None;
            };
            let mut objects = objects.clone();
            objects.retain(|object| !left_unseen(engine, object));
            (objects.len() <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).then_some(objects)
        })
        .collect::<Option<_>>()?;
    let registers = staged
        .kept
        .iter()
        .map(|kept| RecordedValue::from_evaluation(register(kept.index)?));
    let captures = staged.kept_captures.iter().map(|tag| {
        let value = evaluation.continuation.state.captures.get(tag);
        // A locked object that left unseen is absent, as is a capture that
        // nothing wrote (rule 611.2c).
        if let Some(EvaluationValue::Target(TargetRef::Object(object))) = value
            && left_unseen(engine, &ObjectReference::Live(*object))
        {
            return Some(RecordedValue::Absent);
        }
        // So can one whose objects all left unseen.
        let empty = |value: &EvaluationValue| {
            is_empty_record(value)
                || matches!(value, EvaluationValue::ObjectSet(objects)
                    if objects.iter().all(|object| left_unseen(engine, object)))
        };
        if tells_what_happened(*tag) && value.is_some_and(empty) {
            return Some(RecordedValue::Absent);
        }
        value.map_or(Some(RecordedValue::Absent), RecordedValue::from_evaluation)
    });
    let mut values: Vec<_> = registers.chain(captures).collect::<Option<_>>()?;
    for value in &mut values {
        if let RecordedValue::Objects(objects) = value {
            objects.retain(|object| !left_unseen(engine, object));
        }
    }
    Some(ResolutionRecord {
        wait: u32::try_from(wait).ok()?,
        visit,
        answers,
        selections,
        values,
    })
}

/// The recorded progress for this program: from the cursor that waits, or
/// from the view that the engine is being rebuilt from.
fn recorded(engine: &MagicEngine, evaluation: &ProgramEvaluation) -> Option<ResolutionRecord> {
    engine
        .in_flight
        .as_ref()
        .and_then(|cursor| Some((cursor, cursor.evaluation.as_ref()?)))
        .filter(|(_, waiting)| waiting.program == evaluation.program)
        .map_or_else(
            || engine.resolution_progress.as_deref().cloned(),
            |(cursor, waiting)| waiting_progress(engine, cursor, waiting),
        )
}

/// The position just before the cursor, or of the loop or group that holds
/// the cursor.
pub(super) fn waiting_position(cursor: &EvaluationCursor) -> Option<ChoicePosition> {
    let (_, next) = place(cursor);
    position_at(cursor, next.checked_sub(1))
}

/// The position with this index in the block of the cursor, or of the group
/// that holds the cursor.
fn position_at(cursor: &EvaluationCursor, index: Option<u32>) -> Option<ChoicePosition> {
    let mut branches = Vec::new();
    for step in cursor.frames.last().map_or(&[][..], |frame| &frame.path) {
        let at = usize::try_from(step.instruction).ok()?;
        branches.push((
            at,
            match step.branch {
                EvaluationBranch::Then => ChoiceBranch::Then,
                EvaluationBranch::Else => ChoiceBranch::Else,
                EvaluationBranch::Iteration => ChoiceBranch::Each,
                EvaluationBranch::Simultaneous | EvaluationBranch::ZoneMoveThen => {
                    return Some(ChoicePosition { branches, at });
                }
            },
        ));
    }
    Some(ChoicePosition {
        branches,
        at: usize::try_from(index?).ok()?,
    })
}

/// The visit of the one loop that holds the cursor.
fn waiting_visit(cursor: &EvaluationCursor) -> Option<u32> {
    cursor
        .frames
        .iter()
        .find_map(|frame| frame.iteration.as_ref())?
        .next
        .checked_sub(1)
}

/// The block that the cursor is in, and its next instruction there.
pub(super) fn place(cursor: &EvaluationCursor) -> (usize, u32) {
    (
        cursor.frames.len(),
        cursor
            .frames
            .last()
            .map_or(cursor.root_next, |frame| frame.next),
    )
}

fn move_to(cursor: &mut EvaluationCursor, index: usize) -> Result<(), EngineFault> {
    let index = u32::try_from(index).map_err(|_| EngineFault::InvalidInFlightCursor)?;
    *cursor
        .frames
        .last_mut()
        .map_or(&mut cursor.root_next, |frame| &mut frame.next) = index;
    Ok(())
}

/// Set a register that the rebuild does not evaluate. The file grows with
/// each write, so it can end before this register. The condition around the
/// two bodies of a casting branch is the last register of its program.
fn store(evaluation: &mut ProgramEvaluation, index: u16, value: Option<EvaluationValue>) {
    let values = &mut evaluation.continuation.registers.values;
    let index = usize::from(index);
    if values.len() <= index {
        values.resize_with(index + 1, || None);
    }
    values[index] = value;
}

/// Open the branch that holds the choice. The position proves the condition.
fn enter(
    program: &Program,
    evaluation: &mut ProgramEvaluation,
    index: usize,
    branch: ChoiceBranch,
    guess_guard: Option<vizier_rules::Register>,
) -> Result<(), EngineFault> {
    move_to(&mut evaluation.continuation.cursor, index)?;
    let Operation::If { condition, .. } = evaluation
        .continuation
        .next_instruction(program)
        .map_err(|_| EngineFault::InvalidInFlightCursor)?
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if Some(*condition) == guess_guard
        && (branch != ChoiceBranch::Then
            || evaluation
                .continuation
                .registers
                .values
                .get(usize::from(condition.index))
                != Some(&Some(EvaluationValue::Bool(true))))
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    store(
        evaluation,
        condition.index,
        Some(RuntimeValue::Bool(branch == ChoiceBranch::Then)),
    );
    let step = match branch {
        ChoiceBranch::Then => EvaluationBranch::Then,
        ChoiceBranch::Else => EvaluationBranch::Else,
        ChoiceBranch::Each => return Err(EngineFault::InvalidInFlightCursor),
    };
    let cursor = &mut evaluation.continuation.cursor;
    let (_, instruction) = place(cursor);
    cursor
        .advance()
        .map_err(|_| EngineFault::InvalidInFlightCursor)?;
    cursor.push_frame(
        EvaluationBlockStep {
            instruction,
            branch: step,
        },
        None,
        None,
    );
    Ok(())
}

/// Open the block of the loop at the visit that waits. The loop itself gives
/// its players, so the finished visits do not run again.
fn visit_loop(
    engine: &MagicEngine,
    context: &super::context::Context<'_>,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    index: usize,
    visit: u32,
) -> Result<(), EngineFault> {
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    move_to(&mut evaluation.continuation.cursor, index)?;
    let (depth, _) = place(&evaluation.continuation.cursor);
    if !matches!(
        evaluation
            .continuation
            .next_instruction(program)
            .map_err(|_| EngineFault::InvalidInFlightCursor)?,
        Operation::ForEach { .. }
    ) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let work = evaluation
        .continuation
        .next_operation_work(engine.pack.ruleset(), program)
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    let chunk = context.resume(engine.rules_query(), object, evaluation, work)?;
    if chunk.fizzled || chunk.complete || !chunk.effects.is_empty() {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    if evaluation.continuation.cursor.frames.len() != depth + 1 {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let iteration = evaluation
        .continuation
        .cursor
        .frames
        .last_mut()
        .and_then(|frame| frame.iteration.as_mut())
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let player = usize::try_from(visit)
        .ok()
        .and_then(|visit| iteration.values.get(visit))
        .cloned()
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    iteration.next = visit
        .checked_add(1)
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let item = iteration.item;
    store(evaluation, item, Some(player));
    Ok(())
}

/// An instruction that the linear rebuild evaluates and discards itself.
fn linear(operation: &Operation) -> bool {
    super::read_only_operation(operation)
        || super::committed_prefix_operation(operation)
        || matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                ..
            }
        )
}

/// Move a new evaluation to its pending choice. The result is false if the
/// linear rebuild follows the program or the rule does not permit the skip.
pub(super) fn start(
    engine: &MagicEngine,
    context: &super::context::Context<'_>,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    terminal: &impl Fn(&Operation) -> bool,
) -> Result<bool, EngineFault> {
    start_past(engine, context, object, evaluation, terminal, &linear)
}

/// `start` for an owner that evaluates the `repeated` instructions itself.
pub(super) fn start_past(
    engine: &MagicEngine,
    context: &super::context::Context<'_>,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    terminal: &impl Fn(&Operation) -> bool,
    repeated: &impl Fn(&Operation) -> bool,
) -> Result<bool, EngineFault> {
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let Some((position, record)) = locate(engine, program, evaluation, terminal)? else {
        return Ok(false);
    };
    // The linear rebuild reads the state again, so it cannot give a value
    // that the record keeps.
    if record
        .as_ref()
        .is_none_or(|record| record.values.is_empty())
        && position.branches.is_empty()
        && program.operations[..position.at]
            .iter()
            .all(|operation| repeated(operation) && !terminal(operation))
        && !validates_before_change(&program.operations[..position.at])
    {
        return Ok(false);
    }
    let Some(staged) = staged_choice(program, &position) else {
        return Ok(false);
    };
    seek(
        engine,
        context,
        object,
        evaluation,
        (&position, staged),
        record,
    )?;
    Ok(true)
}

/// Move a new evaluation to the proposal that waits for an entry question, if
/// the record of the pause has one. The result is false if the program has to
/// run from its start.
pub(super) fn start_entry(
    engine: &MagicEngine,
    context: &super::context::Context<'_>,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
) -> Result<bool, EngineFault> {
    let Some(record) = recorded(engine, evaluation) else {
        return Ok(false);
    };
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let position = usize::try_from(record.wait)
        .ok()
        .and_then(|wait| entry_positions(program)?.into_iter().nth(wait))
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let staged = staged_entry(program, &position).ok_or(EngineFault::InvalidInFlightCursor)?;
    seek(
        engine,
        context,
        object,
        evaluation,
        (&position, staged),
        Some(record),
    )?;
    Ok(true)
}

/// Whether an effect follows a check of a target. A linear rebuild would check
/// the target again after the effect, but a resolving object checks its
/// targets only before its first instruction (rule 608.2b). The effect can
/// make the target illegal, as protection does.
fn validates_before_change(operations: &[Operation]) -> bool {
    operations
        .iter()
        .position(|operation| matches!(operation, Operation::ValidateTarget { .. }))
        .is_some_and(|first| {
            operations[first..]
                .iter()
                .any(|operation| !super::read_only_operation(operation))
        })
}

/// The pending choice of the program and the earlier answers: from the record
/// of the pause, or the one instruction that `terminal` selects.
fn locate(
    engine: &MagicEngine,
    program: &Program,
    evaluation: &ProgramEvaluation,
    terminal: &impl Fn(&Operation) -> bool,
) -> Result<Option<(ChoicePosition, Option<ResolutionRecord>)>, EngineFault> {
    if let Some(progress) = recorded(engine, evaluation) {
        let position = recorded_position(program, &progress, terminal)?;
        Ok(Some((position, Some(progress))))
    } else {
        Ok(only_position(program, terminal).map(|position| (position, None)))
    }
}

/// Move a new evaluation of a staged sequence past its completed effects, for
/// an owner that otherwise evaluates from the start to its choice. Such an
/// evaluation stops at the first effect, so it stays at the start if no effect
/// precedes the choice.
pub(super) fn reach(
    engine: &MagicEngine,
    context: &super::context::Context<'_>,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    terminal: &impl Fn(&Operation) -> bool,
) -> Result<(), EngineFault> {
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if !rebuilds(program) {
        return Ok(());
    }
    let (position, record) =
        locate(engine, program, evaluation, terminal)?.ok_or(EngineFault::InvalidInFlightCursor)?;
    let blocks = position
        .blocks(program)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let next = position
        .branches
        .iter()
        .map(|(index, _)| *index)
        .chain([position.at]);
    // A position that records a value takes it from the record. So does a
    // repeated process, whose count of passes only the record holds.
    let records = staged_choice(program, &position).is_some_and(|staged| {
        !staged.kept.is_empty()
            || staged
                .kept_captures
                .contains(&vizier_rules::REPEAT_COUNT_CAPTURE)
    });
    let from_start = !records
        && !position.in_loop()
        && blocks
            .iter()
            .zip(next)
            .all(|(block, next)| block.iter().take(next).all(super::read_only_operation));
    if from_start {
        return Ok(());
    }
    let staged = staged_choice(program, &position).ok_or(EngineFault::InvalidInFlightCursor)?;
    seek(
        engine,
        context,
        object,
        evaluation,
        (&position, staged),
        record,
    )
}

/// Give a rebuild that does not replay the program the values that the
/// record of its pause keeps.
pub(super) fn restore_recorded(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
) -> Result<(), EngineFault> {
    let Some(record) = recorded(engine, evaluation) else {
        return Ok(());
    };
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let position = recorded_position(program, &record, &|_| true)?;
    let Some(mut staged) = staged_choice(program, &position) else {
        return Ok(());
    };
    super::creature_types::restore(
        engine,
        evaluation,
        &mut staged,
        record.visit,
        &record.answers,
    )?;
    if record.values.len() != staged.kept.len() + staged.kept_captures.len() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    restore_values(engine, evaluation, &staged, record.values)
}

fn recorded_position(
    program: &Program,
    progress: &ResolutionRecord,
    terminal: &impl Fn(&Operation) -> bool,
) -> Result<ChoicePosition, EngineFault> {
    usize::try_from(progress.wait)
        .ok()
        .and_then(|wait| waiting_positions(program)?.into_iter().nth(wait))
        .filter(|position| {
            position
                .blocks(program)
                .and_then(|blocks| blocks.last()?.get(position.at))
                .is_some_and(terminal)
        })
        .ok_or(EngineFault::InvalidInFlightCursor)
}

/// Move a new evaluation to the position. The recorded answers and objects
/// replace the earlier choices, so that no player answers twice.
fn seek(
    engine: &MagicEngine,
    context: &super::context::Context<'_>,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    (position, mut staged): (&ChoicePosition, StagedChoice),
    record: Option<ResolutionRecord>,
) -> Result<(), EngineFault> {
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    // Without a record, no earlier choice can be in the position.
    let (visit, answers, selections, values) = record.map_or_else(Default::default, |record| {
        (
            record.visit,
            record.answers,
            record.selections,
            record.values,
        )
    });
    if visit.is_some() != position.in_loop() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let answers = super::creature_types::restore(engine, evaluation, &mut staged, visit, &answers)?;
    if answers.len() != staged.answers.len()
        || selections.len() != staged.selections.len()
        || values.len() != staged.kept.len() + staged.kept_captures.len()
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let captured = values[staged.kept.len()..].to_vec();
    restore_values(engine, evaluation, &staged, values)?;
    for (earlier, objects) in staged.selections.iter().zip(selections) {
        let value = EvaluationValue::ObjectSet(objects);
        // A later effect reads the capture itself. The latest choice wins.
        evaluation
            .continuation
            .state
            .captures
            .insert(earlier.capture, value.clone());
        store(evaluation, earlier.register.index, Some(value));
    }
    if let Some((_, cards)) = staged.guess_guard {
        super::guess::validate_hand_card(engine, evaluation, context.controller(), cards)?;
    }
    for (recorded, value) in staged.answers.iter().zip(answers) {
        // The answer of a numbered option is the number of the option.
        let option = recorded.kind == vizier_rules::DecisionKind::Branch
            && matches!(value, DecisionValue::VoteOption(_));
        if matches!(&value, DecisionValue::CardName(name)
            if engine.pack.catalog().registries.card_names.get(*name).is_none())
            || value.domain().decision_kind() != recorded.kind && !option
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        store(
            evaluation,
            recorded.register.index,
            Some(value.evaluation_value()),
        );
    }
    let cursor = &evaluation.continuation.cursor;
    if cursor.root_next != 0 || !cursor.frames.is_empty() || cursor.complete {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut branches = position.branches.iter();
    for block in &staged.replay {
        for &index in block {
            move_to(&mut evaluation.continuation.cursor, index)?;
            let (depth, before) = place(&evaluation.continuation.cursor);
            let work = evaluation
                .continuation
                .next_operation_work(engine.pack.ruleset(), program)
                .map_err(|_| EngineFault::ProgramEvaluation)?;
            let chunk = context.resume(engine.rules_query(), object, evaluation, work)?;
            if chunk.fizzled
                || chunk.complete
                || !chunk.effects.is_empty()
                || place(&evaluation.continuation.cursor) != (depth, before + 1)
            {
                return Err(EngineFault::InvalidInFlightCursor);
            }
        }
        match (branches.next(), visit) {
            (Some((index, ChoiceBranch::Each)), Some(visit)) => {
                visit_loop(engine, context, object, evaluation, *index, visit)?;
            }
            (Some((index, branch @ (ChoiceBranch::Then | ChoiceBranch::Else))), _) => {
                enter(
                    program,
                    evaluation,
                    *index,
                    *branch,
                    staged.guess_guard.map(|(guard, _)| guard),
                )?;
            }
            (Some((_, ChoiceBranch::Each)), None) => {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            (None, _) => {}
        }
    }
    // The record has each capture as it was at the pause, so it is the last
    // writer: a replayed or a selected value can be older.
    restore_captures(engine, evaluation, &staged.kept_captures, captured);
    move_to(&mut evaluation.continuation.cursor, position.at)?;
    evaluation
        .continuation
        .state
        .validated_targets
        .extend(staged.targets);
    Ok(())
}

/// Put the recorded values back into their registers and captures.
fn restore_values(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    staged: &StagedChoice,
    values: Vec<RecordedValue>,
) -> Result<(), EngineFault> {
    let mut values = values.into_iter();
    for (register, value) in staged.kept.iter().zip(values.by_ref()) {
        if !value.has_type(register.value_type) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        store(
            evaluation,
            register.index,
            value.into_evaluation(&|id| retained_identity(engine, id)),
        );
    }
    restore_captures(engine, evaluation, &staged.kept_captures, values);
    Ok(())
}

/// The object that a retained record is about.
fn retained_identity(engine: &MagicEngine, id: LastKnownId) -> Option<ObjectId> {
    engine
        .rules_query()
        .last_known(id)
        .map(|known| known.object.id)
}

fn restore_captures(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    tags: &[u16],
    values: impl IntoIterator<Item = RecordedValue>,
) {
    for (tag, value) in tags.iter().zip(values) {
        if let Some(value) = value.into_evaluation(&|id| retained_identity(engine, id)) {
            evaluation.continuation.state.captures.insert(*tag, value);
        }
    }
}

/// Rebuild a pause at a choice of one value from its recorded progress.
pub(in crate::game) fn rebuild_value(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    if !engine.rules_query().is_resolving_object(object) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let context = super::context::Context::load(engine.rules_query(), object)?;
    let mode = super::modal_prefix::position(engine, &context, object, None, &|operation| {
        matches!(operation, Operation::Choose { .. })
    })?;
    let mut evaluation = super::modal_prefix::rebuild(engine, object, mode)?;
    let progress = recorded(engine, &evaluation).ok_or(EngineFault::InvalidInFlightCursor)?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let position = recorded_position(program, &progress, &|operation| {
        matches!(operation, Operation::Choose { .. })
    })?;
    let staged = staged_choice(program, &position).ok_or(EngineFault::InvalidInFlightCursor)?;
    seek(
        engine,
        &context,
        object,
        &mut evaluation,
        (&position, staged),
        Some(progress),
    )?;
    let work = evaluation
        .continuation
        .next_operation_work(engine.pack.ruleset(), program)
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    let chunk = context.resume(engine.rules_query(), object, &mut evaluation, work)?;
    let requests = super::request::evaluated_requests(&chunk.effects, context.controller())
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if chunk.fizzled
        || chunk.complete
        || requests.len() != 1
        || !matches!(requests.front(), Some(EvaluationRequest::ValueChoice(request))
            if request.player == chooser)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    evaluation.requests = requests;
    super::request::validate(engine, &evaluation)?;
    Ok(evaluation)
}

/// Whether a rebuilt evaluation is the one that waits, apart from values that
/// no later instruction reads.
pub(in crate::game) fn same_pending(
    engine: &MagicEngine,
    rebuilt: &ProgramEvaluation,
    waiting: &ProgramEvaluation,
) -> bool {
    rebuilt == waiting || equivalent(engine, rebuilt, waiting)
}

/// Whether two evaluations wait at the same choice with the same values. A
/// value that nothing reads later can differ, and so can the unspent work.
pub(in crate::game) fn equivalent(
    engine: &MagicEngine,
    left: &ProgramEvaluation,
    right: &ProgramEvaluation,
) -> bool {
    let Some((program, _)) = engine.pack.verified_program(left.program) else {
        return false;
    };
    // The cursor is already past the instruction that waits.
    let Some(position) = waiting_position(&left.continuation.cursor) else {
        return false;
    };
    let Some(staged) = staged_choice(program, &position) else {
        return false;
    };
    equivalent_at(engine, left, right, (program, &position, &staged))
}

/// `equivalent` for two evaluations that stand at this position.
fn equivalent_at(
    engine: &MagicEngine,
    left: &ProgramEvaluation,
    right: &ProgramEvaluation,
    (program, position, staged): (&Program, &ChoicePosition, &StagedChoice),
) -> bool {
    let mut first = canonical(engine, left, staged);
    let mut second = canonical(engine, right, staged);
    // The engine writes the result of every flip and roll. The record of the
    // pause holds it only if a later instruction reads it.
    let die = vizier_rules::DIE_RESULT_CAPTURE;
    if !staged.kept_captures.contains(&die) {
        for state in [&mut first, &mut second].map(|value| &mut value.continuation.state) {
            state.captures.remove(&die);
            state.invalid_captures.remove(&die);
        }
    }
    // Each visit writes these again, so a value of a finished visit that the
    // rebuild does not have is dead.
    for tag in visit_captures(program, position) {
        let (first, second) = (
            &mut first.continuation.state,
            &mut second.continuation.state,
        );
        if first.captures.contains_key(&tag) != second.captures.contains_key(&tag) {
            first.captures.remove(&tag);
            second.captures.remove(&tag);
        }
        if first.invalid_captures.contains(&tag) != second.invalid_captures.contains(&tag) {
            first.invalid_captures.remove(&tag);
            second.invalid_captures.remove(&tag);
        }
    }
    left.program == right.program && first == second
}

/// Whether this names an object that left a hidden zone. It is a new object
/// now (rule 400.7), so no later instruction acts on the old one, and no root
/// can hold the reference.
fn left_unseen(engine: &MagicEngine, reference: &ObjectReference) -> bool {
    let query = engine.rules_query();
    if matches!(reference, ObjectReference::Live(_)) && query.reference_object(reference).is_some()
    {
        return false;
    }
    let mut resolved = reference.clone();
    if query.resume_information_reference(&mut resolved).is_none() {
        return true;
    }
    let ObjectReference::LastKnown(id) = resolved else {
        return false;
    };
    let hidden = query.last_known(id).is_some_and(|known| {
        let location = known.object.location;
        query
            .active_game()
            .regions
            .get(location.region)
            .and_then(|region| match location.container {
                Some(container) => region
                    .containers
                    .get(container)
                    .map(|container| container.visibility),
                None => Some(region.visibility),
            })
            .is_some_and(crate::state::VisibilityPolicy::requires_identity_epoch)
    });
    hidden && !engine.public_announced_discard_snapshot(id)
}

/// Whether the capture tells what the resolution did: a running total or the
/// record of its discards. With nothing in it, it says nothing, so it is the
/// same as an absent one. A rebuild can leave it out.
fn tells_what_happened(tag: u16) -> bool {
    vizier_rules::performed_total_capture(tag)
        || [
            vizier_rules::DISCARDED_COUNT_CAPTURE,
            vizier_rules::DISCARDED_CARDS_CAPTURE,
        ]
        .contains(&tag)
}

fn is_empty_record(value: &EvaluationValue) -> bool {
    matches!(value, EvaluationValue::Int(0))
        || matches!(value, EvaluationValue::ObjectSet(cards) if cards.is_empty())
        || matches!(value, EvaluationValue::PlayerSet(players) if players.is_empty())
}

fn canonical(
    engine: &MagicEngine,
    value: &ProgramEvaluation,
    staged: &StagedChoice,
) -> ProgramEvaluation {
    // An offer in progress holds the cards that are left. A card that was
    // played has left the set that the instruction named (rule 608.2g).
    let offers = matches!(
        value.requests.front(),
        Some(EvaluationRequest::DrawCast(request)) if request.offer.is_some()
    );
    let live = if offers { &staged.later } else { &staged.live };
    let mut value = value.clone();
    let captured = value.continuation.state.captures.values_mut();
    let registers = value.continuation.registers.values.iter_mut().flatten();
    for held in registers.chain(captured) {
        if let EvaluationValue::ObjectSet(objects) = held {
            objects.retain(|object| !left_unseen(engine, object));
        }
    }
    for (index, slot) in value.continuation.registers.values.iter_mut().enumerate() {
        if !u16::try_from(index).is_ok_and(|index| live.contains(&index)) {
            *slot = None;
        }
    }
    // A rebuild does not reach the last registers of a completed effect.
    let registers = &mut value.continuation.registers.values;
    registers.truncate(
        registers
            .iter()
            .rposition(Option::is_some)
            .map_or(0, |last| last + 1),
    );
    // A target that no longer exists takes no later effect, legal or not
    // (rule 400.7). A rebuild does not check targets again.
    let gone: Vec<u16> = staged
        .targets
        .iter()
        .copied()
        .filter(|index| {
            matches!(
                value.continuation.registers.values.get(usize::from(*index)),
                Some(Some(EvaluationValue::Target(TargetRef::Object(object))))
                    if engine.state.objects().get(*object).is_none()
            )
        })
        .collect();
    let state = &mut value.continuation.state;
    state
        .invalid_registers
        .retain(|index| live.contains(index) && !gone.contains(index));
    state
        .validated_targets
        .retain(|index| staged.targets.contains(index));
    if !staged.captures {
        // The record gives a capture that a later instruction loads. A total
        // and a gathered set can name cards that this player cannot see.
        state.captures.retain(|tag, _| {
            (matches!(
                *tag,
                vizier_rules::GATHERED_CREATURE_TYPES_CAPTURE
                    | vizier_rules::GATHERED_COLORS_CAPTURE
            ) || !vizier_rules::performed_total_capture(*tag) && !gathered_capture(*tag))
                && staged.kept_captures.contains(tag)
        });
        state.invalid_captures.clear();
    }
    // The answer replaces these, and the rebuild skips what wrote them.
    for capture in staged.overwritten {
        state.captures.remove(&capture.tag);
        state.invalid_captures.remove(&capture.tag);
    }
    state
        .captures
        .retain(|tag, value| !is_empty_record(value) || !tells_what_happened(*tag));
    state.remaining_work = 0;
    value
}
