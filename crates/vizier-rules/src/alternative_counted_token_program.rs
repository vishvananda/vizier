//! Typed proposal shape for an alternate-paid count and matching life gain.
//!
//! The caller must bind `paid` to authenticated announcement provenance and
//! `x` to the chosen variable of the resolving spell, including spell copies.
//! This module does not decide whether an alternative cost was actually paid.

use std::collections::BTreeSet;

use crate::{
    CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation, Program,
    ProgramKind, ProposalKind, Register, ValueType,
};

/// Alternative cost whose paid election binds the program's branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlternativeCountCost {
    Madness,
}

impl AlternativeCountCost {
    const fn operand(self) -> i64 {
        match self {
            Self::Madness => 1,
        }
    }
    const fn from_operand(value: i64) -> Option<Self> {
        match value {
            1 => Some(Self::Madness),
            _ => None,
        }
    }
}

/// Construct a mandatory, targetless ordered token creation and life gain.
/// The ordinary branch uses `fixed`; the paid branch uses the announced X.
#[must_use]
pub fn alternative_counted_tokens_and_life(
    cost: AlternativeCountCost,
    fixed: u16,
    tapped: bool,
) -> Option<Program> {
    if !(1..=MAXIMUM_BOUNDED_ITEMS).contains(&fixed) {
        return None;
    }
    let player = Register::new(0, ValueType::Player);
    let definition = Register::new(1, ValueType::Definition);
    let paid = Register::new(2, ValueType::Bool);
    let x = Register::new(3, ValueType::Int);
    let ordinary = Register::new(4, ValueType::Int);
    let entry_tapped = Register::new(5, ValueType::Bool);
    let cost_kind = Register::new(6, ValueType::Int);
    let branch = |count| {
        vec![
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs: vec![definition, player, count, entry_tapped],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, count],
            },
        ]
    };
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, definition, paid, x],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CreateTokenProposal,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: ordinary,
                value: i64::from(fixed),
            },
            Operation::ConstBool {
                out: entry_tapped,
                value: tapped,
            },
            // Identifies which paid-cost fact binds the Boolean parameter.
            Operation::ConstInt {
                out: cost_kind,
                value: cost.operand(),
            },
            Operation::If {
                condition: paid,
                then_operations: branch(x),
                else_operations: branch(ordinary),
            },
            Operation::Return,
        ],
    })
}

/// Accept only the exact builder shape, including operation order and shared
/// counts. Reused for trustworthy runtime binding and source-blind rendering.
#[must_use]
pub fn decode_alternative_counted_tokens_and_life(
    program: &Program,
) -> Option<(AlternativeCountCost, u16, bool)> {
    let [
        Operation::ConstInt { value, .. },
        Operation::ConstBool { value: tapped, .. },
        Operation::ConstInt {
            value: cost_kind, ..
        },
        ..,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let fixed = u16::try_from(*value).ok()?;
    let cost = AlternativeCountCost::from_operand(*cost_kind)?;
    (alternative_counted_tokens_and_life(cost, fixed, *tapped)?.eq(program))
        .then_some((cost, fixed, *tapped))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_branches_preserve_order_count_and_tapped_state() {
        for tapped in [false, true] {
            let program =
                alternative_counted_tokens_and_life(AlternativeCountCost::Madness, 3, tapped)
                    .unwrap();
            crate::verify(&program, &crate::NativeRegistry::default())
                .expect("well-typed branch and proposals");
            assert_eq!(
                decode_alternative_counted_tokens_and_life(&program),
                Some((AlternativeCountCost::Madness, 3, tapped))
            );
            let mut wrong = program.clone();
            let Operation::If {
                then_operations, ..
            } = &mut wrong.operations[3]
            else {
                panic!("choice")
            };
            then_operations.swap(0, 1);
            assert_eq!(decode_alternative_counted_tokens_and_life(&wrong), None);
            let mut wrong = program.clone();
            let Operation::If {
                else_operations, ..
            } = &mut wrong.operations[3]
            else {
                panic!("choice")
            };
            let Operation::ProposeEvent { inputs, .. } = &mut else_operations[1] else {
                panic!("life")
            };
            inputs[1] = program.parameters[3];
            assert_eq!(decode_alternative_counted_tokens_and_life(&wrong), None);
        }
        assert!(
            alternative_counted_tokens_and_life(AlternativeCountCost::Madness, 0, true).is_none()
        );
    }
}
