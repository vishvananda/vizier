//! Incubate creates one transforming token with N initial +1/+1 counters.
use super::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};

pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Definition, ValueType::Player, ValueType::Int],
        required_capabilities: &[
            Capability::CreateTokenProposal,
            Capability::CounterChangeProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}
