//! Nontargeting choices from finite, already evaluated domains.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, CaptureKind, CaptureSpec,
    ProgramKind, ValueType,
};
pub const SELECTED_OBJECTS_CAPTURE: u16 = 65_523;

/// How many cards a private search must find and whether its answer carries order.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LibrarySelectionPolicy {
    pub require_count: bool,
    pub ordered: bool,
}
/// The number of committed sacrifice transitions from a batch.
pub const PERFORMED_SACRIFICES_CAPTURE: u16 = 65_522;
pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::ObjectSet, ValueType::Int],
        required_capabilities: &[Capability::CandidateSelection, Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuationWithCaptures(&[CaptureSpec {
            tag: SELECTED_OBJECTS_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::ObjectSet,
        }]),
        base_work: 1,
        per_item_work: 1,
    }
}

pub(crate) const fn library_search() -> ActionContract {
    ActionContract {
        visibility: ActionVisibility::ControllerPrivate,
        required_capabilities: &[
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
        ],
        ..contract()
    }
}

pub(crate) const fn sacrifice() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::ObjectSet],
        required_capabilities: &[Capability::ZoneMoveProposal],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}

pub(crate) const fn simultaneous_sacrifice() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Player,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
        ],
        required_capabilities: &[
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 4,
    }
}
