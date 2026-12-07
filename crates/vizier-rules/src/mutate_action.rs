use super::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind, ValueType};
pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Object, ValueType::Target, ValueType::Bool],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 3,
        per_item_work: 1,
    }
}
