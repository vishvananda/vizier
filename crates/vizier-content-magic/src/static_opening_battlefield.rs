//! Typed pregame permission, active only in the kept opening hand.
use vizier_rules::{Operation, Program, ProgramKind, RestrictionKind};

pub const OPENING_BATTLEFIELD_TEXT: &str =
    "If this card is in your opening hand, you may begin the game with it on the battlefield.";

#[must_use]
pub fn is_opening_battlefield_program(program: &Program) -> bool {
    program.kind == ProgramKind::ContinuousContribution
        && program.parameters.is_empty()
        && program.captures.is_empty()
        && program.required_capabilities.is_empty()
        && matches!(program.operations.as_slice(), [
            Operation::EmitRestriction { kind: RestrictionKind::BeginGameOnBattlefield, inputs },
            Operation::Return,
        ] if inputs.is_empty())
}
