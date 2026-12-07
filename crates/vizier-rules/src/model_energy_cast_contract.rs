//! Public exile followed by an optional casting announcement paid with energy.
use super::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};

pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Player, ValueType::Int],
        required_capabilities: &[
            Capability::CounterChangeProposal,
            Capability::ZoneMoveProposal,
            Capability::PlayerDecision,
            Capability::CandidateSelection,
            Capability::RevealProposal,
        ],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 1,
        per_item_work: 1,
    }
}
