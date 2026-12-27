//! Fact-family identity shared by recording, recipient coverage and recovery.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{HistoryFactKind, HistorySpan};

pub const RULES_HISTORY_FAMILY_COUNT: usize = 17;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RulesHistoryFamily {
    FriendlyTargeted,
    Damage,
    DamagedThisGame,
    Died,
    Drew,
    TappedForAbility,
    TurnEnded,
    PermanentLeft,
    LifeGained,
    Discarded,
    NonlandLeftOrWarped,
    NonlandPermanentEntered,
    PermanentAcquired,
    PlayerTally,
    Moved,
    Happened,
    Paired,
}

impl RulesHistoryFamily {
    pub const ALL: [Self; RULES_HISTORY_FAMILY_COUNT] = [
        Self::Damage,
        Self::DamagedThisGame,
        Self::Died,
        Self::Drew,
        Self::TappedForAbility,
        Self::TurnEnded,
        Self::PermanentLeft,
        Self::LifeGained,
        Self::Discarded,
        Self::NonlandLeftOrWarped,
        Self::NonlandPermanentEntered,
        Self::FriendlyTargeted,
        Self::PermanentAcquired,
        Self::PlayerTally,
        Self::Moved,
        Self::Happened,
        Self::Paired,
    ];

    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::FriendlyTargeted => 11,
            Self::Damage => 0,
            Self::DamagedThisGame => 1,
            Self::Died => 2,
            Self::Drew => 3,
            Self::TappedForAbility => 4,
            Self::TurnEnded => 5,
            Self::PermanentLeft => 6,
            Self::LifeGained => 9,
            Self::Discarded => 7,
            Self::NonlandLeftOrWarped => 8,
            Self::NonlandPermanentEntered => 10,
            Self::PermanentAcquired => 12,
            Self::PlayerTally => 13,
            Self::Moved => 14,
            Self::Happened => 15,
            Self::Paired => 16,
        }
    }

    #[must_use]
    pub const fn span(self) -> HistorySpan {
        match self {
            Self::DamagedThisGame | Self::TurnEnded => HistorySpan::Game,
            Self::FriendlyTargeted
            | Self::Damage
            | Self::Died
            | Self::Drew
            | Self::TappedForAbility
            | Self::LifeGained
            | Self::PermanentLeft
            | Self::Discarded
            | Self::NonlandLeftOrWarped
            | Self::NonlandPermanentEntered
            | Self::PermanentAcquired
            | Self::PlayerTally
            | Self::Moved
            | Self::Happened
            | Self::Paired => HistorySpan::Turn,
        }
    }
}

impl<R> HistoryFactKind<R> {
    #[must_use]
    pub const fn family(&self) -> RulesHistoryFamily {
        match self {
            Self::NonlandPermanentLeft | Self::SpellWarped => {
                RulesHistoryFamily::NonlandLeftOrWarped
            }
            Self::FriendlyTargeted { .. } => RulesHistoryFamily::FriendlyTargeted,
            Self::Damage { .. } => RulesHistoryFamily::Damage,
            Self::DamagedThisGame { .. } => RulesHistoryFamily::DamagedThisGame,
            Self::Died { .. } => RulesHistoryFamily::Died,
            Self::LifeGained { .. } => RulesHistoryFamily::LifeGained,
            Self::PermanentLeft { .. } => RulesHistoryFamily::PermanentLeft,
            Self::Drew { .. } => RulesHistoryFamily::Drew,
            Self::TappedForAbility { .. } => RulesHistoryFamily::TappedForAbility,
            // Facts of the game: the order of its turns and the totals of
            // its players.
            Self::TurnEnded { .. }
            | Self::Tallied {
                tally: super::PlayerTally::Started,
                ..
            } => RulesHistoryFamily::TurnEnded,
            Self::Tallied { tally, .. } if tally.is_game_total() => RulesHistoryFamily::TurnEnded,
            Self::Discarded { .. } => RulesHistoryFamily::Discarded,
            Self::NonlandPermanentEntered { .. } => RulesHistoryFamily::NonlandPermanentEntered,
            Self::PermanentAcquired { .. } => RulesHistoryFamily::PermanentAcquired,
            Self::Tallied { .. } => RulesHistoryFamily::PlayerTally,
            Self::Moved { .. } => RulesHistoryFamily::Moved,
            Self::Happened { .. } => RulesHistoryFamily::Happened,
            Self::Paired { .. } => RulesHistoryFamily::Paired,
        }
    }
}
