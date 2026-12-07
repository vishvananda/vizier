use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, IntegerDivisionRounding, Operation, Program,
    ProgramKind, QueryKind, Register, ValueType,
};

pub(super) fn lose_half_life_rounded_up() -> Program {
    let source = Register::new(0, ValueType::Object);
    let owner = Register::new(1, ValueType::Player);
    let mut operations = vec![Operation::Query {
        out: owner,
        kind: QueryKind::ObjectOwner,
        inputs: vec![source],
    }];
    operations.extend(crate::life_fraction::loss_operations(
        owner,
        2,
        2,
        IntegerDivisionRounding::Ceiling,
    ));
    operations.push(Operation::Return);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::OwnerQuery,
            Capability::StateQuery,
            Capability::LifeChangeProposal,
        ]),
        operations,
    }
}
