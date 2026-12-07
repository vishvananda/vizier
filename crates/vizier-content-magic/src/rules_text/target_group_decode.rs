//! Decode the common legal-target-group iteration envelope.
use vizier_rules::{Capability, IterationAuthority, Operation, Program, SelectorKind, ValueType};

pub(super) fn scalar_program(program: &Program, maximum: u16) -> Option<Program> {
    scalar_program_in_group(program, 1, maximum)
}

pub(super) fn scalar_program_in_group(
    program: &Program,
    group_id: i64,
    maximum: u16,
) -> Option<Program> {
    let [
        Operation::ConstInt { out: group, value },
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargetsInGroup,
            inputs,
            maximum: select_max,
        },
        Operation::ForEach {
            collection,
            item,
            maximum: loop_max,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let [ability, input_group] = inputs.as_slice() else {
        return None;
    };
    if *value != group_id
        || *input_group != *group
        || *collection != *targets
        || *select_max != maximum
        || *loop_max != maximum
        || item.value_type != ValueType::Target
        || group.value_type != ValueType::Int
        || targets.value_type != ValueType::TargetSet
        || ability.value_type != ValueType::Ability
        || !program.parameters.contains(ability)
    {
        return None;
    }
    let mut scalar = program.clone();
    // A scalar effect with no ability parameter received one solely for selection.
    if ability.index.checked_add(1) == Some(group.index) {
        scalar.parameters.retain(|r| r != ability);
    }
    scalar.parameters.insert(0, *item);
    scalar.operations.clone_from(operations);
    scalar.operations.push(Operation::Return);
    scalar
        .required_capabilities
        .remove(&Capability::CandidateSelection);
    Some(scalar)
}
