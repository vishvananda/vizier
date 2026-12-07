//! CR 701.30: the revealed cards determine the result before placement choices.

use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, CaptureKind, CaptureSpec,
    ProgramKind, ValueType,
};

/// The resolving program's captured result of its most recent clash.
pub const CLASH_WIN_CAPTURE: u16 = 65_530;

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Bool],
        required_capabilities: &[
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RevealProposal,
            Capability::RegionQuery,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuationWithCaptures(&[CaptureSpec {
            tag: CLASH_WIN_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Bool,
        }]),
        base_work: 4,
        per_item_work: 1,
    }
}

/// A missing card cannot win; an actual card beats an empty opponent library.
#[must_use]
pub const fn wins_clash(revealed: Option<i64>, other: Option<i64>) -> bool {
    match (revealed, other) {
        (Some(ours), Some(theirs)) => ours > theirs,
        (Some(_), None) => true,
        (None, Some(_) | None) => false,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn strict_comparison_and_missing_cards_determine_the_winner() {
        for (ours, theirs, wins) in [
            (Some(4), Some(3), true),
            (Some(3), Some(4), false),
            (Some(3), Some(3), false),
            (Some(0), Some(0), false),
            (Some(0), None, true),
            (None, Some(0), false),
            (None, None, false),
        ] {
            assert_eq!(wins_clash(ours, theirs), wins);
        }
    }
}
