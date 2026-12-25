//! Contracts of conjure: a digital card puts new cards, not tokens, into a
//! zone.

use super::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind, ValueType};

/// Where the new cards go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConjureZone {
    Hand,
    Graveyard,
    LibraryTop,
    /// Onto the battlefield, where each card enters as a permanent.
    Battlefield,
    BattlefieldTapped,
    BattlefieldAttacking,
    BattlefieldTappedAttacking,
}

impl ConjureZone {
    #[must_use]
    pub const fn tag(self) -> i64 {
        match self {
            Self::Hand => 1,
            Self::Graveyard => 2,
            Self::LibraryTop => 3,
            Self::Battlefield => 4,
            Self::BattlefieldTapped => 5,
            Self::BattlefieldAttacking => 6,
            Self::BattlefieldTappedAttacking => 7,
        }
    }

    /// The zone operand of a conjure of named cards: the zone, and which of
    /// the definitions that the ability links the new cards have.
    #[must_use]
    pub fn operand(self, which: u8) -> i64 {
        self.tag() + LINKED_DEFINITION_STEP * i64::from(which)
    }

    #[must_use]
    pub fn from_operand(operand: i64) -> Option<(Self, u8)> {
        let which = u8::try_from(operand.div_euclid(LINKED_DEFINITION_STEP)).ok()?;
        Some((
            Self::from_tag(operand.rem_euclid(LINKED_DEFINITION_STEP))?,
            which,
        ))
    }

    #[must_use]
    pub const fn from_tag(tag: i64) -> Option<Self> {
        match tag {
            1 => Some(Self::Hand),
            2 => Some(Self::Graveyard),
            3 => Some(Self::LibraryTop),
            4 => Some(Self::Battlefield),
            5 => Some(Self::BattlefieldTapped),
            6 => Some(Self::BattlefieldAttacking),
            7 => Some(Self::BattlefieldTappedAttacking),
            _ => None,
        }
    }

    /// Whether the new cards enter the battlefield, and then whether they
    /// enter tapped and whether they enter attacking.
    #[must_use]
    pub const fn entry(self) -> Option<(bool, bool)> {
        match self {
            Self::Hand | Self::Graveyard | Self::LibraryTop => None,
            Self::Battlefield => Some((false, false)),
            Self::BattlefieldTapped => Some((true, false)),
            Self::BattlefieldAttacking => Some((false, true)),
            Self::BattlefieldTappedAttacking => Some((true, true)),
        }
    }
}

const LINKED_DEFINITION_STEP: i64 = 16;

/// The owner of the cards, how many of them and the zone operand. The
/// definition is one that the resolving ability links.
pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Int, ValueType::Int],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}

/// Double team of the ability's source. Its controller conjures a duplicate
/// of it into their hand, and both cards lose double team.
pub(super) const fn double_team() -> ActionContract {
    ActionContract {
        inputs: &[],
        ..contract()
    }
}

/// The player who conjures, the cards to duplicate and the zone.
pub(super) const fn duplicate() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Player,
            ValueType::ObjectSet,
            ValueType::Int,
            ValueType::Int,
        ],
        ..contract()
    }
}
