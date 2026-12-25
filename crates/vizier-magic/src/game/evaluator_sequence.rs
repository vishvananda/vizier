//! Resumable traversal of verified control flow. Leaf operations have one owner.

use std::collections::{BTreeMap, BTreeSet};
use vizier_engine::work::spend as spend_slice;

#[path = "evaluator_continuation_validation.rs"]
mod validation;

use super::{
    CoreActionEffect, EvaluationError, EvaluationState, Operation, Program, ProgramEffect,
    RegisterFile, Ruleset, RuntimeQueries, RuntimeValue, ValueType, effect_group::Group,
    has_invalid_register, object_set_value, operation, player_set_value, require, target_set_value,
    work,
};

#[derive(Debug, Clone, Copy)]
pub(in crate::game) enum Mode {
    Drain,
    #[cfg(test)]
    UntilEffect,
    SliceUntilEffect {
        work: u64,
    },
    #[cfg(test)]
    Slice {
        work: u64,
    },
}

impl Mode {
    const fn pauses(self) -> bool {
        match self {
            Self::Drain => false,
            Self::SliceUntilEffect { .. } => true,
            #[cfg(test)]
            Self::UntilEffect => true,
            #[cfg(test)]
            Self::Slice { .. } => false,
        }
    }

    fn admits(&mut self, required: u64) -> bool {
        match self {
            Self::Drain => {
                let _ = required;
                true
            }
            #[cfg(test)]
            Self::UntilEffect => true,
            Self::SliceUntilEffect { work } => spend_slice(work, required),
            #[cfg(test)]
            Self::Slice { work } => spend_slice(work, required),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::game) enum Stop {
    Complete,
    Effect,
    Work { required: u64 },
}

type Next<'a> = vizier_engine::continuation::SequenceNext<'a, Operation>;

#[derive(Clone, Copy)]
pub(super) struct Context<'a> {
    pub queries: &'a dyn RuntimeQueries,
    pub ruleset: &'a Ruleset,
    pub operations: &'a [Operation],
}

use crate::state::{
    EvaluationBlockStep as BlockStep, EvaluationBranch as Branch, EvaluationFrame as Frame,
    EvaluationIteration as Iteration,
};
pub(super) use crate::state::{EvaluationContinuation as Continuation, EvaluationCursor as Cursor};

trait CursorExecution {
    fn next_operation<'a>(
        &mut self,
        root: &'a [Operation],
        registers: &mut RegisterFile,
        effects: &mut Vec<ProgramEffect>,
    ) -> Result<Next<'a>, EvaluationError>;
    fn enter(
        &mut self,
        instruction: u32,
        branch: Branch,
        iteration: Option<Iteration>,
        group: Option<Group>,
    );
    fn emit(
        &mut self,
        effect: ProgramEffect,
        effects: &mut Vec<ProgramEffect>,
    ) -> Result<(), EvaluationError>;
    fn terminate(&mut self, registers: &mut RegisterFile) -> Result<(), EvaluationError>;
    fn run(
        &mut self,
        context: Context<'_>,
        registers: &mut RegisterFile,
        state: &mut EvaluationState,
        effects: &mut Vec<ProgramEffect>,
        mode: Mode,
    ) -> Result<Stop, EvaluationError>;
}

