//! Counted prefix lowering keeps variable bindings and finite simultaneous bounds.
use crate::IntegerOperand;
use vizier_rules::{Operation, RegionKind, Register, ValueType};

pub(crate) fn counted_moves_keep_constant_and_variable_operands_and_caller_regions() {
    let regions = [RegionKind::Hand, RegionKind::Exile];
    for amount in [
        IntegerOperand::Constant(0),
        IntegerOperand::Constant(3),
        IntegerOperand::Parameter,
    ] {
        for twice in [false, true] {
            let program = super::top_region_move::program(amount, twice, true, regions, false);
            assert_eq!(
                program.parameters.len(),
                if amount == IntegerOperand::Parameter {
                    2
                } else {
                    1
                }
            );
            assert!(program.operations.iter().any(|op| matches!(
                op,
                Operation::ResolveRegion {
                    kind: RegionKind::Exile,
                    ..
                }
            )));
            let scalar = if amount == IntegerOperand::Parameter && !twice {
                7
            } else {
                3
            };
            assert!(program.operations.iter().any(|op| matches!(op,
                Operation::Select {inputs, ..} if inputs[1] == Register::new(scalar, ValueType::Int))));
            assert_eq!(
                program
                    .operations
                    .iter()
                    .filter(|op| matches!(op, Operation::CheckedAdd { .. }))
                    .count(),
                usize::from(amount == IntegerOperand::Parameter && twice)
            );
        }
    }
}
