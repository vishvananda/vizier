//! A fact about one object that the engine keeps outside its characteristics.

#![forbid(clippy::wildcard_enum_match_arm)]

/// A state that an object can be in, as the shared predicate reads it. Each
/// fact is one read of facts that the engine holds. The tables below name
/// every fact: a new one must state each answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectStateFact {
    /// The card is a commander, in every zone (rule 903.3).
    Commander,
    /// An Aura is attached to it, whoever controls the Aura (rule 303.4b).
    Enchanted,
    /// An Equipment is attached to it (rule 301.5).
    Equipped,
    /// The permanent, spell or card is face down (rule 708). The status is
    /// public and the test reads no hidden value.
    FaceDown,
    /// The attacking creature became blocked in this combat (rule 509.1h).
    Blocked,
    /// The attacking creature became unblocked in this combat (rule 509.1h).
    Unblocked,
    /// A creature whose power is less than its toughness.
    PowerBelowToughness,
    /// A creature whose power equals its toughness.
    PowerEqualsToughness,
    /// A creature whose power is greater than its base power (rule 208.4b).
    PowerAboveBase,
    /// A creature whose power is not its base power.
    PowerDiffersFromBase,
    Suspected,
    Harnessed,
    Suspended,
    Prepared,
    Renowned,
    /// The permanent became monstrous (rule 701.37b).
    Monstrous,
    /// The permanent entered the battlefield in this turn and stayed there.
    EnteredThisTurn,
    /// The permanent was declared as an attacker in this turn (rule 508.1). A
    /// creature put onto the battlefield attacking did not attack (508.4).
    AttackedThisTurn,
    /// This permanent turned face up during this turn (rule 708.8).
    TurnedFaceUpThisTurn,
    /// Damage was dealt to the permanent in this turn, whether or not it is
    /// still marked.
    WasDealtDamageThisTurn,
    /// The permanent dealt damage in this turn.
    DealtDamageThisTurn,
    /// The permanent has dealt damage since it entered the battlefield.
    HasDealtDamage,
    /// The graveyard card was put there, from any zone, in this turn.
    PutIntoGraveyardThisTurn,
    /// The graveyard card was put there from the battlefield in this turn.
    PutIntoGraveyardFromBattlefieldThisTurn,
    /// A mill put the card where it is in this turn (rule 701.17c).
    MilledThisTurn,
    /// The object is a permanent of the battlefield, or was one when it was
    /// last there (rules 110.1 and 608.2h).
    OnBattlefield,
    /// The graveyard card was put there from a library in this turn.
    PutIntoGraveyardFromLibraryThisTurn,
    /// The creature is attacking and no other creature is (rule 506.5).
    AttackingAlone,
    /// The spell was kicked (rule 702.33d). The engine keeps this on the
    /// spell, not on the permanent that it becomes.
    Kicked,
    /// The spell was kicked two or more times.
    KickedTwice,
    /// The card has an Adventure (rule 715.2).
    HasAdventure,
    /// The permanent has been under its controller's control continuously
    /// since this turn began.
    ControlledSinceTurnBegan,
    /// Damage is marked on the permanent (rule 120.6).
    Damaged,
    /// The permanent is saddled, until end of turn (rule 702.171b).
    Saddled,
    /// The spell was cast with its escape cost (rule 702.138). The engine
    /// keeps this on the spell, and a card that was not cast did not escape.
    Escaped,
    /// The creature is the Ring-bearer of its controller (rule 701.54e).
    RingBearer,
    /// The spell or ability targets one object or player, however many times
    /// (rule 707.10d: "targets only").
    OneTarget,
    /// The spell was cast with its warp cost (rule 702.185). The permanent
    /// that it becomes keeps the record.
    Warped,
    /// The spell was bargained (rule 702.166), and so was its permanent.
    Bargained,
    /// The spectacle cost was paid for the spell or the spell that became
    /// this permanent (rule 702.137).
    SpectaclePaid,
    /// The teamwork cost was paid for the spell or the spell that became
    /// this permanent.
    TeamworkPaid,
    /// The card in exile is foretold (rule 702.143).
    Foretold,
    /// The spell, or the spell that became this permanent, was kicked with
    /// the first or only kicker that its card prints (rule 702.33f).
    KickedWithFirst,
    /// The same for the second kicker.
    KickedWithSecond,
    /// An effect or a static ability goads the creature (rule 701.15).
    Goaded,
    /// The surge cost was paid (rule 702.117).
    SurgePaid,
    /// The sneak cost was paid.
    SneakPaid,
    /// The spell was emerged (rule 702.119).
    EmergePaid,
    /// The spell was cast with its madness cost (rule 702.35).
    MadnessPaid,
    /// The prowl cost was paid (rule 702.76).
    ProwlPaid,
    /// The web-slinging cost was paid.
    WebSlingingPaid,
    /// The alternative cost that the card prints as "you may pay ... rather
    /// than pay this spell's mana cost" was paid (rule 118.9).
    AlternativeCostPaid,
    /// The object has no abilities after layer 6 (rules 113.1 and 613.1f).
    NoAbilities,
    /// The land has an ability that could produce colorless mana (rule 106.7).
    LandCouldProduceColorless,
    /// Its owner discarded the graveyard card in this turn, to cycle it or
    /// for another reason (rules 701.9a and 702.29a).
    DiscardedThisTurn,
    /// This object was dealt positive noncombat damage this turn (rule 120).
    WasDealtNoncombatDamageThisTurn,
    /// The object has no name: it lost its name, or it is face down and no
    /// effect gives it one (rule 708.2a).
    Nameless,
}

