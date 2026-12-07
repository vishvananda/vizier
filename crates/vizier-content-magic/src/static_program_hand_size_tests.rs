use crate::{CharacteristicCount, StaticOperation};
use std::collections::BTreeSet;
use vizier_rules::{
    Capability, ContributionKind, Operation, Program, ProgramKind, QueryKind, Register, ValueType,
};

pub(crate) fn decodes_attached_hand_size_power_toughness_program() {
    let source = Register::new(0, ValueType::Object);
    let selector = Register::new(1, ValueType::Int);
    let count = Register::new(2, ValueType::Int);
    let power_factor = Register::new(3, ValueType::Int);
    let toughness_factor = Register::new(4, ValueType::Int);
    let power_amount = Register::new(5, ValueType::Int);
    let toughness_amount = Register::new(6, ValueType::Int);
    let program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::ConstInt {
                out: selector,
                value: CharacteristicCount::SourceControllerHandSize.runtime_tag(),
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectCharacteristicCount,
                inputs: vec![source, selector],
            },
            Operation::ConstInt {
                out: power_factor,
                value: -1,
            },
            Operation::ConstInt {
                out: toughness_factor,
                value: -1,
            },
            Operation::CheckedMultiply {
                out: power_amount,
                left: count,
                right: power_factor,
            },
            Operation::CheckedMultiply {
                out: toughness_amount,
                left: count,
                right: toughness_factor,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ModifyPowerToughness,
                inputs: vec![power_amount, toughness_amount],
            },
            Operation::Return,
        ],
    };

    assert_eq!(
        super::count_scaled::decode(&program),
        Some(StaticOperation::ModifyPowerToughnessByCount {
            subject_count: false,
            count: CharacteristicCount::SourceControllerHandSize,
            power: -1,
            toughness: -1,
        })
    );
}
