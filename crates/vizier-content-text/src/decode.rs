//! Shared structural decoding of already-verified programs.
use std::collections::BTreeMap;
use vizier_rules::{
    ActionKind, DurationKind, OperationIr as Operation, ProgramIr as Program, ProposalKind,
    QueryKind, Register, ValueType,
};

/// A program shape that a particular renderer cannot interpret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramShapeError(pub &'static str);
impl std::fmt::Display for ProgramShapeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for ProgramShapeError {}

/// Index top-level constants and inspect typed operands. This is not an IR
/// verifier: the caller must verify capabilities, scopes and work bounds first.
/// Nested constants are intentionally not promoted into the containing scope.
pub struct ProgramDecoder<'a, Q = QueryKind, A = ActionKind, C = vizier_rules::ContributionKind> {
    program: &'a Program<Q, A, C>,
    integers: BTreeMap<Register, i64>,
    booleans: BTreeMap<Register, bool>,
    durations: BTreeMap<Register, DurationKind>,
}
impl<'a, Q, A: Copy + PartialEq, C> ProgramDecoder<'a, Q, A, C> {
    /// # Errors
    /// Refuses a missing, duplicated or incompatible expected operand shape.
    pub fn new(program: &'a Program<Q, A, C>) -> Result<Self, ProgramShapeError> {
        let mut integers = BTreeMap::new();
        let mut booleans = BTreeMap::new();
        let mut durations = BTreeMap::new();
        for operation in &program.operations {
            match operation {
                Operation::ConstInt { out, value } if integers.insert(*out, *value).is_some() => {
                    return Err(ProgramShapeError("single-assignment integer constants"));
                }
                Operation::ConstBool { out, value } if booleans.insert(*out, *value).is_some() => {
                    return Err(ProgramShapeError("single-assignment boolean constants"));
                }
                Operation::ConstDuration { out, value }
                    if durations.insert(*out, value.clone()).is_some() =>
                {
                    return Err(ProgramShapeError("single-assignment duration constants"));
                }
                _ => {}
            }
        }
        Ok(Self {
            program,
            integers,
            booleans,
            durations,
        })
    }

    /// # Errors
    /// Refuses a missing, duplicated or incompatible expected operand shape.
    pub fn unique_proposal(&self, kind: ProposalKind) -> Result<&'a [Register], ProgramShapeError> {
        let mut proposals = self.program.operations.iter().filter_map(|operation| {
            if let Operation::ProposeEvent {
                kind: actual,
                inputs,
            } = operation
                && *actual == kind
            {
                return Some(inputs.as_slice());
            }
            None
        });
        let inputs = proposals
            .next()
            .ok_or(ProgramShapeError("one expected typed event proposal"))?;
        if proposals.next().is_some() {
            return Err(ProgramShapeError("one expected typed event proposal"));
        }
        Ok(inputs)
    }
    /// # Errors
    /// Refuses a missing, duplicated or incompatible expected operand shape.
    pub fn captured_register(&self, tag: u16) -> Result<Register, ProgramShapeError> {
        let mut captures = self.program.operations.iter().filter_map(|operation| {
            if let Operation::Capture { capture_tag, value } = operation
                && *capture_tag == tag
            {
                return Some(*value);
            }
            None
        });
        let register = captures
            .next()
            .ok_or(ProgramShapeError("captured integer value"))?;
        if captures.next().is_some() {
            return Err(ProgramShapeError("unique captured integer value"));
        }
        Ok(register)
    }
    /// # Errors
    /// Refuses a missing, duplicated or incompatible expected operand shape.
    pub fn require_capture(
        &self,
        tag: u16,
        value_type: ValueType,
    ) -> Result<(), ProgramShapeError> {
        let matches = self
            .program
            .operations
            .iter()
            .filter(|operation| {
                matches!(
                    operation,
                    Operation::Capture { capture_tag, value }
                        if *capture_tag == tag && value.value_type == value_type
                )
            })
            .count();
        (matches == 1)
            .then_some(())
            .ok_or(ProgramShapeError("one typed captured value"))
    }
    /// # Errors
    /// Refuses a missing, duplicated or incompatible expected operand shape.
    pub fn unique_action(&self, expected: A) -> Result<&'a [Register], ProgramShapeError> {
        let mut actions = self.program.operations.iter().filter_map(|operation| {
            if let Operation::ApplyAction { kind, inputs, .. } = operation
                && *kind == expected
            {
                return Some(inputs.as_slice());
            }
            None
        });
        let inputs = actions
            .next()
            .ok_or(ProgramShapeError("one expected typed action"))?;
        if actions.next().is_some() {
            return Err(ProgramShapeError("one expected typed action"));
        }
        Ok(inputs)
    }
    /// # Errors
    /// Refuses a missing, duplicated or incompatible expected operand shape.
    pub fn duration(&self, register: Register) -> Result<DurationKind, ProgramShapeError> {
        self.durations
            .get(&register)
            .cloned()
            .ok_or(ProgramShapeError("constant duration"))
    }
    /// # Errors
    /// Refuses a missing, duplicated or incompatible expected operand shape.
    pub fn boolean(&self, register: Register) -> Result<bool, ProgramShapeError> {
        self.booleans
            .get(&register)
            .copied()
            .ok_or(ProgramShapeError("constant boolean action input"))
    }
    /// # Errors
    /// Refuses a missing, duplicated or incompatible expected operand shape.
    pub fn integer(&self, register: Register) -> Result<i64, ProgramShapeError> {
        self.integers
            .get(&register)
            .copied()
            .ok_or(ProgramShapeError("constant integer action input"))
    }
    /// # Errors
    /// Refuses a missing, duplicated or incompatible expected operand shape.
    pub fn require_validated_target(&self, target: Register) -> Result<(), ProgramShapeError> {
        self.program
            .operations
            .iter()
            .any(|operation| {
                matches!(operation, Operation::ValidateTarget { target: validated, .. } if *validated == target)
            })
            .then_some(())
            .ok_or(ProgramShapeError(
                "validated action target",
            ))
    }
    /// # Errors
    /// Refuses a missing, duplicated or incompatible expected operand shape.
    pub fn require_player_parameter(&self, register: Register) -> Result<(), ProgramShapeError> {
        (register.value_type == ValueType::Player && self.program.parameters.contains(&register))
            .then_some(())
            .ok_or(ProgramShapeError("player program parameter"))
    }
    #[must_use]
    pub const fn integers(&self) -> &BTreeMap<Register, i64> {
        &self.integers
    }
    #[must_use]
    pub const fn booleans(&self) -> &BTreeMap<Register, bool> {
        &self.booleans
    }
    #[must_use]
    pub const fn durations(&self) -> &BTreeMap<Register, DurationKind> {
        &self.durations
    }
}
