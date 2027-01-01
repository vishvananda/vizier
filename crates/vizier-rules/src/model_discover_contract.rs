//! Discover's public exile, free-cast-or-hand choice, and randomized cleanup.
use super::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};

pub(super) const fn recording() -> ActionContract {
    use super::{CaptureKind, CaptureSpec};
    ActionContract {
        suspension: ActionSuspension::TypedContinuationWithCaptures(&[
            CaptureSpec {
                tag: super::DISCOVERED_CARD_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Bool,
            },
            CaptureSpec {
                tag: super::DISCOVERED_MANA_VALUE_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ]),
        ..contract()
    }
}

pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Int],
        required_capabilities: &[
            Capability::ZoneMoveProposal,
            Capability::PlayerDecision,
            Capability::CandidateSelection,
            Capability::RevealProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 1,
        per_item_work: 1,
    }
}
