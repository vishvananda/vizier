//! Public per-turn acts of a player that leave no object behind. A fact keeps
//! the act after its card or permanent has gone or changed controller.
#![forbid(clippy::wildcard_enum_match_arm)]

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlayerTally {
    /// The amount is the life lost by one player in one event (119.3).
    LifeLost,
    /// One discarded card, wherever it went (701.9).
    CardDiscarded,
    /// One permanent card put into its owner's graveyard (700.11).
    Descended,
    /// One scry of one or more cards (701.22).
    Scried,
    /// One surveil of one or more cards (701.25).
    Surveilled,
    /// One `LifeLost` of the turn before, which the history keeps as that
    /// turn ends.
    LifeLostLastTurn,
    /// One spell or ability that targeted an opponent, or something of
    /// theirs, as it was announced (700.13).
    CrimeCommitted,
    /// The mana that one player spent to cast one spell (700.14).
    ManaSpentOnSpells,
    /// The amount is the combat damage that one source dealt to the player.
    CombatDamaged,
    /// The amount is the other damage that one source dealt to the player.
    NoncombatDamaged,
    /// The player who took the first turn of the game (rule 103.1). The fact
    /// lasts for the game and is recorded only for a player other than the
    /// lowest-numbered one, who otherwise started.
    Started,
    /// A combat phase that began, recorded for the active player (rule
    /// 506.1).
    CombatPhaseBegun,
    /// An end step that began, recorded for the active player (rule 513.1).
    EndStepBegun,
    /// The amount is the counters that the player put on one creature (rule
    /// 122.6).
    CountersOnCreatures,
    /// The amount is the +1/+1 counters that the player put on one creature.
    PlusCountersOnCreatures,
    /// The amount is the +1/+1 counters that were put on one permanent that
    /// the player controls, whoever put them.
    PlusCountersOnYourPermanents,
    /// The amount is the +1/+1 counters that the player put on one creature
    /// that they control.
    PlusCountersOnYourCreatures,
    /// One loyalty ability that the player activated (rule 606).
    LoyaltyActivated,
    /// One search of the player's own library (rule 701.23).
    LibrarySearched,
    /// Every spell the player has cast in this game (rule 601.2i). The one
    /// fact of the game holds the number so far.
    SpellsCastInGame,
    /// The life the player has gained in this game (rule 119.3). The one
    /// fact of the game holds the total so far.
    LifeGainedInGame,
    /// One explore of a permanent, for its controller (rule 701.44).
    Explored,
    /// One card that the player cycled (rule 702.29).
    Cycled,
    /// One card that the player played from exile (rule 601.1a).
    PlayedFromExile,
    /// The player was dealt combat damage in an earlier turn that ended
    /// after their last turn. A turn that begins records it again, until a
    /// turn of that player ends.
    CombatDamagedSinceTheirTurn,
    /// One noncreature permanent of the player that an opponent's spell or
    /// ability destroyed (rule 701.8).
    NoncreatureDestroyedByOpponent,
    /// One creature spell of the player that an opponent's spell or ability
    /// countered (rule 701.6a).
    CreatureSpellCounteredByOpponent,
    /// The turns that began for the player, without the first turn of the
    /// game (rule 500.1). The one fact of the game holds the number so far.
    TurnsBegunInGame,
    /// One equip ability that the player activated (rule 702.6).
    EquipActivated,
    /// One power-up ability that the player activated (rule 702.193).
    PowerUpActivated,
    /// One creature or planeswalker of the player that one damage event
    /// dealt excess damage (rule 120.10).
    ExcessDamagedPermanent,
    /// The amount is a player that the player declared an attack on this
    /// turn.
    AttackedPlayer,
    /// The players that the player declared an attack on during their last
    /// turn that ended: the amount has one bit for each. The one fact of the
    /// game is replaced as each turn of the player ends.
    AttackedInLastTurn,
    /// One land that the player played from a zone other than their hand
    /// (rule 305.1).
    LandPlayedOutsideHand,
    /// One ability of a card in a graveyard that the player activated.
    GraveyardAbilityActivated,
    /// One exhaust ability that the player activated.
    ExhaustActivated,
    /// One spell or ability whose modes the player chose.
    DilemmaFaced,
    /// A token created by the player this turn (rule 111.2).
    TokenCreated,
    /// One card that the player drew (rule 121.1).
    CardDrawn,
    /// One `CardDrawn` of the turn before, which the history keeps as that
    /// turn ends.
    DrewLastTurn,
    /// One die for which the player's result was 6 (rule 706.2).
    RolledSix,
    /// One event in which the player discarded one or more cards. This and
    /// the next three are kept only for a pack that asks.
    DiscardEvent,
    /// One event in which the player discarded one or more nonland cards.
    NonlandDiscardEvent,
    /// One event that put one or more land cards into the player's
    /// graveyard.
    LandArrivalEvent,
    /// One die that the player rolled.
    DieRolled,
    /// A permanent entered face down under the player's control.
    FaceDownEntry,
    /// The player turned a permanent face up.
    TurnedPermanentFaceUp,
}