impl CursorExecution for Cursor {
    fn next_operation<'a>(
        &mut self,
        root: &'a [Operation],
        registers: &mut RegisterFile,
        effects: &mut Vec<ProgramEffect>,
    ) -> Result<Next<'a>, EvaluationError> {
        self.next_with(
            root,
            |path| block_at(root, path),
            |frame| repeat_iteration(frame, registers),
            |cursor, frame| {
                let Some(group) = frame.group else {
                    return Ok(false);
                };
                let count = effects.len();
                for effect in group.finish()? {
                    cursor.emit(effect, effects)?;
                }
                Ok(effects.len() != count)
            },
            invalid_cursor,
        )
    }

    fn enter(
        &mut self,
        instruction: u32,
        branch: Branch,
        iteration: Option<Iteration>,
        group: Option<Group>,
    ) {
        self.push_frame(
            BlockStep {
                instruction,
                branch,
            },
            iteration,
            group,
        );
    }

    fn emit(
        &mut self,
        effect: ProgramEffect,
        effects: &mut Vec<ProgramEffect>,
    ) -> Result<(), EvaluationError> {
        if let Some(group) = self
            .frames
            .iter_mut()
            .rev()
            .find_map(|frame| frame.group.as_mut())
        {
            group.push(effect)?;
        } else {
            effects.push(effect);
        }
        Ok(())
    }

    fn terminate(&mut self, registers: &mut RegisterFile) -> Result<(), EvaluationError> {
        if let Some(group) = self
            .frames
            .iter()
            .rev()
            .find_map(|frame| frame.group.as_ref())
        {
            return Err(group.terminator_error());
        }
        for frame in self.frames.drain(..).rev() {
            if let Some(iteration) = frame.iteration {
                registers.remove(iteration.item);
            }
        }
        self.complete = true;
        Ok(())
    }

    fn run(
        &mut self,
        context: Context<'_>,
        registers: &mut RegisterFile,
        state: &mut EvaluationState,
        effects: &mut Vec<ProgramEffect>,
        mut mode: Mode,
    ) -> Result<Stop, EvaluationError> {
        loop {
            let (index, operation) =
                match self.next_operation(context.operations, registers, effects)? {
                    Next::Instruction(index, operation) => (index, operation),
                    Next::Effect if mode.pauses() => return Ok(Stop::Effect),
                    Next::Effect => continue,
                    Next::End => return Ok(Stop::Complete),
                };
            let required = work::operation_work(context.ruleset, operation)?;
            if !mode.admits(required) {
                return Ok(Stop::Work { required });
            }
            state.charge(required)?;
            self.advance().map_err(|_| invalid_cursor())?;
            match operation {
                Operation::If { condition, .. } => {
                    if state.invalid_registers.contains(&condition.index) {
                        continue;
                    }
                    let RuntimeValue::Bool(condition) =
                        require(registers, condition.index, ValueType::Bool)?
                    else {
                        unreachable!("require checked the bool register type");
                    };
                    self.enter(
                        index,
                        if *condition {
                            Branch::Then
                        } else {
                            Branch::Else
                        },
                        None,
                        None,
                    );
                }
                Operation::ForEach {
                    collection,
                    item,
                    maximum,
                    ..
                } => {
                    if state.invalid_registers.contains(&collection.index) {
                        continue;
                    }
                    let values = iteration_values(registers, *collection, *item, *maximum)?;
                    if let Some(first) = values.first() {
                        registers.insert(item.index, first.clone());
                        self.enter(
                            index,
                            Branch::Iteration,
                            Some(Iteration {
                                item: item.index,
                                values,
                                next: 1,
                            }),
                            None,
                        );
                    } else {
                        registers.remove(item.index);
                    }
                }
                Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::RepeatProcess,
                    ..
                } => repeat_program(self, context.operations, state, None)?,
                Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::RepeatProcessCapped,
                    inputs,
                    ..
                } => {
                    let [runs] = inputs.as_slice() else {
                        return Err(invalid_cursor());
                    };
                    let RuntimeValue::Int(runs) = require(registers, runs.index, ValueType::Int)?
                    else {
                        unreachable!("require checked the integer register type");
                    };
                    let runs = *runs;
                    repeat_program(self, context.operations, state, Some(runs))?;
                }
                // It only marks where a repeat goes back to.
                Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::ProcessStart,
                    ..
                } => {}
                Operation::Simultaneous { maximum, .. } => self.enter(
                    index,
                    Branch::Simultaneous,
                    None,
                    Some(Group::Simultaneous {
                        maximum: *maximum,
                        effects: Vec::new(),
                    }),
                ),
                Operation::ProposeZoneMoveThen { inputs, .. } => {
                    if !has_invalid_register(inputs, &state.invalid_registers) {
                        self.enter(
                            index,
                            Branch::ZoneMoveThen,
                            None,
                            Some(Group::zone_move_then(inputs, registers)?),
                        );
                    }
                }
                operation @ (Operation::Choose { .. }
                | Operation::PayCost { .. }
                | Operation::ChooseOutsideCard { .. }) => {
                    let count = effects.len();
                    if operation::evaluate_operation(
                        context.queries,
                        context.ruleset,
                        operation,
                        registers,
                        state,
                        effects,
                    )? {
                        self.terminate(registers)?;
                        return Ok(Stop::Complete);
                    }
                    // A decision has no answer until the engine retains
                    // this cursor and resumes it. Continuing would let the
                    // pending placeholder reach a typed consumer.
                    if effects.len() != count {
                        return Ok(Stop::Effect);
                    }
                }
                _ => {
                    let count = effects.len();
                    // These results exist only after the cursor commits.
                    if !mode.pauses()
                        && let Operation::ProposeEventWithResult {
                            kind:
                                kind @ (vizier_rules::ProposalKind::CounterChange
                                | vizier_rules::ProposalKind::CreateToken
                                | vizier_rules::ProposalKind::CreateTokenCopy),
                            ..
                        } = operation
                    {
                        return Err(EvaluationError::UnsupportedProposal(*kind));
                    }
                    let originals = super::text_words::substitute_operands(
                        context.queries,
                        context.operations,
                        self,
                        operation,
                        registers,
                    )?;
                    let result = operation::evaluate_operation(
                        context.queries,
                        context.ruleset,
                        operation,
                        registers,
                        state,
                        effects,
                    );
                    for (operand, original) in originals {
                        registers.insert(operand, original);
                    }
                    if result? {
                        self.terminate(registers)?;
                        return Ok(Stop::Complete);
                    }
                    if let Some(group) = self
                        .frames
                        .iter_mut()
                        .rev()
                        .find_map(|frame| frame.group.as_mut())
                    {
                        for effect in effects.drain(count..) {
                            group.push(effect)?;
                        }
                    }
                    if mode.pauses() && effects.len() != count {
                        return Ok(Stop::Effect);
                    }
                }
            }
        }
    }
}

