//! Copy exceptions are copiable, and the delayed payload locks the created object.
use crate::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind, ValueType};
pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Object,
            ValueType::Definition,
            ValueType::Player,
            ValueType::Int,
            ValueType::Bool,
            ValueType::Ability,
            ValueType::ScheduleBoundary,
        ],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 4,
        per_item_work: 1,
    }
}
