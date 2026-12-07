//! Public hand reveal followed by a filtered choice and a discard proposal.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Player,
            ValueType::Player,
            ValueType::Int,
            ValueType::Int,
        ],
        required_capabilities: &[
            Capability::CandidateSelection,
            Capability::DiscardProposal,
            Capability::PlayerDecision,
            Capability::RevealProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}

/// Positive type selection for public revealed-hand discard. This is distinct
/// from the legacy action's permanent-type exclusion mask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevealedHandSpellTypes {
    Instant,
    Sorcery,
    InstantOrSorcery,
}
impl RevealedHandSpellTypes {
    #[must_use]
    pub const fn from_operand(value: i64) -> Option<Self> {
        match value {
            1 => Some(Self::Instant),
            2 => Some(Self::Sorcery),
            3 => Some(Self::InstantOrSorcery),
            _ => None,
        }
    }
    #[must_use]
    pub const fn operand(self) -> i64 {
        match self {
            Self::Instant => 1,
            Self::Sorcery => 2,
            Self::InstantOrSorcery => 3,
        }
    }
}

#[cfg(test)]
mod spell_filter_tests {
    use super::RevealedHandSpellTypes;
    #[test]
    fn spell_filter_operands_roundtrip_and_unknown_values_fail_closed() {
        for filter in [
            RevealedHandSpellTypes::Instant,
            RevealedHandSpellTypes::Sorcery,
            RevealedHandSpellTypes::InstantOrSorcery,
        ] {
            assert_eq!(
                RevealedHandSpellTypes::from_operand(filter.operand()),
                Some(filter)
            );
        }
        for value in [i64::MIN, -1, 0, 4, 255, i64::MAX] {
            assert_eq!(RevealedHandSpellTypes::from_operand(value), None);
        }
    }
}

#[cfg(test)]
mod action_tag_tests {
    #[test]
    fn positive_filter_action_tag_roundtrips_and_unknown_refuses() {
        use crate::ActionKind;
        assert_eq!(ActionKind::RevealHandSpellDiscardByChooser.tag(), 293);
        assert_eq!(
            ActionKind::from_tag(293),
            Some(ActionKind::RevealHandSpellDiscardByChooser)
        );
        assert_eq!(ActionKind::from_tag(294), None);
        assert_ne!(
            ActionKind::RevealHandSpellDiscardByChooser.tag(),
            ActionKind::RevealHandDiscardByChooser.tag()
        );
    }
}
