//! Awaken changes a target land through counters and permanent Magic layers.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Int],
        required_capabilities: &[Capability::CounterChangeProposal],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 4,
        per_item_work: 1,
    }
}
