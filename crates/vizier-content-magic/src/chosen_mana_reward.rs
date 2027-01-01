//! Input contract for a mana ability that adds one mana of its recorded color.
use vizier_rules::{ActionKind, Operation, Program, QueryKind, Register, ValueType};

/// Return the player input only for the immediate, mandatory reward. The
/// observer tests the same source that this program reads (rules 106.5, 605.4a).
#[must_use]
pub fn chosen_mana_recipient(program: &Program) -> Option<Register> {
    let [source, player] = program.parameters.as_slice() else {
        return None;
    };
    let operations = match program.operations.as_slice() {
        [Operation::Capture { capture_tag, value }, rest @ ..]
            if *capture_tag == crate::token_copy_program::EXPLICIT_SOURCE.tag
                && value == source =>
        {
            rest
        }
        operations => operations,
    };
    let [
        Operation::Query {
            out: color,
            kind: QueryKind::ObjectChosenColor,
            inputs: read,
        },
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::AddResource,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    (source.value_type == ValueType::Object
        && player.value_type == ValueType::Player
        && read.as_slice() == [*source]
        && inputs.as_slice() == [*player, *color, *amount])
    .then_some(*player)
}
