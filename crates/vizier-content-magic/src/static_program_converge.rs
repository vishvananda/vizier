//! Decode the payment-dependent entry replacement through the ordinary counter owner.
use super::{StaticOperation, StaticProgramError};
use vizier_rules::{Operation, Program, ProgramKind, QueryKind, ValueType};

pub(super) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    if program.kind != ProgramKind::Replacement {
        return Ok(None);
    }
    let mut ordinary = program.clone();
    let Some(operation) = ordinary.operations.iter_mut().find(|operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::SpellManaColorsSpent,
                ..
            }
        )
    }) else {
        return Ok(None);
    };
    let Operation::Query { out, inputs, .. } = operation else {
        unreachable!();
    };
    if !inputs.is_empty() || out.value_type != ValueType::Int {
        return Err(StaticProgramError);
    }
    *operation = Operation::ConstInt {
        out: *out,
        value: 1,
    };
    match super::decode_static_operation(&ordinary)? {
        StaticOperation::EntersWithCounters { counter, count: 1 } => {
            Ok(Some(StaticOperation::EntersWithManaColorsCounters {
                counter,
            }))
        }
        _ => Err(StaticProgramError),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vizier_rules::{ActionKind, Capability, Register};

    pub(crate) fn entry_decoder_requires_the_count_query_to_feed_the_counter_amount() {
        let incoming = Register::new(0, ValueType::Target);
        let counter = Register::new(1, ValueType::Int);
        let count = Register::new(2, ValueType::Int);
        let mut program = Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::Replacement,
            parameters: vec![incoming],
            captures: Vec::new(),
            required_capabilities: std::collections::BTreeSet::from([
                Capability::StateQuery,
                Capability::CoreAction(ActionKind::PutEntryCounters),
            ]),
            operations: vec![
                Operation::ConstInt {
                    out: counter,
                    value: crate::CounterKind::PlusOnePlusOne.runtime_tag(),
                },
                Operation::Query {
                    out: count,
                    kind: QueryKind::SpellManaColorsSpent,
                    inputs: Vec::new(),
                },
                Operation::ApplyAction {
                    kind: ActionKind::PutEntryCounters,
                    inputs: vec![incoming, counter, count],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        };
        assert_eq!(
            decode(&program).unwrap(),
            Some(StaticOperation::EntersWithManaColorsCounters {
                counter: crate::CounterKind::PlusOnePlusOne
            })
        );
        let Operation::ApplyAction { inputs, .. } = &mut program.operations[2] else {
            unreachable!();
        };
        inputs[2] = counter;
        assert!(decode(&program).is_err());
        let Operation::Query { inputs, .. } = &mut program.operations[1] else {
            unreachable!();
        };
        inputs.push(incoming);
        assert!(decode(&program).is_err());
    }
}
