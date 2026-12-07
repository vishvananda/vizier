use crate::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};
/// The shared resolution action for a mutating creature spell after its placement choice.
#[must_use]
pub fn mutate_resolution_program() -> Program {
    let parameters = vec![
        Register::new(0, ValueType::Object),
        Register::new(1, ValueType::Target),
        Register::new(2, ValueType::Bool),
    ];
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: parameters.clone(),
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([Capability::CoreAction(
            ActionKind::MergeMutatingSpell,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::MergeMutatingSpell,
                inputs: parameters,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
