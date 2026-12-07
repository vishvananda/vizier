use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, ContributionKind, IR_VERSION, IntegerDivisionRounding,
    Operation, Program, ProgramKind, QueryKind, Register, ValueType,
};

use crate::BasicLandType;

pub(super) fn attached_half_count(land_type: BasicLandType) -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let land_type_register = Register::new(2, ValueType::Int);
    let land_count = Register::new(3, ValueType::Int);
    let divisor = Register::new(4, ValueType::Int);
    let power = Register::new(5, ValueType::Int);
    let toughness = Register::new(6, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::ControllerQuery,
            Capability::StateQuery,
        ]),
        operations: vec![
            Operation::Query {
                out: controller,
                kind: QueryKind::Controller,
                inputs: vec![source],
            },
            Operation::ConstInt {
                out: land_type_register,
                value: i64::from(land_type.runtime_bit()),
            },
            Operation::Query {
                out: land_count,
                kind: QueryKind::ControlledBasicLandCount,
                inputs: vec![controller, land_type_register],
            },
            Operation::ConstInt {
                out: divisor,
                value: 2,
            },
            Operation::CheckedDivide {
                out: power,
                dividend: land_count,
                divisor,
                rounding: IntegerDivisionRounding::Floor,
            },
            Operation::CheckedDivide {
                out: toughness,
                dividend: land_count,
                divisor,
                rounding: IntegerDivisionRounding::Ceiling,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ModifyPowerToughness,
                inputs: vec![power, toughness],
            },
            Operation::Return,
        ],
    }
}
