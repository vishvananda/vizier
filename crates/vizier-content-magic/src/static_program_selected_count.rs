use vizier_rules::{ContributionKind, Operation, Program, ProgramKind, QueryKind, ValueType};

use crate::StaticOperation;

pub(super) fn decode(program: &Program) -> Option<StaticOperation> {
    let [source] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstSubtype {
            out: selector,
            value: subtype,
        },
        Operation::Query {
            out: count,
            kind: QueryKind::ObjectOtherControlledSubtypeCount,
            inputs: count_inputs,
        },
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
        Operation::EmitContribution {
            kind: ContributionKind::ModifyPowerToughness,
            inputs: contribution_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::ContinuousContribution
        && program.captures.is_empty()
        && source.value_type == ValueType::Object
        && !subtype.is_empty()
        && selector.value_type == ValueType::Subtype
        && [
            count,
            power_factor,
            toughness_factor,
            power_amount,
            toughness_amount,
        ]
        .into_iter()
        .all(|register| register.value_type == ValueType::Int)
        && count_inputs.as_slice() == [*source, *selector]
        && *power_count == *count
        && *power_coefficient == *power_factor
        && *toughness_count == *count
        && *toughness_coefficient == *toughness_factor
        && contribution_inputs.as_slice() == [*power_amount, *toughness_amount])
    .then(
        || StaticOperation::ModifyPowerToughnessByOtherControlledSubtype {
            subtype: subtype.clone(),
            power: *power,
            toughness: *toughness,
        },
    )
}
