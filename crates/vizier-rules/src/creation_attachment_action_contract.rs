//! A typed creation and source-attachment action has no intermediate boundary.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};
pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Definition, ValueType::Player],
        required_capabilities: &[Capability::CreateTokenProposal],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 4,
        per_item_work: 1,
    }
}
