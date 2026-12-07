//! Canonical executable shape for a source-to-observed counter move.
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};
#[must_use]
pub fn counter_move_program(counter: crate::CounterKind, count: u32) -> Program {
    let source = Register::new(0, ValueType::Target);
    let observed = Register::new(1, ValueType::Object);
    let kind = Register::new(2, ValueType::Int);
    let quantity = Register::new(3, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, observed],
        captures: Vec::new(),
        required_capabilities: [
            Capability::CoreAction(ActionKind::TransferCounters),
            Capability::CounterChangeProposal,
        ]
        .into(),
        operations: vec![
            Operation::ConstInt {
                out: kind,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: quantity,
                value: i64::from(count),
            },
            Operation::ApplyAction {
                kind: ActionKind::TransferCounters,
                inputs: vec![source, observed, kind, quantity],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

/// Refuse any transfer whose operands or operation contract differ from the builder.
#[must_use]
pub fn decode_counter_move(program: &Program) -> Option<(crate::CounterKind, u32)> {
    let [
        Operation::ConstInt { value: kind, .. },
        Operation::ConstInt { value: count, .. },
        ..,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let counter = crate::CounterKind::from_runtime_tag(*kind)?;
    let count = u32::try_from(*count).ok()?;
    (*program == counter_move_program(counter, count)).then_some((counter, count))
}

/// Move one counter of a kind chosen from the legal donor at resolution.
#[must_use]
pub fn move_chosen_counter_program() -> Program {
    let donor = Register::new(0, ValueType::Target);
    let recipient = Register::new(1, ValueType::Target);
    let player = Register::new(2, ValueType::Player);
    let count = Register::new(3, ValueType::Int);
    let options = Register::new(4, ValueType::DecisionOptionSet);
    let chosen = Register::new(5, ValueType::CounterKind);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![donor, recipient, player],
        captures: Vec::new(),
        required_capabilities: [
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::TransferChosenCounters),
            Capability::CounterChangeProposal,
        ]
        .into(),
        operations: vec![
            Operation::ValidateTarget {
                target: donor,
                target_spec: 1,
            },
            Operation::ValidateTarget {
                target: recipient,
                target_spec: 2,
            },
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::Select {
                out: options,
                selector: vizier_rules::SelectorKind::CounterKindsForTransfer,
                inputs: vec![donor, recipient],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Choose {
                out: chosen,
                player,
                options,
                kind: vizier_rules::DecisionKind::CounterKind,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::TransferChosenCounters,
                inputs: vec![donor, recipient, chosen, count],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

/// Put the departed source's counter bag onto one announced target.
#[must_use]
pub fn duplicate_departed_counters_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let donor = Register::new(1, ValueType::Object);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target, donor],
        captures: Vec::new(),
        required_capabilities: [
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::DuplicateDepartedCounters),
            Capability::CounterChangeProposal,
        ]
        .into(),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::DuplicateDepartedCounters,
                inputs: vec![donor, target],
                continuation_slot: None,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

/// The exact source parameter of the one-target source-death program.
#[must_use]
pub fn duplicate_departed_counters_source(program: &Program) -> Option<Register> {
    let [target, donor] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::DuplicateDepartedCounters,
            inputs,
            continuation_slot: None,
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && target.value_type == ValueType::Target
        && donor.value_type == ValueType::Object
        && target == validated
        && inputs.as_slice() == [*donor, *target])
    .then_some(*donor)
}

/// Copy from the captured predecessor to the selected legal recipients of group one.
#[must_use]
pub fn duplicate_departed_counters_target_group_program() -> Program {
    let donor = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let group = Register::new(2, ValueType::Int);
    let recipients = Register::new(3, ValueType::TargetSet);
    let recipient = Register::new(4, ValueType::Target);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![donor, ability],
        captures: Vec::new(),
        required_capabilities: [
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::DuplicateDepartedCounters),
            Capability::CounterChangeProposal,
        ]
        .into(),
        operations: vec![
            Operation::ConstInt {
                out: group,
                value: 1,
            },
            Operation::Select {
                out: recipients,
                selector: vizier_rules::SelectorKind::LegalTargetsInGroup,
                inputs: vec![ability, group],
                maximum: 1,
            },
            Operation::ForEach {
                collection: recipients,
                item: recipient,
                maximum: 1,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
                operations: vec![Operation::ApplyAction {
                    kind: ActionKind::DuplicateDepartedCounters,
                    inputs: vec![donor, recipient],
                    continuation_slot: None,
                    item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                }],
            },
            Operation::Return,
        ],
    }
}

/// Guard a departure trigger using its retained donor before placement and resolution.
#[must_use]
pub fn departed_counter_condition_program() -> Program {
    let donor = Register::new(0, ValueType::Object);
    let has_counters = Register::new(1, ValueType::Bool);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![donor],
        captures: Vec::new(),
        required_capabilities: [Capability::StateQuery].into(),
        operations: vec![
            Operation::Query {
                kind: vizier_rules::QueryKind::DepartedObjectHadCounters,
                inputs: vec![donor],
                out: has_counters,
            },
            Operation::If {
                condition: has_counters,
                then_operations: vec![Operation::Return],
                else_operations: Vec::new(),
            },
            Operation::Fail { code: 1 },
        ],
    }
}

/// Recognize the retained-object input without allocating a program.
#[must_use]
pub fn is_departed_counter_condition(program: &Program) -> bool {
    use vizier_rules::QueryKind;
    let [donor] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::Query {
            kind: QueryKind::DepartedObjectHadCounters,
            inputs,
            out,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Fail { code: 1 },
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == ProgramKind::TriggerCondition
        && program.captures.is_empty()
        && donor.value_type == ValueType::Object
        && out.value_type == ValueType::Bool
        && inputs.as_slice() == [*donor]
        && condition == out
        && then_operations.as_slice() == [Operation::Return]
        && else_operations.is_empty()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn exact_decoder_refuses_changed_transfer_operands() {
        for counter in [
            crate::CounterKind::PlusOnePlusOne,
            crate::CounterKind::Charge,
        ] {
            for count in [0, 1, 3] {
                let program = counter_move_program(counter, count);
                assert_eq!(decode_counter_move(&program), Some((counter, count)));
                for mutation in 0..4 {
                    let mut changed = program.clone();
                    match mutation {
                        0 => changed.parameters.swap(0, 1),
                        1 => changed.required_capabilities.clear(),
                        2 => {
                            let Operation::ApplyAction { inputs, .. } = &mut changed.operations[2]
                            else {
                                panic!("transfer action");
                            };
                            inputs.swap(0, 1);
                        }
                        3 => {
                            let Operation::ConstInt { value, .. } = &mut changed.operations[0]
                            else {
                                panic!("counter kind");
                            };
                            *value = 999;
                        }
                        _ => unreachable!(),
                    }
                    assert!(decode_counter_move(&changed).is_none());
                }
            }
        }
    }
}
