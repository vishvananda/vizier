//! Acquiring the monarch designation on resolution.
use crate::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind, ValueType};

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player],
        required_capabilities: &[crate::Capability::DrawProposal],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}
