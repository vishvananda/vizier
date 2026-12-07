//! Intrinsic Magic entry action, decoded by the entry replacement owner.
use crate::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind, ValueType};

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Replacement],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}
