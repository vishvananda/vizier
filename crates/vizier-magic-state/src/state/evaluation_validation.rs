//! Evaluation error type and program-bound validation for owned continuations.

use std::fmt;

use vizier_rules::{
    ActionKind, Operation, Program, ProposalKind, QueryKind, Register, SelectorKind, ValueType,
    VerificationReport,
};

use super::{
    EvaluatedProposal, EvaluationBlockStep, EvaluationBranch, EvaluationContinuation,
    EvaluationFrame, EvaluationGroup, EvaluationRegisterFile, EvaluationValue, TargetRef,
};
use crate::state::{EvaluatedZoneMove, SimultaneousProposalKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvaluationError {
    ProgramVerification,
    ParameterCount {
        expected: usize,
        actual: usize,
    },
    ParameterType {
        register: u16,
        expected: ValueType,
        actual: ValueType,
    },
    MissingRegister(u16),
    RegisterType {
        register: u16,
        expected: ValueType,
        actual: ValueType,
    },
    UnsupportedOperation(&'static str),
    UnsupportedProposal(ProposalKind),
    UnsupportedAction(ActionKind),
    UnregisteredNative(u32),
    UnsupportedNative(u32),
    NativeArguments(u32),
    InvalidManaKind(i64),
    InvalidManaAmount(i64),
    InvalidTextWordDomain(i64),
    InvalidDrawCount(i64),
    InvalidDiscardCount(i64),
    InvalidTokenCount(i64),
    InvalidActionCount(i64),
    SelectionBoundExceeded {
        actual: usize,
        maximum: u16,
    },
    UnsupportedCaptureValue(ValueType),
    InvalidPermanentTypeMask(i64),
    InvalidBasicLandTypeMask(i64),
    InvalidColorMask(i64),
    InvalidGrantedKeyword(i64),
    InvalidObjectReference,
    IntegerOverflow,
    DivisionByZero,
    MissingObjectController,
    MissingObjectOwner,
    MissingRegion,
    MissingSelectorQuery(SelectorKind),
    /// An object predicate atom could not be answered for a member.
    MissingPredicateQuery,
    MissingStateQuery(QueryKind),
    UnavailableSelectorQuery(SelectorKind),
    UnavailableStateQuery(QueryKind),
    MissingTargetDivision,
    InvalidTargetDivision {
        expected: i64,
        actual: i64,
    },
    ExplicitFailure(u16),
    WorkBudgetExhausted {
        required: u64,
        remaining: u64,
    },
}

impl fmt::Display for EvaluationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ProgramVerification => formatter.write_str("program verification failed"),
            Self::ParameterCount { expected, actual } => {
                write!(
                    formatter,
                    "program expected {expected} parameters, received {actual}"
                )
            }
            Self::ParameterType {
                register,
                expected,
                actual,
            }
            | Self::RegisterType {
                register,
                expected,
                actual,
            } => write!(
                formatter,
                "register {register} expected {expected:?}, received {actual:?}"
            ),
            Self::MissingRegister(register) => write!(formatter, "register {register} is unset"),
            Self::IntegerOverflow => write!(formatter, "integer operation overflowed"),
            Self::DivisionByZero => write!(formatter, "integer division by zero"),
            Self::UnsupportedOperation(operation) => {
                write!(formatter, "runtime does not support {operation}")
            }
            Self::UnsupportedProposal(kind) => write!(formatter, "unsupported proposal {kind:?}"),
            Self::UnsupportedAction(kind) => write!(formatter, "unsupported action {kind:?}"),
            Self::UnregisteredNative(id) => {
                write!(formatter, "native operation {id} is not registered")
            }
            Self::UnsupportedNative(id) => {
                write!(formatter, "native operation {id} has no runtime")
            }
            Self::NativeArguments(id) => write!(
                formatter,
                "native operation {id} received invalid arguments"
            ),
            Self::InvalidManaKind(kind) => write!(formatter, "invalid mana kind {kind}"),
            Self::InvalidManaAmount(amount) => write!(formatter, "invalid mana amount {amount}"),
            Self::InvalidTextWordDomain(domain) => {
                write!(formatter, "invalid text-word domain {domain}")
            }
            Self::InvalidDrawCount(count) => write!(formatter, "invalid draw count {count}"),
            Self::InvalidDiscardCount(count) => write!(formatter, "invalid discard count {count}"),
            Self::InvalidTokenCount(count) => write!(formatter, "invalid token count {count}"),
            Self::InvalidActionCount(count) => write!(formatter, "invalid action count {count}"),
            Self::SelectionBoundExceeded { actual, maximum } => write!(
                formatter,
                "selection produced {actual} values above its {maximum} item bound"
            ),
            Self::UnsupportedCaptureValue(value_type) => {
                write!(
                    formatter,
                    "unsupported continuous-effect capture {value_type:?}"
                )
            }
            Self::InvalidPermanentTypeMask(mask) => {
                write!(formatter, "invalid permanent type mask {mask}")
            }
            Self::InvalidBasicLandTypeMask(mask) => {
                write!(formatter, "invalid basic land type mask {mask}")
            }
            Self::InvalidColorMask(mask) => write!(formatter, "invalid color mask {mask}"),
            Self::InvalidGrantedKeyword(keyword) => {
                write!(formatter, "invalid granted keyword {keyword}")
            }
            Self::InvalidObjectReference => {
                write!(
                    formatter,
                    "damage proposal requires a live object reference"
                )
            }
            Self::MissingObjectController => write!(formatter, "object has no controller"),
            Self::MissingObjectOwner => write!(formatter, "target has no object owner"),
            Self::MissingRegion => write!(formatter, "region is unavailable"),
            Self::MissingSelectorQuery(kind) => {
                write!(formatter, "selector query {kind:?} failed")
            }
            Self::MissingPredicateQuery => write!(formatter, "object predicate query failed"),
            Self::MissingStateQuery(kind) => write!(formatter, "state query {kind:?} failed"),
            Self::UnavailableSelectorQuery(kind) => {
                write!(formatter, "selector query {kind:?} needs unavailable state")
            }
            Self::UnavailableStateQuery(kind) => {
                write!(formatter, "state query {kind:?} needs unavailable state")
            }
            Self::MissingTargetDivision => write!(formatter, "target division is unavailable"),
            Self::InvalidTargetDivision { expected, actual } => write!(
                formatter,
                "target division totals {actual}, but damage requires {expected}"
            ),
            Self::ExplicitFailure(code) => write!(formatter, "program failed with code {code}"),
            Self::WorkBudgetExhausted {
                required,
                remaining,
            } => write!(
                formatter,
                "program requires {required} work units with {remaining} remaining"
            ),
        }
    }
}

