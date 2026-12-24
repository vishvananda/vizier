//! CR 701.56 expressed through typed selection, decisions and counter proposals.
//! Counter mutation remains owned by the shared engine counter procedure.
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, DecisionKind, IR_VERSION, IntegerComparison,
    IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, RegionKind, Register, SelectorKind, ValueType,
};

fn r(index: u16, kind: ValueType) -> Register {
    Register::new(index, kind)
}

/// Each repetition observes the result of the preceding simultaneous batch.
#[must_use]
pub fn program(times: u16, kind: ProgramKind) -> Program {
    let controller = r(0, ValueType::Player);
    let options = r(1, ValueType::DecisionOptionSet);
    let counter = r(2, ValueType::Int);
    let one = r(3, ValueType::Int);
    let mut operations = vec![
        Operation::Select {
            out: options,
            selector: SelectorKind::BooleanOptions,
            inputs: vec![],
            maximum: 2,
        },
        Operation::ConstInt {
            out: counter,
            value: crate::CounterKind::Time.runtime_tag(),
        },
        Operation::ConstInt { out: one, value: 1 },
    ];
    for repetition in 0..times {
        operations.push(Operation::Simultaneous {
            maximum: MAXIMUM_BOUNDED_ITEMS,
            operations: [
                collection(false, repetition.saturating_mul(4)),
                collection(true, repetition.saturating_mul(4).saturating_add(2)),
            ]
            .concat(),
        });
    }
    operations.push(Operation::Return);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![controller],
        captures: vec![],
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CounterChangeProposal,
        ]),
        operations,
    }
}

fn collection(exile: bool, slot: u16) -> Vec<Operation> {
    let controller = r(0, ValueType::Player);
    let region = r(if exile { 15 } else { 4 }, ValueType::Region);
    let objects = r(if exile { 16 } else { 5 }, ValueType::ObjectSet);
    let selected = r(if exile { 17 } else { 6 }, ValueType::ObjectSet);
    let item = r(if exile { 18 } else { 7 }, ValueType::Object);
    let mut body = decisions(item, if exile { 20 } else { 30 }, slot);
    if exile {
        let suspended = r(19, ValueType::Bool);
        body = vec![
            Operation::Query {
                out: suspended,
                kind: QueryKind::ObjectIsSuspended,
                inputs: vec![item],
            },
            Operation::If {
                condition: suspended,
                then_operations: body,
                else_operations: vec![],
            },
        ];
    }
    vec![
        Operation::ResolveRegion {
            out: region,
            kind: if exile {
                RegionKind::Exile
            } else {
                RegionKind::Battlefield
            },
            owner: None,
        },
        Operation::Select {
            out: objects,
            selector: SelectorKind::ObjectsInRegion,
            inputs: vec![region],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: selected,
            selector: if exile {
                SelectorKind::ObjectsInSetOwnedByPlayer
            } else {
                SelectorKind::ObjectsInSetControlledByPlayer
            },
            inputs: vec![objects, controller],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ForEach {
            collection: selected,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: body,
        },
    ]
}

fn decisions(item: Register, base: u16, slot: u16) -> Vec<Operation> {
    let target = r(base, ValueType::Target);
    let count = r(base + 1, ValueType::Int);
    let eligible = r(base + 2, ValueType::Bool);
    let chosen = r(base + 3, ValueType::Bool);
    let add = r(base + 4, ValueType::Bool);
    let amount = r(base + 5, ValueType::Int);
    let controller = r(0, ValueType::Player);
    let options = r(1, ValueType::DecisionOptionSet);
    let counter = r(2, ValueType::Int);
    let one = r(3, ValueType::Int);
    vec![
        Operation::AsTarget {
            out: target,
            input: item,
        },
        Operation::Query {
            out: count,
            kind: QueryKind::ObjectCounterCount,
            inputs: vec![target, counter],
        },
        Operation::CompareInt {
            out: eligible,
            left: count,
            right: one,
            comparison: IntegerComparison::GreaterThanOrEqual,
        },
        Operation::If {
            condition: eligible,
            then_operations: vec![
                Operation::Choose {
                    out: chosen,
                    player: controller,
                    options,
                    kind: DecisionKind::Boolean,
                    continuation_slot: slot,
                    maximum: 1,
                },
                Operation::If {
                    condition: chosen,
                    then_operations: vec![
                        Operation::Choose {
                            out: add,
                            player: controller,
                            options,
                            kind: DecisionKind::Boolean,
                            continuation_slot: slot + 1,
                            maximum: 1,
                        },
                        Operation::If {
                            condition: add,
                            then_operations: vec![
                                Operation::ConstInt {
                                    out: amount,
                                    value: 1,
                                },
                                Operation::ProposeEvent {
                                    kind: ProposalKind::CounterChange,
                                    inputs: vec![target, counter, amount],
                                },
                            ],
                            else_operations: vec![
                                Operation::ConstInt {
                                    out: amount,
                                    value: -1,
                                },
                                Operation::ProposeEvent {
                                    kind: ProposalKind::CounterChange,
                                    inputs: vec![target, counter, amount],
                                },
                            ],
                        },
                    ],
                    else_operations: vec![],
                },
            ],
            else_operations: vec![],
        },
    ]
}

/// The number of operations before the canonical batches. A trigger that
/// observes another player first captures its controller, so the program does
/// not act for that player (rule 701.56a).
#[must_use]
pub fn controller_prefix(program: &Program) -> usize {
    let controller = r(0, ValueType::Player);
    usize::from(
        program.captures.len() == 1
            && crate::trigger_controller_parameter(program) == Some(controller)
            && matches!(
                program.operations.first(),
                Some(Operation::Capture { value, .. }) if *value == controller
            ),
    )
}

/// Validate the canonical batches, optionally followed by a controller draw.
#[must_use]
pub fn repetitions(program: &Program) -> Option<u16> {
    let prefix = controller_prefix(program);
    let times = u16::try_from(
        program
            .operations
            .iter()
            .skip(prefix + 3)
            .take_while(|op| matches!(op, Operation::Simultaneous { .. }))
            .count(),
    )
    .ok()?;
    if times == 0 {
        return None;
    }
    let canonical = self::program(times, program.kind);
    let length = canonical.operations.len() - 1;
    (program.operations.get(prefix..prefix + length)? == &canonical.operations[..length])
        .then_some(times)
}
