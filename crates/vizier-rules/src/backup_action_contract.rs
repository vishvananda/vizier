//! Backup emits public counter and continuous-effect events without suspension.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};

pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Object,
            ValueType::Target,
            ValueType::Ability,
            ValueType::Int,
            ValueType::Bool,
        ],
        required_capabilities: &[Capability::CounterChangeProposal],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 3,
        per_item_work: 1,
    }
}
