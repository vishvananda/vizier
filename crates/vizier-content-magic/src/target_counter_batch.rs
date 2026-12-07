//! A simultaneous fixed counter change for each member of a target set.

use vizier_rules::{IterationAuthority, Operation, ProposalKind, Register};

use crate::CounterKind;

/// Build the operands and simultaneous proposal over an already bound target set.
#[must_use]
pub fn target_counter_batch(
    targets: Register,
    maximum: u16,
    [kind, count, recipient]: [Register; 3],
    counter: CounterKind,
    amount: i64,
) -> [Operation; 3] {
    [
        Operation::ConstInt {
            out: kind,
            value: counter.runtime_tag(),
        },
        Operation::ConstInt {
            out: count,
            value: amount,
        },
        Operation::Simultaneous {
            maximum,
            operations: vec![Operation::ForEach {
                collection: targets,
                item: recipient,
                maximum,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    inputs: vec![recipient, kind, count],
                }],
            }],
        },
    ]
}