/// Go back to the start of the process (rule 608.2c): the start of the
/// program, or its `ProcessStart` mark. The captures stay, so the next pass
/// reads what this one recorded and writes it again; the discard record names
/// only the cards of one pass. A process with `runs` stops after that many
/// passes, and the instructions after it follow. A process that never ends is
/// a draw (rule 104.4b), and the bound refuses it. The work is linear in the
/// program.
fn repeat_program(
    cursor: &mut Cursor,
    root: &[Operation],
    state: &mut EvaluationState,
    runs: Option<i64>,
) -> Result<(), EvaluationError> {
    // A group or a loop holds values that a restart would drop.
    if cursor
        .frames
        .iter()
        .any(|frame| frame.group.is_some() || frame.iteration.is_some())
    {
        return Err(invalid_cursor());
    }
    let done = match state.captures.get(&vizier_rules::REPEAT_COUNT_CAPTURE) {
        Some(RuntimeValue::Int(done)) => *done,
        None => 0,
        Some(_) => return Err(invalid_cursor()),
    };
    if runs.is_some_and(|runs| done.saturating_add(1) >= runs) {
        return Ok(());
    }
    if done >= i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) - 1 {
        return Err(EvaluationError::UnsupportedOperation(
            "a process repeated past its bound",
        ));
    }
    state.captures.insert(
        vizier_rules::REPEAT_COUNT_CAPTURE,
        RuntimeValue::Int(done + 1),
    );
    state
        .captures
        .remove(&vizier_rules::DISCARDED_CARDS_CAPTURE);
    state
        .captures
        .remove(&vizier_rules::DISCARDED_COUNT_CAPTURE);
    // A loop gathers its sets for one pass. The amounts of each player add up
    // over the passes.
    state.captures.retain(|tag, _| {
        *tag == vizier_rules::TALLIED_PLAYERS_CAPTURE
            || !vizier_rules::choice_prefix::gathered_capture(*tag)
    });
    let start = root
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::ProcessStart,
                    ..
                }
            )
        })
        .map_or(0, |mark| mark + 1);
    // What the instructions before a mark found stays found.
    if start == 0 {
        state.invalid_registers.clear();
        state.validated_targets.clear();
    }
    cursor.frames.clear();
    cursor.root_next = u32::try_from(start).map_err(|_| invalid_cursor())?;
    Ok(())
}

