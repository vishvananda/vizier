use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};
pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target],
        required_capabilities: &[Capability::ZoneMoveProposal],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 4,
        per_item_work: 1,
    }
}
