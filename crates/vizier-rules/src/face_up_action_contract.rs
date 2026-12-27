//! Shared contract for face-up special actions.
use crate::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind};

pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[super::ValueType::Target],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::RulesAuthority,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}

/// The incoming permanent, the counter kind and the number of counters.
pub(super) const fn counters() -> ActionContract {
    ActionContract {
        inputs: &[
            super::ValueType::Target,
            super::ValueType::Int,
            super::ValueType::Int,
        ],
        required_capabilities: &[crate::Capability::CounterChangeProposal],
        allowed_program_kinds: &[ProgramKind::Replacement],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}

/// The permanent that may be attached as it is turned face up.
pub(super) const fn attach() -> ActionContract {
    ActionContract {
        inputs: &[super::ValueType::Target],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Replacement],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}
