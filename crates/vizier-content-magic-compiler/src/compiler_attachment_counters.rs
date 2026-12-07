use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, Register, ValueType,
};

pub(crate) fn lower(kind: crate::AbilityKind) -> Program {
    let attached_creature = Register::new(0, ValueType::Object);
    let definition = Register::new(1, ValueType::Definition);
    let controller = Register::new(2, ValueType::Player);
    let excluded = Register::new(3, ValueType::Object);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: if kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![attached_creature, definition, controller, excluded],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::CreateTokenWithAttachmentCounters),
            Capability::CreateTokenProposal,
            Capability::CounterChangeProposal,
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::CreateTokenWithAttachmentCounters,
                inputs: vec![attached_creature, definition, controller, excluded],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}
