//! A public, non-target copy whose base numeric characteristics are supplied by the game.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};
pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Object,
            ValueType::Definition,
            ValueType::Player,
            ValueType::Int,
            ValueType::Int,
        ],
        required_capabilities: &[Capability::CreateTokenProposal],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 4,
        per_item_work: 1,
    }
}
