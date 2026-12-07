//! A non-targeting pairing chosen by a resolving soulbond ability.
use crate::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind, ValueType};

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::ObjectSet, ValueType::Player],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}
