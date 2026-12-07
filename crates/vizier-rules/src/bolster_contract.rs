//! Public resolution-time choice followed by +1/+1 counters.
use crate::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind, ValueType};
pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Int],
        required_capabilities: &[
            crate::Capability::PlayerDecision,
            crate::Capability::CounterChangeProposal,
            crate::Capability::StateQuery,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}
