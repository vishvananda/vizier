//! A closed guard contract permits rebuilding the discard after its draws committed.
use vizier_rules::{
    ActionKind, Operation, Program, ProgramKind, ProposalKind, QueryKind, ValueType,
};

#[must_use]
pub fn decode(program: &Program) -> Option<(i64, i64)> {
    if program.kind != ProgramKind::Resolution || !program.captures.is_empty() {
        return None;
    }
    let [player] = program.parameters.as_slice() else {
        return None;
    };
    if player.value_type != ValueType::Player {
        return None;
    }
    let [
        Operation::Query {
            out: guard,
            kind: QueryKind::SpellUsedTeamwork,
            inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if !inputs.is_empty() || guard != condition {
        return None;
    }
    let [
        Operation::ConstInt {
            out: count,
            value: paid_draw,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: paid_inputs,
        },
    ] = then_operations.as_slice()
    else {
        return None;
    };
    if paid_inputs.as_slice() != [*player, *count] {
        return None;
    }
    let [
        Operation::ConstInt {
            out: draw,
            value: unpaid_draw,
        },
        Operation::ConstInt {
            out: discard,
            value: discard_count,
        },
        Operation::ConstBool {
            out: only_drawn,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::DrawThenDiscardChosen,
            inputs: unpaid_inputs,
            continuation_slot: Some(0),
            ..
        },
    ] = else_operations.as_slice()
    else {
        return None;
    };
    if unpaid_inputs.as_slice() != [*player, *draw, *discard, *only_drawn]
        || paid_draw != unpaid_draw
        || *paid_draw <= 0
        || *discard_count <= 0
    {
        return None;
    }
    Some((*paid_draw, *discard_count))
}