fn repeat_iteration(
    frame: &mut Frame,
    registers: &mut RegisterFile,
) -> Result<bool, EvaluationError> {
    if let Some(iteration) = &mut frame.iteration {
        let next = usize::try_from(iteration.next).map_err(|_| invalid_cursor())?;
        if let Some(value) = iteration.values.get(next) {
            registers.insert(iteration.item, value.clone());
            iteration.next = iteration.next.checked_add(1).ok_or_else(invalid_cursor)?;
            return Ok(true);
        }
        if next != iteration.values.len() {
            return Err(invalid_cursor());
        }
        registers.remove(iteration.item);
    }
    Ok(false)
}

pub(in crate::game) fn block_at<'a>(
    mut root: &'a [Operation],
    path: &[BlockStep],
) -> Result<&'a [Operation], EvaluationError> {
    for step in path {
        let instruction = usize::try_from(step.instruction).map_err(|_| invalid_cursor())?;
        root = match (root.get(instruction), &step.branch) {
            (
                Some(Operation::If {
                    then_operations, ..
                }),
                Branch::Then,
            ) => then_operations,
            (
                Some(Operation::If {
                    else_operations, ..
                }),
                Branch::Else,
            ) => else_operations,
            (Some(Operation::ForEach { operations, .. }), Branch::Iteration) => operations,
            (Some(Operation::Simultaneous { operations, .. }), Branch::Simultaneous)
            | (Some(Operation::ProposeZoneMoveThen { operations, .. }), Branch::ZoneMoveThen) => {
                operations
            }
            _ => return Err(invalid_cursor()),
        };
    }
    Ok(root)
}

fn invalid_cursor() -> EvaluationError {
    EvaluationError::UnsupportedOperation("invalid evaluation cursor")
}

fn iteration_values(
    registers: &RegisterFile,
    collection: vizier_rules::Register,
    item: vizier_rules::Register,
    maximum: u16,
) -> Result<Vec<RuntimeValue>, EvaluationError> {
    let values = match (collection.value_type, item.value_type) {
        (ValueType::PlayerSet, ValueType::Player) => player_set_value(registers, collection.index)?
            .iter()
            .copied()
            .map(RuntimeValue::Player)
            .collect::<Vec<_>>(),
        (ValueType::ObjectSet, ValueType::Object) => object_set_value(registers, collection.index)?
            .iter()
            .cloned()
            .map(RuntimeValue::Object)
            .collect(),
        (ValueType::TargetSet, ValueType::Target) => target_set_value(registers, collection.index)?
            .iter()
            .cloned()
            .map(RuntimeValue::Target)
            .collect(),
        _ => return Err(EvaluationError::UnsupportedOperation("ForEach")),
    };
    if values.len() > usize::from(maximum) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: values.len(),
            maximum,
        });
    }
    Ok(values)
}

pub(in crate::game) struct Chunk {
    pub effects: Vec<ProgramEffect>,
    pub complete: bool,
    pub fizzled: bool,
    pub stop: Stop,
}

impl Continuation {
    pub(in crate::game) fn next_operation_work(
        &self,
        ruleset: &Ruleset,
        program: &Program,
    ) -> Result<u64, EvaluationError> {
        work::operation_work(ruleset, self.next_instruction(program)?)
    }

