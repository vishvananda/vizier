//! The players of a set each choose objects of theirs for one later
//! instruction (rules 101.4 and 608.2e). The action changes no state.
use std::collections::BTreeMap;

use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, CaptureKind, CaptureSpec,
    ProgramKind, Register, SELECTED_OBJECTS_CAPTURE, ValueType,
};

/// The candidates of the choosing players that no answer named.
pub const UNSELECTED_OBJECTS_CAPTURE: u16 = 65_516;
/// The most descriptions that one choice is matched against.
pub const MAXIMUM_DESCRIPTIONS: usize = 32;

/// Added to the [`ChoosingPlayers`] operand when the whole answer of each
/// player must meet a condition (rule 608.2d). The further operands are then
/// the code of a [`crate::SelectionSetTest`], its number bound and its groups,
/// in place of the descriptions. A player chooses any number of objects that
/// meet it; the minimum, maximum and hands operands are not read.
pub const TESTED_CHOICE: i64 = 8;

/// The players who choose, relative to the player operand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoosingPlayers {
    All,
    Opponents,
    Others,
    /// Each owner of a candidate arranges all of its own candidates, for the
    /// cards that reach a library together (rule 401.4). The minimum, maximum
    /// and hands operands are not read.
    Owners,
    /// The reference player arranges all candidates of every owner, for a text
    /// that names who orders the cards. It reads the operands as `Owners` does.
    Arranger,
    /// The reference player alone, for a loop over one player that the event
    /// names.
    Named,
}

impl ChoosingPlayers {
    #[must_use]
    pub const fn operand(self) -> i64 {
        match self {
            Self::All => 0,
            Self::Opponents => 1,
            Self::Others => 2,
            Self::Owners => 3,
            Self::Arranger => 4,
            Self::Named => 5,
        }
    }

    /// Whether the players put cards in an order and leave none out.
    #[must_use]
    pub const fn arranges(self) -> bool {
        match self {
            Self::Owners | Self::Arranger => true,
            Self::All | Self::Opponents | Self::Others | Self::Named => false,
        }
    }

    #[must_use]
    pub const fn from_operand(value: i64) -> Option<Self> {
        match value {
            0 => Some(Self::All),
            1 => Some(Self::Opponents),
            2 => Some(Self::Others),
            3 => Some(Self::Owners),
            4 => Some(Self::Arranger),
            5 => Some(Self::Named),
            _ => None,
        }
    }
}

/// The further operands are all descriptions, or with [`TESTED_CHOICE`] the
/// code and the number bound of a test and then its groups.
pub(crate) fn agree(inputs: &[Register], constants: &BTreeMap<u16, i64>) -> bool {
    let Some((required, tail)) = inputs.split_at_checked(6) else {
        return false;
    };
    let tested = constants
        .get(&required[1].index)
        .is_some_and(|relation| *relation >= TESTED_CHOICE);
    let sets = |rest: &[Register]| {
        rest.iter()
            .all(|input| input.value_type == ValueType::ObjectSet)
    };
    match tail {
        [code, bound, groups @ ..] if tested => {
            code.value_type == ValueType::Int && bound.value_type == ValueType::Int && sets(groups)
        }
        rest => !tested && sets(rest),
    }
}

/// Operands: the reference player, the [`ChoosingPlayers`] relation, the
/// candidates of all players, the minimum and maximum of each player, and 1
/// when the candidates are cards in the players' hands, or else 0.
///
/// Any number of further sets describe the objects (rule 608.2d). Each player
/// then chooses as many of their candidates as can each stand for a set of its
/// own, and no other number. The maximum is the number of these sets.
pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Player,
            ValueType::Int,
            ValueType::ObjectSet,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
        ],
        required_capabilities: &[Capability::CandidateSelection, Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuationWithCaptures(&[
            CaptureSpec {
                tag: SELECTED_OBJECTS_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::ObjectSet,
            },
            CaptureSpec {
                tag: UNSELECTED_OBJECTS_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::ObjectSet,
            },
        ]),
        base_work: 1,
        per_item_work: 2,
    }
}
