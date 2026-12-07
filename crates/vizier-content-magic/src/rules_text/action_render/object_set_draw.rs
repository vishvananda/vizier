use super::super::fragments::{TokenBuilder, number};
use super::super::token::{NumberStyle, RulesTextErrorKind};
use vizier_rules::{Operation, Program, ProposalKind, ValueType};

pub(super) fn split(program: &Program) -> Result<(Program, Option<i64>), RulesTextErrorKind> {
    let mut pump = program.clone();
    let [
        prefix @ ..,
        Operation::ConstInt { out, value },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        if has_draw(&program.operations) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "trailing pump draw sequence",
            ));
        }
        return Ok((pump, None));
    };
    let [player, count] = inputs.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "pump draw operands",
        ));
    };
    if *value <= 0
        || *count != *out
        || count.value_type != ValueType::Int
        || player.value_type != ValueType::Player
        || !program.parameters.contains(player)
        || program
            .parameters
            .iter()
            .filter(|p| p.value_type == ValueType::Player)
            .count()
            != 1
        || has_draw(prefix)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "pump draws for its controller",
        ));
    }
    pump.operations = prefix.to_vec();
    pump.operations.push(Operation::Return);
    Ok((pump, Some(*value)))
}

fn has_draw(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                ..
            }
        )
    })
}

pub(super) fn append(output: &mut TokenBuilder, count: i64) {
    if count == 1 {
        output.text("\nDraw a card.");
    } else {
        output.text("\nDraw ");
        output.token(number(count, NumberStyle::Word));
        output.text(" cards.");
    }
}
