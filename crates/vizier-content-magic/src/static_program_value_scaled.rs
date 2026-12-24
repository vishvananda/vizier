//! A change of power and toughness by the value that the contribution's count
//! program supplies (rule 613.4c). The one parameter is that value. Keyword
//! grants of the same ability follow the change (rule 613.6).

use vizier_rules::{ContributionKind, Operation, Program, ProgramKind, Register, ValueType};

use crate::{GrantedKeyword, StaticOperation};

/// One axis of a base value: the value times a factor, then a fixed part
/// (rule 613.4b). The other axis keeps what it had.
fn decode_axis(program: &Program) -> Option<StaticOperation> {
    let [value] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstInt {
            out: factor_register,
            value: factor,
        },
        Operation::CheckedMultiply { out, left, right },
        tail @ ..,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.captures.is_empty()
        || ![*value, *factor_register, *out]
            .into_iter()
            .all(|register| register.value_type == ValueType::Int)
        || left != value
        || right != factor_register
    {
        return None;
    }
    let (fixed, amount, tail) = if let [
        Operation::ConstInt {
            out: fixed_register,
            value: fixed,
        },
        Operation::CheckedAdd {
            out: total,
            left,
            right,
        },
        rest @ ..,
    ] = tail
    {
        if left != out || right != fixed_register || total.value_type != ValueType::Int {
            return None;
        }
        (*fixed, *total, rest)
    } else {
        (0, *out, tail)
    };
    let [
        Operation::EmitContribution { kind, inputs },
        Operation::Return,
    ] = tail
    else {
        return None;
    };
    if inputs.as_slice() != [amount] {
        return None;
    }
    let factor = *factor;
    match *kind {
        ContributionKind::SetBasePower => {
            Some(StaticOperation::SetBasePowerByValue { factor, fixed })
        }
        ContributionKind::SetBaseToughness => {
            Some(StaticOperation::SetBaseToughnessByValue { factor, fixed })
        }
        _ => None,
    }
}

pub(super) fn decode(program: &Program) -> Option<Vec<StaticOperation>> {
    if let Some(operation) = decode_axis(program) {
        return Some(vec![operation]);
    }
    let [value] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstInt {
            out: power_factor,
            value: power,
        },
        Operation::ConstInt {
            out: toughness_factor,
            value: toughness,
        },
        Operation::CheckedMultiply {
            out: power_amount,
            left: power_count,
            right: power_coefficient,
        },
        Operation::CheckedMultiply {
            out: toughness_amount,
            left: toughness_count,
            right: toughness_coefficient,
        },
        tail @ ..,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let shape = program.kind == ProgramKind::ContinuousContribution
        && program.captures.is_empty()
        && [
            value,
            power_factor,
            toughness_factor,
            power_amount,
            toughness_amount,
        ]
        .into_iter()
        .all(|register| register.value_type == ValueType::Int)
        && power_count == value
        && power_coefficient == power_factor
        && toughness_count == value
        && toughness_coefficient == toughness_factor;
    if !shape {
        return None;
    }
    let (fixed, amounts, tail) = fixed_parts([*power_amount, *toughness_amount], tail)?;
    let [
        Operation::EmitContribution {
            kind:
                kind
                @ (ContributionKind::ModifyPowerToughness | ContributionKind::SetBasePowerToughness),
            inputs,
        },
        grants @ ..,
        Operation::Return,
    ] = tail
    else {
        return None;
    };
    if inputs.as_slice() != amounts {
        return None;
    }
    let first = if *kind == ContributionKind::SetBasePowerToughness {
        // A base value takes no keyword grant in one program.
        if !grants.is_empty() {
            return None;
        }
        StaticOperation::SetBasePowerToughnessByValue {
            power: *power,
            toughness: *toughness,
            fixed_power: fixed[0],
            fixed_toughness: fixed[1],
        }
    } else {
        StaticOperation::ModifyPowerToughnessByValue {
            power: *power,
            toughness: *toughness,
            fixed_power: fixed[0],
            fixed_toughness: fixed[1],
        }
    };
    let mut operations = vec![first];
    let (grants, rest) = grants.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    for grant in grants {
        let [
            Operation::ConstInt { out, value },
            Operation::EmitContribution {
                kind: ContributionKind::GrantKeyword,
                inputs,
            },
        ] = grant
        else {
            return None;
        };
        if out.value_type != ValueType::Int || inputs.as_slice() != [*out] {
            return None;
        }
        operations.push(StaticOperation::GrantSelectedKeyword(
            GrantedKeyword::from_runtime_tag(*value)?,
        ));
    }
    Some(operations)
}

/// The optional additions of a fixed part to each multiplied axis, with the
/// registers that the contribution then reads.
fn fixed_parts(
    amounts: [Register; 2],
    tail: &[Operation],
) -> Option<([i64; 2], [Register; 2], &[Operation])> {
    let [
        Operation::ConstInt {
            out: power_fixed,
            value: power,
        },
        Operation::ConstInt {
            out: toughness_fixed,
            value: toughness,
        },
        Operation::CheckedAdd {
            out: power_total,
            left: power_left,
            right: power_right,
        },
        Operation::CheckedAdd {
            out: toughness_total,
            left: toughness_left,
            right: toughness_right,
        },
        rest @ ..,
    ] = tail
    else {
        return Some(([0, 0], amounts, tail));
    };
    let shape = [power_fixed, toughness_fixed, power_total, toughness_total]
        .into_iter()
        .all(|register| register.value_type == ValueType::Int)
        && (*power_left, *toughness_left) == (amounts[0], amounts[1])
        && power_right == power_fixed
        && toughness_right == toughness_fixed
        && [*power, *toughness] != [0, 0];
    shape.then_some(([*power, *toughness], [*power_total, *toughness_total], rest))
}
