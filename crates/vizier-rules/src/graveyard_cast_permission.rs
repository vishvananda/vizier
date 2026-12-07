//! Static own-turn grant. Source-scoped use and the successful cast are
//! authenticated by the engine, not by the IR's mana-value operand alone.

use std::collections::BTreeSet;

use crate::{
    CONTINUATION_VERSION, IR_VERSION, Operation, Program, ProgramKind, Register, RestrictionKind,
    ValueType,
};

/// Permit one permanent spell with at most this mana value from the
/// controller's own graveyard on each of that controller's turns.
#[must_use]
pub fn program(maximum_mana_value: u16) -> Program {
    let limit = Register::new(0, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstInt {
                out: limit,
                value: i64::from(maximum_mana_value),
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::OwnTurnLimitedGraveyardPermanentCast,
                inputs: vec![limit],
            },
            Operation::Return,
        ],
    }
}

/// Decode the whole shape before issuing a grant for a live source.
#[must_use]
pub fn decode(program: &Program) -> Option<u16> {
    let [Operation::ConstInt { value, .. }, ..] = program.operations.as_slice() else {
        return None;
    };
    let maximum = u16::try_from(*value).ok()?;
    (self::program(maximum) == *program).then_some(maximum)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mana_limit_is_not_a_substitute_for_the_typed_producer() {
        let exact = program(2);
        crate::verify(&exact, &crate::NativeRegistry::default()).unwrap();
        assert_eq!(decode(&exact), Some(2));
        assert_eq!(decode(&program(0)), Some(0));
        let mut wrong = exact;
        wrong.kind = ProgramKind::Resolution;
        assert_eq!(decode(&wrong), None);
        wrong.kind = ProgramKind::ContinuousContribution;
        wrong.operations[0] = Operation::ConstInt {
            out: Register::new(0, ValueType::Int),
            value: -1,
        };
        assert_eq!(decode(&wrong), None);
    }
}
