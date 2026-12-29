use super::*;
use std::collections::BTreeSet;
use vizier_rules::{CONTINUATION_VERSION, IR_VERSION, Register, ValueType};

#[test]
fn decode_requires_the_canonical_standing_restriction() {
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![],
        captures: vec![],
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::EmitRestriction {
                kind: RestrictionKind::BlockCapacityPerEquipment,
                inputs: vec![],
            },
            Operation::Return,
        ],
    };
    assert_eq!(
        decode_static_restriction(&program),
        Ok(StaticRestriction::BlockCapacityPerEquipment),
    );

    let operand = Register::new(0, ValueType::Int);
    let mut malformed = program.clone();
    malformed.operations[0] = Operation::EmitRestriction {
        kind: RestrictionKind::BlockCapacityPerEquipment,
        inputs: vec![operand],
    };
    assert!(decode_static_restriction(&malformed).is_err());
    malformed = program.clone();
    malformed.parameters.push(operand);
    assert!(decode_static_restriction(&malformed).is_err());
    malformed = program.clone();
    malformed.operations.insert(
        0,
        Operation::ConstInt {
            out: operand,
            value: 1,
        },
    );
    assert!(decode_static_restriction(&malformed).is_err());
    malformed = program.clone();
    malformed
        .required_capabilities
        .insert(vizier_rules::Capability::ZoneMoveProposal);
    assert!(decode_static_restriction(&malformed).is_err());
    malformed = program.clone();
    malformed.operations.pop();
    assert!(decode_static_restriction(&malformed).is_err());
    malformed = program.clone();
    malformed.operations[0] = Operation::EmitRestriction {
        kind: RestrictionKind::AdditionalBlockCapacity,
        inputs: vec![],
    };
    assert!(decode_static_restriction(&malformed).is_err());
    program.kind = ProgramKind::Resolution;
    assert!(decode_static_restriction(&program).is_err());
}
