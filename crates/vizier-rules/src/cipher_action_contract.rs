//! CR 702.99 has two separate decision boundaries: encode, then cast a card copy.

use crate::{ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind};

/// The resolving spell is implicit. Encoding chooses a creature after the
/// preceding instructions have committed; it is not an additional spell target.
pub(super) const fn encode() -> ActionContract {
    ActionContract {
        inputs: &[],
        required_capabilities: &[
            Capability::PlayerDecision,
            Capability::StateQuery,
            Capability::ZoneMoveProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

/// The trigger retains the exact exiled incarnation. Casting its copy is a
/// new cast with new choices, rather than copying a spell already on the stack.
pub(super) const fn cast_copy() -> ActionContract {
    ActionContract {
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        ..encode()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{ActionKind, CONTINUATION_VERSION, IR_VERSION, Operation, Program};
    use std::collections::BTreeSet;

    fn program(action: ActionKind, kind: ProgramKind) -> Program {
        let mut required_capabilities = action
            .contract()
            .required_capabilities
            .iter()
            .copied()
            .collect::<BTreeSet<_>>();
        required_capabilities.insert(Capability::CoreAction(action));
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities,
            operations: vec![
                Operation::ApplyAction {
                    kind: action,
                    inputs: Vec::new(),
                    continuation_slot: Some(0),
                    item_bound: 1,
                },
                Operation::Return,
            ],
        }
    }

    pub(crate) fn encode_and_cast_copy_have_distinct_resolution_contracts() {
        for (action, allowed, rejected, tag) in [
            (
                ActionKind::CipherEncode,
                ProgramKind::Resolution,
                ProgramKind::TriggerResolution,
                214,
            ),
            (
                ActionKind::CipherCastCopy,
                ProgramKind::TriggerResolution,
                ProgramKind::Resolution,
                215,
            ),
        ] {
            assert_eq!(action.tag(), tag);
            assert_eq!(ActionKind::from_tag(tag), Some(action));
            let valid = program(action, allowed);
            assert!(crate::verify(&valid, &crate::NativeRegistry::default()).is_ok());
            assert!(
                crate::verify(
                    &program(action, rejected),
                    &crate::NativeRegistry::default()
                )
                .is_err()
            );
            for capability in action.contract().required_capabilities {
                let mut mutant = valid.clone();
                mutant.required_capabilities.remove(capability);
                assert!(crate::verify(&mutant, &crate::NativeRegistry::default()).is_err());
            }
            let mut mutant = valid;
            if let Operation::ApplyAction {
                continuation_slot, ..
            } = &mut mutant.operations[0]
            {
                *continuation_slot = None;
            }
            assert!(crate::verify(&mutant, &crate::NativeRegistry::default()).is_err());
        }
    }
}
