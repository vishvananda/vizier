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