impl std::error::Error for EvaluationError {}

fn invalid_cursor() -> EvaluationError {
    EvaluationError::UnsupportedOperation("invalid evaluation cursor")
}

/// Resolves a block path within a verified program.
///
/// # Errors
/// Returns `EvaluationError::UnsupportedOperation` when any step is out of bounds
/// or points to an incompatible branch.
pub fn evaluation_block_at<'a>(
    mut root: &'a [Operation],
    path: &[EvaluationBlockStep],
) -> Result<&'a [Operation], EvaluationError> {
    for step in path {
        let instruction = usize::try_from(step.instruction).map_err(|_| invalid_cursor())?;
        root = match (root.get(instruction), &step.branch) {
            (
                Some(Operation::If {
                    then_operations, ..
                }),
                EvaluationBranch::Then,
            ) => then_operations,
            (
                Some(Operation::If {
                    else_operations, ..
                }),
                EvaluationBranch::Else,
            ) => else_operations,
            (Some(Operation::ForEach { operations, .. }), EvaluationBranch::Iteration)
            | (Some(Operation::Simultaneous { operations, .. }), EvaluationBranch::Simultaneous)
            | (
                Some(Operation::ProposeZoneMoveThen { operations, .. }),
                EvaluationBranch::ZoneMoveThen,
            ) => operations,
            _ => return Err(invalid_cursor()),
        };
    }
    Ok(root)
}