    pub(in crate::game) fn next_instruction<'a>(
        &self,
        program: &'a Program,
    ) -> Result<&'a Operation, EvaluationError> {
        let (block, next) = match self.cursor.frames.last() {
            Some(frame) => (block_at(&program.operations, &frame.path)?, frame.next),
            None => (program.operations.as_slice(), self.cursor.root_next),
        };
        usize::try_from(next)
            .ok()
            .and_then(|index| block.get(index))
            .ok_or_else(invalid_cursor)
    }

    /// The operation that the cursor ran last, in its innermost open block.
    pub(in crate::game) fn previous_instruction<'a>(
        &self,
        program: &'a Program,
    ) -> Option<&'a Operation> {
        let (block, next) = match self.cursor.frames.last() {
            Some(frame) => (block_at(&program.operations, &frame.path).ok()?, frame.next),
            None => (program.operations.as_slice(), self.cursor.root_next),
        };
        block.get(usize::try_from(next).ok()?.checked_sub(1)?)
    }

    pub(in crate::game) fn new(
        program: &Program,
        parameters: Vec<RuntimeValue>,
        register_count: usize,
        work_budget: u64,
    ) -> Result<Self, EvaluationError> {
        if program.parameters.len() != parameters.len() {
            return Err(EvaluationError::ParameterCount {
                expected: program.parameters.len(),
                actual: parameters.len(),
            });
        }
        let mut registers = RegisterFile::new(register_count);
        for (register, value) in program.parameters.iter().zip(parameters) {
            if register.value_type != value.value_type() {
                return Err(EvaluationError::ParameterType {
                    register: register.index,
                    expected: register.value_type,
                    actual: value.value_type(),
                });
            }
            registers.insert(register.index, value);
        }
        Ok(Self {
            registers,
            state: EvaluationState {
                validated_targets: BTreeSet::new(),
                invalid_registers: BTreeSet::new(),
                captures: BTreeMap::new(),
                invalid_captures: BTreeSet::new(),
                remaining_work: work_budget,
            },
            cursor: Cursor::new(),
            failed: false,
        })
    }

    pub(in crate::game) fn resume(
        &mut self,
        queries: &dyn RuntimeQueries,
        ruleset: &Ruleset,
        program: &Program,
        mode: Mode,
    ) -> Result<Chunk, EvaluationError> {
        if self.failed {
            return Err(invalid_cursor());
        }
        let mut effects = Vec::new();
        let result = self.cursor.run(
            Context {
                queries,
                ruleset,
                operations: &program.operations,
            },
            &mut self.registers,
            &mut self.state,
            &mut effects,
            mode,
        );
        let stop = result.inspect_err(|_| {
            self.failed = true;
        })?;
        self.mark_library_search(program, &mut effects);
        let complete = self.cursor.complete;
        let fizzled = complete
            && !self.state.validated_targets.is_empty()
            && self
                .state
                .validated_targets
                .is_subset(&self.state.invalid_registers)
            && queries.declared_targets_all_illegal().unwrap_or(true);
        Ok(Chunk {
            effects,
            complete,
            fizzled,
            stop,
        })
    }

    /// Say whether the selection that the cursor ran last is a search (rule
    /// 701.23). A search of several zones says it itself.
    fn mark_library_search(&self, program: &Program, effects: &mut [ProgramEffect]) {
        if let [
            ProgramEffect::CoreAction(CoreActionEffect::ObjectSelection {
                library_owner: Some(_),
                search,
                ..
            }),
        ] = effects
            && let Some(Operation::ApplyAction {
                kind: vizier_rules::ActionKind::BindLibrarySelection,
                inputs,
                ..
            }) = self.previous_instruction(program)
            && !vizier_rules::library_sight::searches_zones(inputs)
            && let Some(candidates) = inputs.get(1)
        {
            *search = vizier_rules::library_sight::reads_whole_library(program, *candidates);
        }
    }

    #[cfg(test)]
    pub(super) const fn remaining_work(&self) -> u64 {
        self.state.remaining_work
    }
}
