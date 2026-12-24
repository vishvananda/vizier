//! A target that is a spell or an ability on the stack, with facts about its
//! kind and about its own targets (rules 112.1, 113.7 and 115.1).
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::CardTypeId;

/// What the targets of the targeted object must be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SoleTarget {
    /// "With a single target": exactly one target, of any kind.
    Any,
    /// "That targets only this creature": every target is the source.
    Source,
    /// "That targets only a player": every target is one player.
    Player,
    /// "That targets only a single creature": every target is one creature.
    Creature,
    /// "That targets only a single permanent or player".
    PermanentOrPlayer,
}

impl SoleTarget {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Any => 1,
            Self::Source => 2,
            Self::Player => 3,
            Self::Creature => 4,
            Self::PermanentOrPlayer => 5,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Any),
            2 => Some(Self::Source),
            3 => Some(Self::Player),
            4 => Some(Self::Creature),
            5 => Some(Self::PermanentOrPlayer),
            _ => None,
        }
    }
}

/// The kinds of stack object that one target admits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StackKinds(u8);

impl StackKinds {
    pub const SPELL: Self = Self(1);
    pub const ACTIVATED: Self = Self(2);
    pub const TRIGGERED: Self = Self(4);
    pub const ALL: Self = Self(7);

    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// At least one of the three kinds, and no other bit.
    #[must_use]
    pub const fn from_bits(bits: u8) -> Option<Self> {
        if bits == 0 || bits > Self::ALL.0 {
            None
        } else {
            Some(Self(bits))
        }
    }

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

/// Who controls the targeted object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StackController {
    /// "You control".
    You,
    /// "You don't control".
    NotYou,
    /// "An opponent controls".
    Opponent,
}

impl StackController {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::You => 1,
            Self::NotYou => 2,
            Self::Opponent => 3,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::You),
            2 => Some(Self::NotYou),
            3 => Some(Self::Opponent),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackObjectTarget {
    pub kinds: StackKinds,
    /// A spell has one of these card types. Empty admits every spell.
    pub spell_types: Vec<CardTypeId>,
    pub sole: Option<SoleTarget>,
    pub controller: Option<StackController>,
    /// The source of an ability has one of these card types. Empty admits
    /// every source. Only a target that is an ability can have this list.
    pub source_types: Vec<CardTypeId>,
    /// A condition of the shared object predicate on the targeted object,
    /// for what the fields above do not state.
    pub matching: Option<crate::SelectionPredicateDefinition>,
}

impl StackObjectTarget {
    /// The canonical form: card types sorted, each list only where the kinds
    /// admit its object.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        let sorted = |types: &[CardTypeId]| {
            types
                .windows(2)
                .all(|pair| pair[0].index() < pair[1].index())
        };
        (self.spell_types.is_empty() || self.kinds.contains(StackKinds::SPELL))
            && (self.source_types.is_empty() || !self.kinds.contains(StackKinds::SPELL))
            && sorted(&self.spell_types)
            && sorted(&self.source_types)
    }
}
