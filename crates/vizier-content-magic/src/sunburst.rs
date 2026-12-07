//! CR 702.44: payment colors determine quantity; incoming types determine kind.
use crate::{CounterKind, StaticOperation};
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, QueryKind, Register, ValueType,
};

/// The canonical typed replacement for every instance of sunburst.
#[must_use]
pub fn program() -> Program {
    let incoming = Register::new(0, ValueType::Target);
    // Supplied by Magic's entry hook from copiable types, ignoring type-changing
    // effects (CR 702.44a). The incoming target is the proposed permanent.
    let creature = Register::new(1, ValueType::Bool);
    let count = Register::new(2, ValueType::Int);
    let plus = Register::new(3, ValueType::Int);
    let charge = Register::new(4, ValueType::Int);
    let put = |counter| Operation::ApplyAction {
        kind: ActionKind::PutEntryCounters,
        inputs: vec![incoming, counter, count],
        continuation_slot: None,
        item_bound: 1,
    };
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![incoming, creature],
        captures: Vec::new(),
        required_capabilities: [
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::PutEntryCounters),
        ]
        .into(),
        operations: vec![
            Operation::Query {
                out: count,
                kind: QueryKind::SpellManaColorsSpent,
                inputs: Vec::new(),
            },
            Operation::ConstInt {
                out: plus,
                value: CounterKind::PlusOnePlusOne.runtime_tag(),
            },
            Operation::ConstInt {
                out: charge,
                value: CounterKind::Charge.runtime_tag(),
            },
            Operation::If {
                condition: creature,
                then_operations: vec![put(plus)],
                else_operations: vec![put(charge)],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn decode(candidate: &Program) -> Option<StaticOperation> {
    (candidate == &program()).then_some(StaticOperation::Sunburst)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn decoder_requires_both_counter_kinds_and_actual_payment_query() {
        let original = program();
        assert_eq!(decode(&original), Some(StaticOperation::Sunburst));
        for index in [1, 2] {
            let mut mutant = original.clone();
            let Operation::ConstInt { value, .. } = &mut mutant.operations[index] else {
                panic!("constant");
            };
            *value += 1;
            assert_eq!(decode(&mutant), None);
        }
        let mut mutant = original;
        let Operation::Query { kind, .. } = &mut mutant.operations[0] else {
            panic!("query");
        };
        *kind = QueryKind::PlayerHandSize;
        assert_eq!(decode(&mutant), None);
    }
}
