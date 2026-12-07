//! Creation of attacking tokens with one delayed sacrifice of the created set.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};
pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Definition,
            ValueType::Player,
            ValueType::Int,
            ValueType::Ability,
            ValueType::ScheduleBoundary,
        ],
        required_capabilities: &[Capability::CreateTokenProposal],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 4,
        per_item_work: 1,
    }
}

/// Ordinary token creation followed by a delayed instruction on exactly that batch.
pub(crate) const fn batch_with_delayed_effect() -> ActionContract {
    ActionContract {
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        ..contract()
    }
}
