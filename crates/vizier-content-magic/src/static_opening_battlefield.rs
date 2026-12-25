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

/// Whether the program lets its card be revealed from the opening hand (CR
/// 103.6b), and if so whether each opponent gets a trigger of their own.
#[must_use]
pub fn opening_reveal(program: &Program) -> Option<bool> {
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
    {
        return None;
    }
    let [
        Operation::ConstInt { out, value },
        Operation::EmitRestriction {
            kind: RestrictionKind::RevealFromOpeningHand,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (inputs.as_slice() == [*out] && matches!(value, 0 | 1)).then_some(*value == 1)
}