fn require(
    registers: &EvaluationRegisterFile,
    register: u16,
    expected: ValueType,
) -> Result<&EvaluationValue, EvaluationError> {
    match registers.get(register) {
        Some(value) if value.value_type() == expected => Ok(value),
        Some(value) => Err(EvaluationError::RegisterType {
            register,
            expected,
            actual: value.value_type(),
        }),
        None => Err(EvaluationError::MissingRegister(register)),
    }
}

fn target_reference(
    registers: &EvaluationRegisterFile,
    register: u16,
) -> Result<TargetRef, EvaluationError> {
    match registers.get(register) {
        Some(EvaluationValue::Target(value)) => Ok(value.clone()),
        Some(EvaluationValue::Player(value)) => Ok(TargetRef::Player(*value)),
        Some(value) => Err(EvaluationError::RegisterType {
            register,
            expected: ValueType::Target,
            actual: value.value_type(),
        }),
        None => Err(EvaluationError::MissingRegister(register)),
    }
}

fn evaluate_zone_move(
    inputs: &[Register],
    registers: &EvaluationRegisterFile,
) -> Result<EvaluatedZoneMove, EvaluationError> {
    let (target, destination, controller, enters_tapped) = match inputs {
        [target, destination, controller] => (*target, *destination, *controller, false),
        [target, destination, controller, tapped] => {
            let EvaluationValue::Bool(value) = require(registers, tapped.index, ValueType::Bool)?
            else {
                unreachable!("require checked the value type")
            };
            (*target, *destination, *controller, *value)
        }
        _ => return Err(EvaluationError::UnsupportedProposal(ProposalKind::ZoneMove)),
    };
    let EvaluationValue::Target(target_ref) = require(registers, target.index, ValueType::Target)?
    else {
        unreachable!("require checked the value type")
    };
    let EvaluationValue::Region(region) = require(registers, destination.index, ValueType::Region)?
    else {
        unreachable!("require checked the value type")
    };
    let EvaluationValue::Player(player) = require(registers, controller.index, ValueType::Player)?
    else {
        unreachable!("require checked the value type")
    };
    Ok(EvaluatedZoneMove {
        target: target_ref.clone(),
        destination: *region,
        controller: *player,
        enters_tapped,
    })
}