impl ObjectStateFact {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Commander => 1,
            Self::Enchanted => 2,
            Self::Equipped => 3,
            Self::FaceDown => 4,
            Self::Blocked => 5,
            Self::Unblocked => 6,
            Self::PowerBelowToughness => 7,
            Self::PowerEqualsToughness => 8,
            Self::PowerAboveBase => 53,
            Self::PowerDiffersFromBase => 54,
            Self::Suspected => 9,
            Self::Harnessed => 168,
            Self::Suspended => 10,
            Self::Prepared => 11,
            Self::Renowned => 12,
            Self::Monstrous => 13,
            Self::EnteredThisTurn => 14,
            Self::AttackedThisTurn => 15,
            Self::TurnedFaceUpThisTurn => 166,
            Self::WasDealtDamageThisTurn => 16,
            Self::WasDealtNoncombatDamageThisTurn => 167,
            Self::DealtDamageThisTurn => 17,
            Self::PutIntoGraveyardThisTurn => 18,
            Self::PutIntoGraveyardFromBattlefieldThisTurn => 19,
            Self::PutIntoGraveyardFromLibraryThisTurn => 144,
            Self::AttackingAlone => 20,
            Self::Kicked => 24,
            Self::KickedTwice => 25,
            Self::HasAdventure => 26,
            Self::ControlledSinceTurnBegan => 28,
            Self::Damaged => 29,
            Self::Saddled => 30,
            Self::Escaped => 31,
            Self::RingBearer => 32,
            Self::OneTarget => 33,
            Self::Warped => 34,
            Self::Bargained => 35,
            Self::SpectaclePaid => 36,
            Self::TeamworkPaid => 37,
            Self::Foretold => 38,
            Self::KickedWithFirst => 39,
            Self::KickedWithSecond => 40,
            Self::Goaded => 41,
            Self::SurgePaid => 42,
            Self::SneakPaid => 43,
            Self::EmergePaid => 44,
            Self::MadnessPaid => 45,
            Self::ProwlPaid => 46,
            Self::WebSlingingPaid => 47,
            Self::AlternativeCostPaid => 50,
            Self::HasDealtDamage => 51,
            Self::NoAbilities => 52,
            Self::LandCouldProduceColorless => 165,
            Self::MilledThisTurn => 74,
            Self::OnBattlefield => 75,
            Self::DiscardedThisTurn => 164,
            Self::Nameless => 169,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Commander),
            2 => Some(Self::Enchanted),
            3 => Some(Self::Equipped),
            4 => Some(Self::FaceDown),
            5 => Some(Self::Blocked),
            6 => Some(Self::Unblocked),
            7 => Some(Self::PowerBelowToughness),
            8 => Some(Self::PowerEqualsToughness),
            53 => Some(Self::PowerAboveBase),
            54 => Some(Self::PowerDiffersFromBase),
            9 => Some(Self::Suspected),
            168 => Some(Self::Harnessed),
            10 => Some(Self::Suspended),
            11 => Some(Self::Prepared),
            12 => Some(Self::Renowned),
            13 => Some(Self::Monstrous),
            14 => Some(Self::EnteredThisTurn),
            15 => Some(Self::AttackedThisTurn),
            166 => Some(Self::TurnedFaceUpThisTurn),
            16 => Some(Self::WasDealtDamageThisTurn),
            167 => Some(Self::WasDealtNoncombatDamageThisTurn),
            17 => Some(Self::DealtDamageThisTurn),
            18 => Some(Self::PutIntoGraveyardThisTurn),
            19 => Some(Self::PutIntoGraveyardFromBattlefieldThisTurn),
            144 => Some(Self::PutIntoGraveyardFromLibraryThisTurn),
            20 => Some(Self::AttackingAlone),
            24 => Some(Self::Kicked),
            25 => Some(Self::KickedTwice),
            26 => Some(Self::HasAdventure),
            28 => Some(Self::ControlledSinceTurnBegan),
            29 => Some(Self::Damaged),
            30 => Some(Self::Saddled),
            31 => Some(Self::Escaped),
            32 => Some(Self::RingBearer),
            33 => Some(Self::OneTarget),
            34 => Some(Self::Warped),
            35 => Some(Self::Bargained),
            36 => Some(Self::SpectaclePaid),
            37 => Some(Self::TeamworkPaid),
            38 => Some(Self::Foretold),
            39 => Some(Self::KickedWithFirst),
            40 => Some(Self::KickedWithSecond),
            41 => Some(Self::Goaded),
            42 => Some(Self::SurgePaid),
            43 => Some(Self::SneakPaid),
            44 => Some(Self::EmergePaid),
            45 => Some(Self::MadnessPaid),
            46 => Some(Self::ProwlPaid),
            47 => Some(Self::WebSlingingPaid),
            50 => Some(Self::AlternativeCostPaid),
            51 => Some(Self::HasDealtDamage),
            52 => Some(Self::NoAbilities),
            165 => Some(Self::LandCouldProduceColorless),
            74 => Some(Self::MilledThisTurn),
            164 => Some(Self::DiscardedThisTurn),
            75 => Some(Self::OnBattlefield),
            169 => Some(Self::Nameless),
            _ => None,
        }
    }

    /// Whether layers 1 to 5 settle the fact, so the guard of a static
    /// ability can read it. Power, toughness and abilities are later.
    #[must_use]
    pub const fn settled(self) -> bool {
        match self {
            Self::Commander
            | Self::Enchanted
            | Self::Equipped
            | Self::FaceDown
            | Self::Blocked
            | Self::Unblocked
            | Self::Suspected
            | Self::Harnessed
            | Self::Prepared
            | Self::Renowned
            | Self::Monstrous
            | Self::Saddled
            | Self::RingBearer
            | Self::EnteredThisTurn
            | Self::AttackedThisTurn
            | Self::TurnedFaceUpThisTurn
            | Self::WasDealtDamageThisTurn
            | Self::WasDealtNoncombatDamageThisTurn
            | Self::DealtDamageThisTurn
            | Self::HasDealtDamage
            | Self::PutIntoGraveyardThisTurn
            | Self::PutIntoGraveyardFromBattlefieldThisTurn
            | Self::MilledThisTurn
            | Self::DiscardedThisTurn
            | Self::OnBattlefield
            | Self::PutIntoGraveyardFromLibraryThisTurn
            | Self::AttackingAlone => true,
            Self::PowerBelowToughness
            | Self::PowerEqualsToughness
            | Self::PowerAboveBase
            | Self::PowerDiffersFromBase
            | Self::Suspended
            | Self::Kicked
            | Self::KickedTwice
            | Self::Escaped
            | Self::ControlledSinceTurnBegan
            | Self::Damaged
            | Self::OneTarget
            | Self::Warped
            | Self::Bargained
            | Self::SpectaclePaid
            | Self::TeamworkPaid
            | Self::SurgePaid
            | Self::SneakPaid
            | Self::EmergePaid
            | Self::MadnessPaid
            | Self::ProwlPaid
            | Self::WebSlingingPaid
            | Self::AlternativeCostPaid
            | Self::KickedWithFirst
            | Self::KickedWithSecond
            | Self::Foretold
            | Self::HasAdventure
            | Self::Goaded
            | Self::LandCouldProduceColorless
            | Self::NoAbilities
            | Self::Nameless => false,
        }
    }

    /// Whether last known information holds the fact. A departed object keeps
    /// no combat membership. What was attached to it is read from the relations
    /// of its snapshot.
    #[must_use]
    pub const fn last_known(self) -> bool {
        match self {
            // Kept as a relation of the departed object (rule 701.54a).
            Self::RingBearer
            | Self::Commander
            | Self::Goaded
            | Self::FaceDown
            | Self::PowerBelowToughness
            | Self::PowerEqualsToughness
            | Self::PowerAboveBase
            | Self::PowerDiffersFromBase
            | Self::Suspected
            | Self::Harnessed
            | Self::Prepared
            | Self::Renowned
            | Self::Monstrous
            | Self::Saddled
            | Self::AttackedThisTurn
            | Self::TurnedFaceUpThisTurn
            | Self::WasDealtDamageThisTurn
            | Self::WasDealtNoncombatDamageThisTurn
            | Self::DealtDamageThisTurn
            | Self::HasDealtDamage
            | Self::Kicked
            | Self::KickedTwice
            | Self::Escaped
            | Self::HasAdventure
            | Self::OneTarget
            | Self::Warped
            | Self::Bargained
            | Self::SpectaclePaid
            | Self::TeamworkPaid
            | Self::SurgePaid
            | Self::SneakPaid
            | Self::EmergePaid
            | Self::MadnessPaid
            | Self::ProwlPaid
            | Self::WebSlingingPaid
            | Self::AlternativeCostPaid
            | Self::KickedWithFirst
            | Self::KickedWithSecond
            | Self::Foretold
            | Self::EnteredThisTurn
            | Self::Enchanted
            | Self::Equipped
            | Self::Nameless => true,
            Self::Blocked
            | Self::Unblocked
            | Self::Suspended
            | Self::PutIntoGraveyardThisTurn
            | Self::PutIntoGraveyardFromBattlefieldThisTurn
            | Self::MilledThisTurn
            | Self::DiscardedThisTurn
            | Self::OnBattlefield
            | Self::PutIntoGraveyardFromLibraryThisTurn
            | Self::ControlledSinceTurnBegan
            | Self::Damaged
            | Self::AttackingAlone
            | Self::LandCouldProduceColorless
            | Self::NoAbilities => false,
        }
    }

    /// Whether a spell on the stack can have the fact.
    #[must_use]
    pub const fn on_spell(self) -> bool {
        match self {
            Self::Commander
            | Self::FaceDown
            | Self::Kicked
            | Self::KickedTwice
            | Self::Escaped
            | Self::OneTarget
            | Self::Warped
            | Self::Bargained
            | Self::SpectaclePaid
            | Self::TeamworkPaid
            | Self::SurgePaid
            | Self::SneakPaid
            | Self::EmergePaid
            | Self::MadnessPaid
            | Self::ProwlPaid
            | Self::WebSlingingPaid
            | Self::AlternativeCostPaid
            | Self::KickedWithFirst
            | Self::KickedWithSecond
            | Self::HasAdventure
            | Self::Nameless => true,
            Self::Foretold
            | Self::Enchanted
            | Self::Equipped
            | Self::Blocked
            | Self::Unblocked
            | Self::PowerBelowToughness
            | Self::PowerEqualsToughness
            | Self::PowerAboveBase
            | Self::PowerDiffersFromBase
            | Self::Suspected
            | Self::Harnessed
            | Self::Suspended
            | Self::Prepared
            | Self::Renowned
            | Self::Monstrous
            | Self::EnteredThisTurn
            | Self::AttackedThisTurn
            | Self::TurnedFaceUpThisTurn
            | Self::WasDealtDamageThisTurn
            | Self::WasDealtNoncombatDamageThisTurn
            | Self::DealtDamageThisTurn
            | Self::HasDealtDamage
            | Self::PutIntoGraveyardThisTurn
            | Self::PutIntoGraveyardFromBattlefieldThisTurn
            | Self::MilledThisTurn
            | Self::DiscardedThisTurn
            | Self::OnBattlefield
            | Self::PutIntoGraveyardFromLibraryThisTurn
            | Self::ControlledSinceTurnBegan
            | Self::Damaged
            | Self::Saddled
            | Self::AttackingAlone
            | Self::RingBearer
            | Self::Goaded
            | Self::LandCouldProduceColorless
            | Self::NoAbilities => false,
        }
    }

    /// Whether no move, damage, counter or draw changes the answer.
    #[must_use]
    pub const fn lasting(self) -> bool {
        match self {
            Self::Commander
            | Self::Kicked
            | Self::KickedTwice
            | Self::Escaped
            | Self::Warped
            | Self::Bargained
            | Self::SpectaclePaid
            | Self::TeamworkPaid
            | Self::SurgePaid
            | Self::SneakPaid
            | Self::EmergePaid
            | Self::MadnessPaid
            | Self::ProwlPaid
            | Self::WebSlingingPaid
            | Self::AlternativeCostPaid
            | Self::KickedWithFirst
            | Self::KickedWithSecond
            | Self::HasAdventure => true,
            Self::Foretold
            | Self::Enchanted
            | Self::Equipped
            | Self::FaceDown
            | Self::Blocked
            | Self::Unblocked
            | Self::PowerBelowToughness
            | Self::PowerEqualsToughness
            | Self::PowerAboveBase
            | Self::PowerDiffersFromBase
            | Self::Suspected
            | Self::Harnessed
            | Self::Suspended
            | Self::Prepared
            | Self::Renowned
            | Self::Monstrous
            | Self::EnteredThisTurn
            | Self::AttackedThisTurn
            | Self::TurnedFaceUpThisTurn
            | Self::WasDealtDamageThisTurn
            | Self::WasDealtNoncombatDamageThisTurn
            | Self::DealtDamageThisTurn
            | Self::HasDealtDamage
            | Self::PutIntoGraveyardThisTurn
            | Self::PutIntoGraveyardFromBattlefieldThisTurn
            | Self::MilledThisTurn
            | Self::DiscardedThisTurn
            | Self::OnBattlefield
            | Self::PutIntoGraveyardFromLibraryThisTurn
            | Self::AttackingAlone
            | Self::ControlledSinceTurnBegan
            | Self::Damaged
            | Self::Saddled
            | Self::OneTarget
            | Self::RingBearer
            | Self::Goaded
            | Self::LandCouldProduceColorless
            | Self::NoAbilities
            | Self::Nameless => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ObjectStateFact;

    #[test]
    fn harness_is_a_designation_of_the_permanent() {
        let fact = ObjectStateFact::Harnessed;
        assert_eq!(ObjectStateFact::from_tag(168), Some(fact));
        assert_eq!(fact.tag(), 168);
        assert!(fact.settled() && fact.last_known());
        assert!(!fact.on_spell() && !fact.lasting());
    }

    #[test]
    fn turned_face_up_is_a_turn_fact_of_a_permanent() {
        let fact = ObjectStateFact::TurnedFaceUpThisTurn;
        assert_eq!(ObjectStateFact::from_tag(166), Some(fact));
        assert_eq!(fact.tag(), 166);
        assert!(fact.settled());
        assert!(fact.last_known());
        assert!(!fact.on_spell());
        assert!(!fact.lasting());
    }

    #[test]
    fn noncombat_damage_is_turn_history_of_one_object() {
        let fact = ObjectStateFact::WasDealtNoncombatDamageThisTurn;
        assert_eq!(fact.tag(), 167);
        assert_eq!(ObjectStateFact::from_tag(167), Some(fact));
        assert_eq!(ObjectStateFact::from_tag(255), None);
        assert!(fact.settled());
        assert!(fact.last_known());
        assert!(!fact.on_spell());
        assert!(!fact.lasting());
    }

    #[test]
    fn land_mana_capability_is_a_live_read() {
        let fact = ObjectStateFact::LandCouldProduceColorless;
        assert_eq!(ObjectStateFact::from_tag(fact.tag()), Some(fact));
        assert_eq!(ObjectStateFact::from_tag(255), None);
        assert!(!fact.settled());
        assert!(!fact.last_known());
        assert!(!fact.on_spell());
        assert!(!fact.lasting());
    }
}
