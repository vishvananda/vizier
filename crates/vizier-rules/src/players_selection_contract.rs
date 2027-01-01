//! The players of a set each choose objects of theirs for one later
//! instruction (rules 101.4 and 608.2e). The action changes no state.
#![forbid(clippy::wildcard_enum_match_arm)]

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
    /// cards that reach a library or graveyard together (rules 401.4 and
    /// 404.3). The minimum, maximum and hands operands are not read.
    Owners,
    /// The reference player arranges all candidates of every owner, for a text
    /// that names who orders the cards. It reads the operands as `Owners` does.
    Arranger,
    /// The reference player alone, for a loop over one player that the event
    /// names.
    Named,
    /// Each owner chooses which objects go on top of their library. The
    /// remainder go on the bottom. Orders within each end are private.
    OwnerLibraryEdges,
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
            Self::OwnerLibraryEdges => 6,
        }
    }

    /// Whether the players arrange all cards for one or both library ends.
    #[must_use]
    pub const fn arranges(self) -> bool {
        match self {
            Self::Owners | Self::Arranger | Self::OwnerLibraryEdges => true,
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
            6 => Some(Self::OwnerLibraryEdges),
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
    let relation = constants.get(&required[1].index).copied();
    if relation == Some(TESTED_CHOICE + ChoosingPlayers::OwnerLibraryEdges.operand()) {
        return false;
    }
    if relation == Some(ChoosingPlayers::OwnerLibraryEdges.operand()) {
        return tail.is_empty()
            && constants.get(&required[3].index) == Some(&0)
            && constants.get(&required[4].index) == Some(&i64::from(crate::MAXIMUM_BOUNDED_ITEMS))
            && constants.get(&required[5].index) == Some(&0);
    }
    let tested = relation.is_some_and(|value| value >= TESTED_CHOICE);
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

#[cfg(test)]
mod tests {
    use super::{ChoosingPlayers, Register, ValueType};
    use crate::{ActionKind, ObjectSetZoneChangeMode, ProgramAction};
    use std::collections::BTreeMap;

    #[test]
    fn owner_edge_operands_are_bounded_and_typed() {
        let edge = ChoosingPlayers::OwnerLibraryEdges;
        let split = ObjectSetZoneChangeMode::AtBothEndsOfOwnersLibraries;
        assert_eq!(ChoosingPlayers::from_operand(6), Some(edge));
        assert_eq!(ObjectSetZoneChangeMode::from_operand(28), Some(split));
        for unknown in [-1, 7, 255] {
            assert_eq!(ChoosingPlayers::from_operand(unknown), None);
        }
        let graveyards = ObjectSetZoneChangeMode::IntoOwnersGraveyards;
        assert_eq!(ObjectSetZoneChangeMode::from_operand(29), Some(graveyards));
        for unknown in [8, 30, 255] {
            assert_eq!(ObjectSetZoneChangeMode::from_operand(unknown), None);
        }
        let input = [
            Register::new(0, ValueType::Player),
            Register::new(1, ValueType::Int),
            Register::new(2, ValueType::ObjectSet),
            Register::new(3, ValueType::Int),
            Register::new(4, ValueType::Int),
            Register::new(5, ValueType::Int),
        ];
        let mut constants = BTreeMap::from([
            (1, edge.operand()),
            (3, 0),
            (4, i64::from(crate::MAXIMUM_BOUNDED_ITEMS)),
            (5, 0),
        ]);
        let ask = ActionKind::PlayersObjectSelection;
        assert!(ask.operands_agree(&input, &constants));
        constants.insert(5, 1);
        assert!(!ask.operands_agree(&input, &constants));
        let movement = ActionKind::ObjectSetZoneChange;
        let both = [input[2], input[1], Register::new(6, ValueType::ObjectSet)];
        assert!(!movement.operands_agree(&both, &constants));
        constants.insert(1, i64::from(split.tag()));
        assert!(movement.operands_agree(&both, &constants));
        assert!(!movement.operands_agree(&both[..2], &constants));
    }
}
