//! Return a selected group attached to the source's current host.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, Register, SelectorKind, ValueType,
};

#[must_use]
pub fn program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    let group = Register::new(5, ValueType::Int);
    let targets = Register::new(6, ValueType::TargetSet);
    let target = Register::new(8, ValueType::Target);

    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, controller, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CandidateSelection,
            Capability::TargetValidation,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ReanimateTargetOnSourceHost),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: group,
                value: 1,
            },
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargetsInGroup,
                inputs: vec![ability, group],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ForEach {
                collection: targets,
                item: target,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ApplyAction {
                    kind: ActionKind::ReanimateTargetOnSourceHost,
                    inputs: vec![target, source],
                    continuation_slot: None,
                    item_bound: 1,
                }],
            },
            Operation::Return,
        ],
    }
}

/// Source binding for the canonical attached-host return program.
#[must_use]
pub fn source_parameter(candidate: &Program) -> Option<Register> {
    (*candidate == program()).then_some(Register::new(0, ValueType::Object))
}
