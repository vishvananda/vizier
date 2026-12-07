//! Contract for removing every counter kind from one object.
use crate::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind, ValueType};

pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target],
        required_capabilities: &[super::Capability::CounterChangeProposal],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ActionKind, Capability, NativeRegistry, Operation, Program, Register};
    use std::collections::BTreeSet;

    #[test]
    fn all_counter_removal_accepts_resolution_but_not_cost_or_replacement() {
        let target = Register::new(0, ValueType::Target);
        let action = ActionKind::RemoveAllCountersFromObject;
        let mut program = Program {
            version: crate::IR_VERSION,
            continuation_version: crate::CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![target],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::TargetValidation,
                Capability::CoreAction(action),
                Capability::CounterChangeProposal,
            ]),
            operations: vec![
                Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                },
                Operation::ApplyAction {
                    kind: action,
                    inputs: vec![target],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        };
        for kind in [ProgramKind::Resolution, ProgramKind::TriggerResolution] {
            program.kind = kind;
            crate::verify(&program, &NativeRegistry::default()).unwrap();
        }
        for kind in [ProgramKind::ActivatedCost, ProgramKind::Replacement] {
            program.kind = kind;
            assert!(crate::verify(&program, &NativeRegistry::default()).is_err());
        }
    }
}
