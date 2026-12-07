//! Recognize activated programs whose recipient is the controller of their grantor.

use vizier_rules::{Operation, Program, ProposalKind, QueryKind, Register, ValueType};

/// Return the program parameter carrying the granting permanent for the typed
/// sacrifice-and-draw sequence used by Aura-granted abilities.
#[must_use]
pub fn parameter(program: &Program) -> Option<Register> {
    let [grantor] = program.parameters.as_slice() else {
        return None;
    };
    if grantor.value_type != ValueType::Object {
        return None;
    }
    let [
        Operation::Query {
            out: controller,
            kind: QueryKind::Controller,
            inputs: controller_input,
        },
        Operation::ConstInt {
            out: count,
            value: 1,
        },
        Operation::AsTarget {
            out: sacrificed,
            input: sacrificed_object,
        },
        Operation::ApplyAction {
            kind: vizier_rules::ActionKind::SacrificeObject,
            inputs: sacrifice_input,
            ..
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: draw_input,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (*controller != *count
        && controller.value_type == ValueType::Player
        && controller_input.as_slice() == [*grantor]
        && sacrificed_object == grantor
        && sacrifice_input.as_slice() == [*sacrificed]
        && draw_input.as_slice() == [*controller, *count])
    .then_some(*grantor)
}
