//! One typed cloak procedure; source and choice modes are data operands.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloakProcedure {
    Cards,
    Hand,
    InspectedLibraryTop,
    TargetAndLibrary,
    DisguiseSubset,
    /// Exile the given cards in a face-down pile, shuffle it, then manifest
    /// them (rule 701.40).
    ManifestPile,
}
impl CloakProcedure {
    #[must_use]
    pub const fn tag(self) -> i64 {
        match self {
            Self::Cards => 1,
            Self::Hand => 2,
            Self::InspectedLibraryTop => 3,
            Self::TargetAndLibrary => 4,
            Self::DisguiseSubset => 5,
            Self::ManifestPile => 6,
        }
    }
    #[must_use]
    pub const fn valid_operands(self, amount: u16, bound: u16, tapped: bool) -> bool {
        match self {
            Self::Cards => !tapped && amount > 0 && amount <= 32 && bound == amount,
            Self::Hand => !tapped && amount == 1 && bound == 1,
            Self::InspectedLibraryTop => !tapped && amount > 0 && amount <= bound && bound <= 32,
            Self::TargetAndLibrary => amount < 32 && bound == amount + 1,
            Self::DisguiseSubset | Self::ManifestPile => {
                !tapped && amount == 0 && bound == crate::MAXIMUM_BOUNDED_ITEMS
            }
        }
    }
    #[must_use]
    pub const fn from_tag(tag: i64) -> Option<Self> {
        match tag {
            1 => Some(Self::Cards),
            2 => Some(Self::Hand),
            3 => Some(Self::InspectedLibraryTop),
            4 => Some(Self::TargetAndLibrary),
            5 => Some(Self::DisguiseSubset),
            6 => Some(Self::ManifestPile),
            _ => None,
        }
    }
}
pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::ObjectSet,
            ValueType::Player,
            ValueType::Int,
            ValueType::Int,
            ValueType::Bool,
        ],
        required_capabilities: &[
            Capability::ZoneMoveProposal,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CandidateSelection,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::RulesAuthority,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 2,
    }
}