impl EvaluationContinuation {
    /// Checks that this continuation's registers, cursor, captures and work
    /// budget are consistent with a verified program.
    ///
    /// # Errors
    /// Returns `EvaluationError` when any cursor frame, register type, capture
    /// or budget bound is invalid for `program` and `report`.
    pub fn validate_for_program(
        &self,
        program: &Program,
        report: VerificationReport,
    ) -> Result<(), EvaluationError> {
        if self.registers.values.len() > usize::from(u16::MAX) + 1
            || self.cursor.frames.len() > vizier_rules::MAXIMUM_OPERATION_DEPTH
            || usize::try_from(self.cursor.root_next)
                .map_or(true, |next| next > program.operations.len())
            || (self.cursor.complete && !self.cursor.frames.is_empty())
            || self.state.remaining_work > report.worst_case_work
        {
            return Err(invalid_cursor());
        }
        for parameter in &program.parameters {
            if self
                .registers
                .get(parameter.index)
                .is_none_or(|value| value.value_type() != parameter.value_type)
            {
                return Err(invalid_cursor());
            }
        }
        for index in &self.state.validated_targets {
            target_reference(&self.registers, *index).map_err(|_| invalid_cursor())?;
        }
        for (tag, value) in &self.state.captures {
            if (*tag == vizier_rules::GATHERED_CREATURE_TYPES_CAPTURE)
                != matches!(value, EvaluationValue::CreatureTypes(_))
                || (*tag == vizier_rules::GATHERED_COLORS_CAPTURE)
                    != matches!(value, EvaluationValue::PlayerColors(_))
                || matches!(value, EvaluationValue::PlayerColors(colors)
                    if colors.is_empty() || colors.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
                || matches!(value, EvaluationValue::CreatureTypes(types)
                    if types.is_empty() || types.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
            {
                return Err(invalid_cursor());
            }
            if !program
                .captures
                .iter()
                .any(|capture| capture.tag == *tag && capture.value_type == value.value_type())
            {
                return Err(invalid_cursor());
            }
        }
        if self
            .state
            .invalid_captures
            .iter()
            .any(|tag| !program.captures.iter().any(|capture| capture.tag == *tag))
        {
            return Err(invalid_cursor());
        }
        let mut parent_path = &[][..];
        let mut parent_next = self.cursor.root_next;
        for frame in &self.cursor.frames {
            let Some((step, prefix)) = frame.path.split_last() else {
                return Err(invalid_cursor());
            };
            if prefix != parent_path || step.instruction.checked_add(1) != Some(parent_next) {
                return Err(invalid_cursor());
            }
            let parent = evaluation_block_at(&program.operations, prefix)?;
            let operation = parent
                .get(usize::try_from(step.instruction).map_err(|_| invalid_cursor())?)
                .ok_or_else(invalid_cursor)?;
            let body = evaluation_block_at(&program.operations, &frame.path)?;
            if usize::try_from(frame.next).map_or(true, |next| next > body.len()) {
                return Err(invalid_cursor());
            }
            validate_frame(self, frame, operation, step.branch)?;
            parent_path = &frame.path;
            parent_next = frame.next;
        }
        Ok(())
    }
}

fn validate_frame(
    continuation: &EvaluationContinuation,
    frame: &EvaluationFrame,
    operation: &Operation,
    branch: EvaluationBranch,
) -> Result<(), EvaluationError> {
    match (operation, branch, &frame.iteration, &frame.group) {
        (
            Operation::If { condition, .. },
            EvaluationBranch::Then | EvaluationBranch::Else,
            None,
            None,
        ) => {
            if continuation
                .state
                .invalid_registers
                .contains(&condition.index)
                || continuation.registers.get(condition.index)
                    != Some(&EvaluationValue::Bool(branch == EvaluationBranch::Then))
            {
                return Err(invalid_cursor());
            }
        }
        (
            Operation::ForEach { item, maximum, .. },
            EvaluationBranch::Iteration,
            Some(iteration),
            None,
        ) => {
            let next = usize::try_from(iteration.next).map_err(|_| invalid_cursor())?;
            if iteration.item != item.index
                || next == 0
                || next > iteration.values.len()
                || iteration.values.len() > usize::from(*maximum)
                || iteration
                    .values
                    .iter()
                    .any(|value| value.value_type() != item.value_type)
                || continuation.registers.get(item.index) != iteration.values.get(next - 1)
            {
                return Err(invalid_cursor());
            }
        }
        (
            Operation::Simultaneous {
                maximum,
                operations,
            },
            EvaluationBranch::Simultaneous,
            None,
            Some(EvaluationGroup::Simultaneous {
                maximum: stored,
                effects,
            }),
        ) => {
            let kind = vizier_rules::simultaneous_proposal_kind(operations)
                .map(SimultaneousProposalKind::Proposal)
                .or_else(|| {
                    vizier_rules::simultaneous_loses_game(operations)
                        .then_some(SimultaneousProposalKind::LoseGame)
                });
            if maximum != stored
                || effects.len() > usize::from(*maximum)
                || kind.is_none()
                || effects
                    .iter()
                    .any(|effect| effect.simultaneous_kind() != kind)
            {
                return Err(invalid_cursor());
            }
        }
        (
            Operation::ProposeZoneMoveThen { inputs, .. },
            EvaluationBranch::ZoneMoveThen,
            None,
            Some(EvaluationGroup::ZoneMoveThen { movement, effects }),
        ) => {
            if evaluate_zone_move(inputs, &continuation.registers)
                .ok()
                .as_ref()
                != Some(movement)
                || effects.iter().any(|effect| {
                    matches!(
                        effect,
                        EvaluatedProposal::Damage { .. } | EvaluatedProposal::DamageBatch { .. }
                    )
                })
            {
                return Err(invalid_cursor());
            }
        }
        _ => return Err(invalid_cursor()),
    }
    Ok(())
}