impl PlayerTally {
    /// Stable tag shared by the state hashes and the wire.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::LifeLost => 1,
            Self::CardDiscarded => 2,
            Self::Descended => 3,
            Self::Scried => 6,
            Self::Surveilled => 7,
            Self::LifeLostLastTurn => 8,
            Self::CrimeCommitted => 13,
            Self::ManaSpentOnSpells => 9,
            Self::CombatDamaged => 14,
            Self::NoncombatDamaged => 15,
            Self::Started => 57,
            Self::CombatPhaseBegun => 58,
            Self::EndStepBegun => 59,
            Self::CountersOnCreatures => 60,
            Self::PlusCountersOnCreatures => 61,
            Self::PlusCountersOnYourPermanents => 62,
            Self::PlusCountersOnYourCreatures => 63,
            Self::LoyaltyActivated => 64,
            Self::LibrarySearched => 65,
            Self::SpellsCastInGame => 66,
            Self::LifeGainedInGame => 67,
            Self::Explored => 87,
            Self::Cycled => 88,
            Self::PlayedFromExile => 89,
            Self::CombatDamagedSinceTheirTurn => 91,
            Self::NoncreatureDestroyedByOpponent => 130,
            Self::CreatureSpellCounteredByOpponent => 131,
            Self::TurnsBegunInGame => 138,
            Self::EquipActivated => 198,
            Self::PowerUpActivated => 199,
            Self::ExcessDamagedPermanent => 139,
            Self::AttackedPlayer => 140,
            Self::AttackedInLastTurn => 141,
            Self::LandPlayedOutsideHand => 219,
            Self::GraveyardAbilityActivated => 220,
            Self::ExhaustActivated => 221,
            Self::DilemmaFaced => 222,
            Self::TokenCreated => 213,
            Self::CardDrawn => 223,
            Self::DrewLastTurn => 224,
            Self::RolledSix => 244,
            Self::DiscardEvent => 250,
            Self::NonlandDiscardEvent => 251,
            Self::LandArrivalEvent => 252,
            Self::DieRolled => 253,
            Self::FaceDownEntry => 217,
            Self::TurnedPermanentFaceUp => 218,
        }
    }

    /// Whether the fact is a total of the whole game. Such a fact is kept
    /// until the game ends, one for each player and tally.
    #[must_use]
    pub const fn is_game_total(self) -> bool {
        match self {
            Self::SpellsCastInGame
            | Self::LifeGainedInGame
            | Self::TurnsBegunInGame
            | Self::AttackedInLastTurn => true,
            Self::LifeLost
            | Self::CardDiscarded
            | Self::Descended
            | Self::Scried
            | Self::Surveilled
            | Self::LifeLostLastTurn
            | Self::CrimeCommitted
            | Self::ManaSpentOnSpells
            | Self::CombatDamaged
            | Self::NoncombatDamaged
            | Self::Started
            | Self::CombatPhaseBegun
            | Self::EndStepBegun
            | Self::CountersOnCreatures
            | Self::PlusCountersOnCreatures
            | Self::PlusCountersOnYourPermanents
            | Self::PlusCountersOnYourCreatures
            | Self::LoyaltyActivated
            | Self::EquipActivated
            | Self::PowerUpActivated
            | Self::LibrarySearched
            | Self::Explored
            | Self::Cycled
            | Self::PlayedFromExile
            | Self::CombatDamagedSinceTheirTurn
            | Self::NoncreatureDestroyedByOpponent
            | Self::CreatureSpellCounteredByOpponent
            | Self::ExcessDamagedPermanent
            | Self::AttackedPlayer
            | Self::LandPlayedOutsideHand
            | Self::GraveyardAbilityActivated
            | Self::ExhaustActivated
            | Self::DilemmaFaced
            | Self::TokenCreated
            | Self::CardDrawn
            | Self::DrewLastTurn
            | Self::RolledSix
            | Self::DiscardEvent
            | Self::NonlandDiscardEvent
            | Self::LandArrivalEvent
            | Self::DieRolled
            | Self::FaceDownEntry
            | Self::TurnedPermanentFaceUp => false,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u32) -> Option<Self> {
        match tag {
            1 => Some(Self::LifeLost),
            2 => Some(Self::CardDiscarded),
            3 => Some(Self::Descended),
            6 => Some(Self::Scried),
            7 => Some(Self::Surveilled),
            8 => Some(Self::LifeLostLastTurn),
            13 => Some(Self::CrimeCommitted),
            9 => Some(Self::ManaSpentOnSpells),
            14 => Some(Self::CombatDamaged),
            15 => Some(Self::NoncombatDamaged),
            57 => Some(Self::Started),
            58 => Some(Self::CombatPhaseBegun),
            59 => Some(Self::EndStepBegun),
            60 => Some(Self::CountersOnCreatures),
            61 => Some(Self::PlusCountersOnCreatures),
            62 => Some(Self::PlusCountersOnYourPermanents),
            63 => Some(Self::PlusCountersOnYourCreatures),
            64 => Some(Self::LoyaltyActivated),
            65 => Some(Self::LibrarySearched),
            66 => Some(Self::SpellsCastInGame),
            67 => Some(Self::LifeGainedInGame),
            87 => Some(Self::Explored),
            88 => Some(Self::Cycled),
            89 => Some(Self::PlayedFromExile),
            219 => Some(Self::LandPlayedOutsideHand),
            220 => Some(Self::GraveyardAbilityActivated),
            221 => Some(Self::ExhaustActivated),
            222 => Some(Self::DilemmaFaced),
            213 => Some(Self::TokenCreated),
            223 => Some(Self::CardDrawn),
            224 => Some(Self::DrewLastTurn),
            244 => Some(Self::RolledSix),
            250 => Some(Self::DiscardEvent),
            251 => Some(Self::NonlandDiscardEvent),
            252 => Some(Self::LandArrivalEvent),
            253 => Some(Self::DieRolled),
            217 => Some(Self::FaceDownEntry),
            218 => Some(Self::TurnedPermanentFaceUp),
            91 => Some(Self::CombatDamagedSinceTheirTurn),
            130 => Some(Self::NoncreatureDestroyedByOpponent),
            131 => Some(Self::CreatureSpellCounteredByOpponent),
            138 => Some(Self::TurnsBegunInGame),
            198 => Some(Self::EquipActivated),
            199 => Some(Self::PowerUpActivated),
            139 => Some(Self::ExcessDamagedPermanent),
            140 => Some(Self::AttackedPlayer),
            141 => Some(Self::AttackedInLastTurn),
            _ => None,
        }
    }
}
