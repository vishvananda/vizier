//! Taking a public designation is immediate; resulting abilities queue normally.
use crate::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind, ValueType};

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Int],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{ActionKind, Capability, Operation, Program, Register, RulesetBuilder};

    pub(crate) fn public_designation_taking_requires_its_capability_and_typed_inputs() {
        let player = Register::new(0, ValueType::Player);
        let designation = Register::new(1, ValueType::Int);
        let action = ActionKind::TakeExclusiveDesignation;
        assert_eq!(action.tag(), 218);
        assert_eq!(action.contract().visibility, ActionVisibility::Public);
        assert_eq!(action.contract().suspension, ActionSuspension::Never);
        let mut program = Program {
            version: crate::IR_VERSION,
            continuation_version: crate::CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: vec![player],
            captures: Vec::new(),
            required_capabilities: [Capability::CoreAction(action)].into_iter().collect(),
            operations: vec![
                Operation::ConstInt {
                    out: designation,
                    value: 1,
                },
                Operation::ApplyAction {
                    kind: action,
                    inputs: vec![player, designation],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        };
        let mut builder = RulesetBuilder::default();
        assert!(builder.clone().freeze().unwrap().verify(&program).is_err());
        builder.provide_capability(Capability::CoreAction(action));
        let rules = builder.freeze().unwrap();
        rules.verify(&program).unwrap();
        let Operation::ApplyAction { inputs, .. } = &mut program.operations[1] else {
            panic!("action");
        };
        inputs.swap(0, 1);
        assert!(rules.verify(&program).is_err());
    }
}
