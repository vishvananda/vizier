use crate::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind};
pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}
