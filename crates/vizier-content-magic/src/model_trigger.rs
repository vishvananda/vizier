#[path = "model_trigger_tags.rs"]
mod tags;

use super::{
    AbilityZone, CardTypeId, CostExprId, KeywordAbilityId, ManaColor, ProgramId, SubtypeId,
    TargetPredicate, TargetPredicateInput, TriggerPlayer,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TriggerEventKind {
    /// One completed vote, after the last ballot and before any payoff (CR 701.38).
    FinishVoting,
    DayNightChanged,
    EvidenceCollected,
    /// An explicitly bound trigger created by a resolving ability (CR 603.12).
    Reflexive,
    /// A committed removal changes a positive counter count to zero.
    LastCounterRemoved(super::CounterKind),
    /// One or more counters of this kind are put on a permanent at once, or
    /// it enters with them (rules 122.6 and 603.2c): one trigger for each
    /// permanent.
    CountersPlaced(super::CounterKind),
    /// Each counter of this kind that is put on a permanent, or that it
    /// enters with (rules 122.6 and 603.2c): one trigger for each counter.
    CounterPlaced(super::CounterKind),
    /// A counter of this kind is removed from the source while it is in
    /// exile: one trigger for each counter (rule 603.2c).
    CounterRemoved(super::CounterKind),
    /// One or more counters of this kind are removed: one trigger for each
    /// event (rule 603.2c).
    CountersRemoved(super::CounterKind),
    /// One or more counters of any kinds are put on one permanent at once:
    /// one trigger, whose count is all of them (rule 603.2c).
    AnyCountersPlaced,
    /// One or more counters of any kinds are removed from one permanent at
    /// once.
    AnyCountersRemoved,
    /// The card was revealed using its first-draw miracle permission.
    MiracleRevealed,
    /// One or more doors unlock and the Room becomes fully unlocked (CR 700.11).
    RoomFullyUnlocked,
    /// A particular door of the source Room unlocks (CR 709.5h).
    RoomDoorUnlocked,
    /// The source permanent changes from face down to face up.
    TurnsFaceUp,
    /// A permanent transforms (rules 701.27 and 603.2). A permanent that
    /// enters with its back face up does not transform.
    Transforms,
    /// The source acquires the monstrous designation (CR 701.37).
    BecomesMonstrous,
    ZoneChange,
    SpellCast,
    AbilityActivated,
    Damage,
    StepOrPhase,
    StateTrigger,
    CombatBlock,
    PermanentTapped,
    LandPlayed,
    AttackersDeclared,
    AttackerUnblocked,
    BecomesBlocking,
    BecomesBlocked,
    BecomesUntapped,
    ControllerChanged,
    LifeChange,
    BecomesTarget,
    BecomesPlotted,
    ClassLevel(u32),
    DrawCard,
    /// Permission to exert this source during declaration, and its reflexive trigger.
    EnlistedAsAttacker,
    ExertedAsAttacker,
    /// A creature actually blocks, excluding entry already blocking (CR
    /// 509.3a). The creature that it blocks observes that entry too (509.3d).
    CreatureBlocks,
    SpellCopied,
    /// A committed increase in a player's life total.
    LifeGain,
    /// A lore counter increase crosses this chapter number (CR 714.2b).
    SagaChapter(u32),
    /// The final chapter ability of a permanent triggers (rule 714.2b).
    FinalChapterTriggered,
    /// A dungeon owner moved their marker into this local room (CR 309.4c).
    DungeonRoomEntered(crate::dungeon::DungeonRoomId),
    /// A player performed an action. The event supplies the player, and the
    /// object when the action has one (CR 603.2).
    PlayerAction(PlayerAction),
    /// The source phases in (rule 702.26c).
    PhasesIn,
    /// The source phases out; the observer looks back (rule 603.10b).
    PhasesOut,
    /// A resolving mutating creature spell merges with the permanent (rule
    /// 702.140d).
    Mutates,
    /// One object acts on another one, as both are committed (CR 603.2).
    ObjectAct(ObjectAct),
    /// The card of the source becomes a specialized version.
    Specializes,
    /// A roll to visit visited the source (rule 702.159).
    AttractionVisited,
}

/// The acts of one object on another that a trigger can watch. The first
/// object is the one that the trigger's object filter and subject describe.
/// The observation condition [`TriggerObservationCondition::ActsOn`]
/// describes the second one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectAct {
    /// A creature is tapped to crew a Vehicle (CR 702.122b).
    Crews,
    /// A creature is tapped to saddle a permanent (CR 702.171c).
    Saddles,
    /// An attacking creature enlists a creature (CR 702.154c).
    Enlists,
    /// An object becomes attached to another one (CR 701.3a).
    BecomesAttached,
    /// An object stops being attached to another one (CR 701.3d). The
    /// observer looks back (CR 603.10c).
    BecomesUnattached,
    /// A permanent explores (CR 701.44b). The act has one object, which is
    /// both the first and the second one.
    Explores,
    /// A permanent becomes renowned (CR 702.112b). The act has one object.
    BecomesRenowned,
    /// A permanent connives (CR 701.50b). The act has one object.
    Connives,
    /// A creature fights (CR 701.14a). Each fighter does the act.
    Fights,
    /// A creature evolves (CR 702.100b). The act has one object.
    Evolves,
    /// A permanent becomes saddled (CR 702.171b). The act has one object.
    BecomesSaddled,
    /// A crew ability of a permanent resolves (CR 702.122e). The act has one
    /// object.
    BecomesCrewed,
    /// A resolving training ability puts counters on a creature (CR 702.149c).
    /// The act has one object.
    Trains,
    /// The echo cost of a permanent is paid (CR 702.30a). The act has one
    /// object.
    EchoPaid,
    /// A creature is tapped to pay a teamwork cost (CR 702.194a). The act has
    /// one object.
    TappedForTeamwork,
    /// A permanent explores and reveals a land card (CR 701.44a). The act has
    /// one object.
    ExploresLand,
    /// A permanent explores and reveals a nonland card (CR 701.44a). The act
    /// has one object.
    ExploresNonland,
}

impl ObjectAct {
    pub const ALL: [Self; 17] = [
        Self::Crews,
        Self::Saddles,
        Self::Enlists,
        Self::BecomesAttached,
        Self::BecomesUnattached,
        Self::Explores,
        Self::BecomesRenowned,
        Self::Connives,
        Self::Fights,
        Self::Evolves,
        Self::BecomesSaddled,
        Self::BecomesCrewed,
        Self::Trains,
        Self::EchoPaid,
        Self::TappedForTeamwork,
        Self::ExploresLand,
        Self::ExploresNonland,
    ];

    /// Whether the act has no second object: the one object is both.
    #[must_use]
    pub const fn has_one_object(self) -> bool {
        match self {
            Self::Explores
            | Self::BecomesRenowned
            | Self::Connives
            | Self::Fights
            | Self::Evolves
            | Self::BecomesSaddled
            | Self::BecomesCrewed
            | Self::Trains
            | Self::EchoPaid
            | Self::TappedForTeamwork
            | Self::ExploresLand
            | Self::ExploresNonland => true,
            Self::Crews
            | Self::Saddles
            | Self::Enlists
            | Self::BecomesAttached
            | Self::BecomesUnattached => false,
        }
    }

    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Crews => 1,
            Self::Saddles => 2,
            Self::Enlists => 3,
            Self::BecomesAttached => 4,
            Self::BecomesUnattached => 5,
            Self::Explores => 6,
            Self::BecomesRenowned => 7,
            Self::Connives => 27,
            Self::Fights => 28,
            Self::Evolves => 29,
            Self::BecomesSaddled => 49,
            Self::BecomesCrewed => 69,
            Self::Trains => 70,
            Self::EchoPaid => 71,
            Self::TappedForTeamwork => 72,
            Self::ExploresLand => 73,
            Self::ExploresNonland => 74,
        }
    }

    #[must_use]
    pub fn from_tag(tag: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|act| act.tag() == tag)
    }
}

/// The players whose attacks a grouped declaration watches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AttackGroupDefenders {
    /// Every attacked player.
    Each,
    /// Each attacked opponent of the ability's controller.
    Opponents,
    /// The ability's controller.
    Controller,
    /// The player that the source Aura enchants (rules 303.4b and 508.3b).
    Enchanted,
    /// Each attacked planeswalker of the ability's controller, and no player.
    ControllersPlaneswalkers,
    /// One group for every attacked opponent of the controller together.
    OpponentsTogether,
    /// One group for every attacked planeswalker of the controller together.
    ControllersPlaneswalkersTogether,
    /// One group for the controller and every attacked planeswalker of the
    /// controller together: "attacks you and/or one or more planeswalkers
    /// you control" (rule 603.2c).
    ControllerTogether,
    /// Each attacked player who has less life than the player who attacks,
    /// read once as attackers are declared (rule 603.2).
    PlayersWithLessLife,
    /// The attacked player who has the initiative, read once as attackers
    /// are declared (rules 508.3b and 726).
    Initiative,
}

impl AttackGroupDefenders {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Each => 0,
            Self::Opponents => 1,
            Self::Controller => 2,
            Self::Enchanted => 3,
            Self::ControllersPlaneswalkers => 23,
            Self::OpponentsTogether => 24,
            Self::ControllersPlaneswalkersTogether => 25,
            Self::ControllerTogether => 26,
            Self::PlayersWithLessLife => 27,
            Self::Initiative => 28,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            0 => Some(Self::Each),
            1 => Some(Self::Opponents),
            2 => Some(Self::Controller),
            3 => Some(Self::Enchanted),
            23 => Some(Self::ControllersPlaneswalkers),
            24 => Some(Self::OpponentsTogether),
            25 => Some(Self::ControllersPlaneswalkersTogether),
            26 => Some(Self::ControllerTogether),
            27 => Some(Self::PlayersWithLessLife),
            28 => Some(Self::Initiative),
            _ => None,
        }
    }
}

/// The actions that have one commit point in the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlayerAction {
    /// A player scries one or more cards (CR 701.22).
    Scry,
    /// A player surveils one or more cards (CR 701.25).
    Surveil,
    /// CR 701.34.
    Proliferate,
    /// A player exerts a permanent, which is the event object (CR 701.43).
    Exert,
    /// One spell or ability that a player put on the stack with an opposing
    /// target (CR 700.13).
    CommitCrime,
    /// CR 309.7.
    CompleteDungeon,
    /// One gain of one or more energy counters (CR 122.1).
    GetEnergy,
    /// One token that a player created, which is the event object (CR 111.2).
    CreateToken,
    /// One shuffle of a player's library (CR 701.24).
    ShuffleLibrary,
    /// An effect or a cost of a player's spell or ability tapped an untapped
    /// permanent, which is the event object (CR 701.26a).
    TapPermanent,
    /// A player spends mana to cast a spell, which counts toward what they
    /// expend this turn (CR 700.14).
    Expend,
    /// One die that a player rolled (CR 706).
    RollDie,
    /// The Ring tempted a player (CR 701.54d).
    RingTempts,
    /// A player chose a creature as their Ring-bearer, which is the event
    /// object (CR 701.54a).
    ChooseRingBearer,
    /// A player who was not the monarch becomes the monarch (CR 724.1).
    BecomeMonarch,
    /// A player loses the game or concedes (CR 104.3).
    LoseGame,
    /// One coin flip that its caller won (rule 705.2).
    WinCoinFlip,
    /// One coin flip that its caller lost (rule 705.2).
    LoseCoinFlip,
    /// One search by a player of their own library (CR 701.23).
    SearchLibrary,
    /// A player chose the modes of a spell or ability that they put on the
    /// stack: they faced a dilemma.
    FaceDilemma,
    /// CR 701.62.
    ManifestDread,
    /// One clash of one of its two players (CR 701.30).
    Clash,
    /// A player won a clash (CR 701.30d).
    WinClash,
    /// A Case that the player controls became solved, which is the event
    /// object (CR 719.3).
    SolveCase,
    /// A player paid the cumulative upkeep of a permanent, which is the event
    /// object (CR 702.24).
    PayCumulativeUpkeep,
    /// A player did not pay the cumulative upkeep of a permanent, which is
    /// the event object (CR 702.24).
    DeclineCumulativeUpkeep,
    /// A player put one or more cards on the bottom of their library while
    /// scrying (CR 701.22).
    BottomWhileScrying,
    /// A player rolled a die that shows 20 (CR 706.2).
    RollNatural20,
    /// A player rolled the highest natural result of a die (CR 706.2).
    RollHighestNatural,
    /// A player set a scheme in motion, which is the event object
    /// (CR 701.32).
    SetSchemeInMotion,
    /// A player planeswalked to the plane, which is the event object
    /// (CR 701.31d).
    Planeswalk,
    /// A player planeswalked away from the plane, which is the source
    /// (CR 701.31d).
    PlaneswalkAway,
    /// Chaos ensued for the planar controller (CR 311.7).
    ChaosEnsues,
    /// A player's spell or ability countered a spell (CR 701.6a).
    CounterSpell,
    /// A player gave a promised gift (CR 702.174).
    GiveGift,
    /// A player discovered, with the number of the discover (CR 701.57).
    Discover,
    /// A player played a card by a permission that a resolution gave, which
    /// the delayed ability of that permission observes (rule 603.7).
    UsePlayPermission,
    /// A player rolled the planar die (CR 901.9).
    RollPlanarDie,
    /// A player rolled a blank face of the planar die (CR 901.3a).
    RollPlanarBlank,
    /// The source revealed the first card that its controller drew in a
    /// turn. Only the revealing permanent observes it (CR 607.2).
    RevealFirstDraw,
    /// The player turned a permanent face up, by a special action or by the
    /// instruction of a spell or ability (CR 708). The event object is the
    /// permanent, which another player can control.
    TurnFaceUp,
}

impl PlayerAction {
    /// Whether the act has a number that a trigger can read: the result of a
    /// roll, the cards that a scry or surveil looked at, or the energy gotten.
    #[must_use]
    pub const fn has_amount(self) -> bool {
        match self {
            Self::Scry
            | Self::Surveil
            | Self::GetEnergy
            | Self::RollDie
            | Self::BottomWhileScrying
            | Self::Discover => true,
            Self::Proliferate
            | Self::Exert
            | Self::CommitCrime
            | Self::CompleteDungeon
            | Self::CreateToken
            | Self::ShuffleLibrary
            | Self::TapPermanent
            | Self::Expend
            | Self::RingTempts
            | Self::ChooseRingBearer
            | Self::BecomeMonarch
            | Self::LoseGame
            | Self::WinCoinFlip
            | Self::LoseCoinFlip
            | Self::SearchLibrary
            | Self::FaceDilemma
            | Self::ManifestDread
            | Self::Clash
            | Self::WinClash
            | Self::SolveCase
            | Self::PayCumulativeUpkeep
            | Self::DeclineCumulativeUpkeep
            | Self::RollNatural20
            | Self::RollHighestNatural
            | Self::SetSchemeInMotion
            | Self::Planeswalk
            | Self::PlaneswalkAway
            | Self::ChaosEnsues
            | Self::CounterSpell
            | Self::GiveGift
            | Self::UsePlayPermission
            | Self::RollPlanarDie
            | Self::RollPlanarBlank
            | Self::RevealFirstDraw
            | Self::TurnFaceUp => false,
        }
    }

    /// Whether the card pack keeps a flag for this act. The flags are full, so
    /// an act of a command zone deck has none: the engine reads it from the
    /// move of the card or from the record of the act.
    #[must_use]
    pub const fn has_release_flag(self) -> bool {
        self.tag() < Self::SetSchemeInMotion.tag()
    }

    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Scry => 1,
            Self::Surveil => 2,
            Self::Proliferate => 3,
            Self::Exert => 4,
            Self::CommitCrime => 5,
            Self::CompleteDungeon => 6,
            Self::GetEnergy => 7,
            Self::CreateToken => 8,
            Self::ShuffleLibrary => 9,
            Self::TapPermanent => 10,
            Self::Expend => 11,
            Self::RollDie => 12,
            Self::RingTempts => 13,
            Self::ChooseRingBearer => 14,
            Self::BecomeMonarch => 15,
            Self::LoseGame => 16,
            Self::WinCoinFlip => 17,
            Self::LoseCoinFlip => 18,
            Self::SearchLibrary => 19,
            Self::FaceDilemma => 20,
            Self::ManifestDread => 21,
            Self::Clash => 22,
            Self::WinClash => 23,
            Self::SolveCase => 24,
            Self::PayCumulativeUpkeep => 25,
            Self::DeclineCumulativeUpkeep => 26,
            Self::BottomWhileScrying => 27,
            Self::RollNatural20 => 28,
            Self::RollHighestNatural => 29,
            Self::SetSchemeInMotion => 30,
            Self::Planeswalk => 31,
            Self::PlaneswalkAway => 32,
            Self::ChaosEnsues => 33,
            Self::CounterSpell => 34,
            Self::GiveGift => 54,
            Self::Discover => 55,
            Self::UsePlayPermission => 115,
            Self::RollPlanarDie => 135,
            Self::RollPlanarBlank => 136,
            Self::RevealFirstDraw => 156,
            Self::TurnFaceUp => 157,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Scry),
            2 => Some(Self::Surveil),
            3 => Some(Self::Proliferate),
            4 => Some(Self::Exert),
            5 => Some(Self::CommitCrime),
            6 => Some(Self::CompleteDungeon),
            7 => Some(Self::GetEnergy),
            8 => Some(Self::CreateToken),
            9 => Some(Self::ShuffleLibrary),
            10 => Some(Self::TapPermanent),
            11 => Some(Self::Expend),
            12 => Some(Self::RollDie),
            13 => Some(Self::RingTempts),
            14 => Some(Self::ChooseRingBearer),
            15 => Some(Self::BecomeMonarch),
            16 => Some(Self::LoseGame),
            17 => Some(Self::WinCoinFlip),
            18 => Some(Self::LoseCoinFlip),
            19 => Some(Self::SearchLibrary),
            20 => Some(Self::FaceDilemma),
            21 => Some(Self::ManifestDread),
            22 => Some(Self::Clash),
            23 => Some(Self::WinClash),
            24 => Some(Self::SolveCase),
            25 => Some(Self::PayCumulativeUpkeep),
            26 => Some(Self::DeclineCumulativeUpkeep),
            27 => Some(Self::BottomWhileScrying),
            28 => Some(Self::RollNatural20),
            29 => Some(Self::RollHighestNatural),
            30 => Some(Self::SetSchemeInMotion),
            31 => Some(Self::Planeswalk),
            32 => Some(Self::PlaneswalkAway),
            33 => Some(Self::ChaosEnsues),
            34 => Some(Self::CounterSpell),
            54 => Some(Self::GiveGift),
            55 => Some(Self::Discover),
            115 => Some(Self::UsePlayPermission),
            135 => Some(Self::RollPlanarDie),
            136 => Some(Self::RollPlanarBlank),
            156 => Some(Self::RevealFirstDraw),
            157 => Some(Self::TurnFaceUp),
            _ => None,
        }
    }
}

impl TriggerEventKind {
    /// Events with a per-instance usage checkpoint at observation time.
    #[must_use]
    pub fn supports_once_each_turn(self) -> bool {
        self == Self::SpellCast
            || self.admits_limit_when_queued()
            || matches!(
                self,
                Self::PlayerAction(_)
                    | Self::CountersPlaced(_)
                    | Self::AnyCountersPlaced
                    | Self::CounterPlaced(_)
                    | Self::PermanentTapped
            )
            // Each instance of a zone change records its use. A departure
            // observer spends it from the state before the event, so a source
            // that leaves with the object has the same limit (rule 603.10a).
            || self == Self::ZoneChange
    }

    /// The declaration of attackers, and the declaration of blockers for the
    /// attackers that it leaves unblocked (rules 508.1m and 509.3g). One
    /// observer tests the described attackers of both.
    #[must_use]
    pub const fn names_attackers(self) -> bool {
        matches!(self, Self::AttackersDeclared | Self::AttackerUnblocked)
    }

    /// Events whose observers record no use themselves. Their triggers are
    /// admitted against the limit as they queue, after the intervening
    /// condition removed those that do not trigger (rule 603.4).
    #[must_use]
    pub const fn admits_limit_when_queued(self) -> bool {
        matches!(
            self,
            Self::LifeGain
                | Self::FinalChapterTriggered
                | Self::LifeChange
                | Self::Damage
                | Self::AbilityActivated
                | Self::DrawCard
                | Self::AttackersDeclared
                | Self::StepOrPhase
                | Self::BecomesTarget
                | Self::TurnsFaceUp
        )
    }

    /// Whether the queue admits the triggers of this event and the
    /// `additional` ones against one limit. An observer of casts and
    /// activations leaves its limit to the queue for both.
    #[must_use]
    pub fn queues_limit(self, additional: &[Self]) -> bool {
        self.admits_limit_when_queued()
            || self == Self::SpellCast && additional == [Self::AbilityActivated]
    }

    /// Events whose observers test an event condition that reads only the turn
    /// before they record a use (rule 603.2h).
    #[must_use]
    pub const fn tests_turn_condition_first(self) -> bool {
        matches!(
            self,
            Self::ZoneChange | Self::SpellCast | Self::PlayerAction(_)
        )
    }

    /// Whether one mark of an ability limits this event and the `additional`
    /// ones: one collector, or the queue, admits each of them.
    #[must_use]
    pub fn shares_once_each_turn(self, additional: &[Self]) -> bool {
        let mut all = std::iter::once(&self).chain(additional);
        additional.is_empty()
            || all
                .clone()
                .all(|event| matches!(event, Self::PlayerAction(_)))
            || all.all(|event| event.admits_limit_when_queued())
            || self.queues_limit(additional) && additional == [Self::AbilityActivated]
    }

    /// A permanent leaves the battlefield, for any destination.
    #[must_use]
    pub fn observes_battlefield_departure(self, from: Option<AbilityZone>) -> bool {
        self == Self::ZoneChange && from == Some(AbilityZone::Battlefield)
    }

    #[must_use]
    pub fn observes_battlefield_death(
        self,
        from: Option<AbilityZone>,
        to: Option<AbilityZone>,
    ) -> bool {
        self == Self::ZoneChange
            && from == Some(AbilityZone::Battlefield)
            && to == Some(AbilityZone::Graveyard)
    }

    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::FinishVoting => 73,
            Self::DayNightChanged => 32,
            Self::EvidenceCollected => 27,
            Self::Reflexive => 33,
            Self::LastCounterRemoved(_) => 28,
            Self::CountersPlaced(_) => 41,
            Self::CounterPlaced(_) => 42,
            Self::CounterRemoved(_) => 60,
            Self::AnyCountersPlaced => 63,
            Self::AnyCountersRemoved => 64,
            Self::CountersRemoved(_) => 61,
            Self::MiracleRevealed => 29,
            Self::RoomFullyUnlocked => 30,
            Self::RoomDoorUnlocked => 34,
            Self::TurnsFaceUp => 35,
            Self::Transforms => 38,
            Self::PhasesIn => 39,
            Self::PhasesOut => 40,
            Self::Mutates => 59,
            Self::Specializes => 70,
            Self::AttractionVisited => 71,
            Self::BecomesMonstrous => 36,
            Self::ZoneChange => 1,
            Self::SpellCast => 2,
            Self::AbilityActivated => 3,
            Self::Damage => 4,
            Self::StepOrPhase => 5,
            Self::StateTrigger => 6,
            Self::CombatBlock => 7,
            Self::PermanentTapped => 8,
            Self::LandPlayed => 9,
            Self::AttackersDeclared => 10,
            Self::AttackerUnblocked => 11,
            Self::BecomesBlocking => 12,
            Self::BecomesBlocked => 13,
            Self::BecomesUntapped => 14,
            Self::ControllerChanged => 15,
            Self::LifeChange => 16,
            Self::BecomesTarget => 17,
            Self::BecomesPlotted => 18,
            Self::ClassLevel(_) => 19,
            Self::DrawCard => 20,
            Self::EnlistedAsAttacker => 31,
            Self::ExertedAsAttacker => 21,
            Self::CreatureBlocks => 22,
            Self::SpellCopied => 23,
            Self::LifeGain => 24,
            Self::SagaChapter(_) => 25,
            Self::FinalChapterTriggered => 72,
            Self::DungeonRoomEntered(_) => 26,
            Self::PlayerAction(_) => 37,
            Self::ObjectAct(_) => 62,
        }
    }
    pub fn hash_into(self, hash: &mut vizier_core::CanonicalHasher) {
        hash.tag(self.tag());
        if let Self::LastCounterRemoved(counter)
        | Self::CountersPlaced(counter)
        | Self::CounterPlaced(counter)
        | Self::CounterRemoved(counter)
        | Self::CountersRemoved(counter) = self
        {
            hash.tag(counter.tag());
        }
        if let Self::ClassLevel(level) | Self::SagaChapter(level) = self {
            hash.u32(level);
        }
        if let Self::DungeonRoomEntered(room) = self {
            hash.u32(u32::from(room.0));
        }
        if let Self::PlayerAction(action) = self {
            hash.tag(action.tag());
        }
        if let Self::ObjectAct(act) = self {
            hash.tag(act.tag());
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TriggerActivationCostFilter {
    Any,
    DoesNotTapSource,
    TapsSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TriggerActivationKindFilter {
    Any,
    Mana,
    NonMana,
    /// A loyalty ability (rule 606.1), which is never a mana ability.
    Loyalty,
    /// An exhaust ability (rule 702.177a).
    Exhaust,
    /// A power-up ability (rule 702.193).
    PowerUp,
    /// One or more mana of the observer's recorded color in this production.
    ManaOfChosenColor,
    /// One or more mana of this kind in the production of a tap for mana
    /// (rule 106.12).
    ManaOfKind(crate::ManaKind),
    /// An ability of one of the keywords of an [`activation_keyword`] mask
    /// that is not empty.
    Keyword(u8),
}

impl TriggerActivationKindFilter {
    /// The number that the catalog and both of its hashes store.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Any => 1,
            Self::Mana => 2,
            Self::NonMana => 3,
            Self::Loyalty => 4,
            Self::Exhaust => 5,
            Self::PowerUp => 6,
            Self::ManaOfChosenColor => 7,
            Self::Keyword(mask) => 32 + mask,
            Self::ManaOfKind(kind) => 64 + crate::mana::mana_kind_bit(kind),
        }
    }

    /// The filter of one stored number.
    #[must_use]
    pub fn from_tag(tag: u8) -> Option<Self> {
        Some(match tag {
            1 => Self::Any,
            2 => Self::Mana,
            3 => Self::NonMana,
            4 => Self::Loyalty,
            5 => Self::Exhaust,
            6 => Self::PowerUp,
            7 => Self::ManaOfChosenColor,
            33..=63 => Self::Keyword(tag - 32),
            65..=96 if (tag - 64).is_power_of_two() => {
                let kind = i64::from((tag - 64).trailing_zeros());
                Self::ManaOfKind(crate::mana_kind_from_program_tag(kind)?)
            }
            _ => return None,
        })
    }

    /// A mana tap observes the activation with its tap cost. A mana addition
    /// can also come from an ability without that cost (rules 106.12, 605.1b).
    #[must_use]
    pub const fn observes_production(self, cost: TriggerActivationCostFilter) -> bool {
        matches!(
            (self, cost),
            (
                Self::Mana | Self::ManaOfChosenColor | Self::ManaOfKind(_),
                TriggerActivationCostFilter::TapsSource
            ) | (Self::ManaOfChosenColor, TriggerActivationCostFilter::Any)
        )
    }
}

/// The keywords that an activation trigger can name: boast (rule 702.142),
/// ninjutsu (702.49), outlast (702.107), embalm (702.128) and eternalize
/// (702.129).
pub mod activation_keyword {
    pub const BOAST: u8 = 1;
    pub const NINJUTSU: u8 = 2;
    pub const OUTLAST: u8 = 4;
    pub const EMBALM: u8 = 8;
    pub const ETERNALIZE: u8 = 16;
}

/// Shared step vocabulary for triggers and activation windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TriggerStep {
    Upkeep,
    Draw,
    BeginningOfCombat,
    DeclareBlockers,
    End,
    EndOfCombat,
    FirstMainPhase,
    SecondMainPhase,
    Cleanup,
    /// Every postcombat main phase, including additional ones (rule 505.1a).
    PostcombatMainPhase,
    /// Every main phase, precombat and postcombat (rule 505.1a).
    MainPhase,
}

impl From<vizier_rules::ScheduleStep> for TriggerStep {
    fn from(step: vizier_rules::ScheduleStep) -> Self {
        match step {
            vizier_rules::ScheduleStep::Upkeep => Self::Upkeep,
            vizier_rules::ScheduleStep::EndOfCombat
            | vizier_rules::ScheduleStep::ThisTurnEndOfCombat => Self::EndOfCombat,
            vizier_rules::ScheduleStep::End
            | vizier_rules::ScheduleStep::ThatTurnEnd
            | vizier_rules::ScheduleStep::NextTurnEnd
            | vizier_rules::ScheduleStep::CapturedPlayerNextTurnEnd => Self::End,
            vizier_rules::ScheduleStep::Draw => Self::Draw,
            vizier_rules::ScheduleStep::Cleanup => Self::Cleanup,
            vizier_rules::ScheduleStep::ThisTurnMainPhase => Self::MainPhase,
        }
    }
}

impl TriggerStep {
    #[must_use]
    pub const fn schedule_step(self) -> Option<vizier_rules::ScheduleStep> {
        Some(match self {
            Self::Upkeep => vizier_rules::ScheduleStep::Upkeep,
            Self::EndOfCombat => vizier_rules::ScheduleStep::EndOfCombat,
            Self::End => vizier_rules::ScheduleStep::End,
            Self::Draw => vizier_rules::ScheduleStep::Draw,
            Self::Cleanup => vizier_rules::ScheduleStep::Cleanup,
            Self::BeginningOfCombat
            | Self::DeclareBlockers
            | Self::FirstMainPhase
            | Self::SecondMainPhase
            | Self::PostcombatMainPhase
            | Self::MainPhase => return None,
        })
    }

    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Upkeep => 1,
            Self::Draw => 2,
            Self::End => 3,
            Self::EndOfCombat => 4,
            Self::BeginningOfCombat => 5,
            Self::DeclareBlockers => 6,
            Self::SecondMainPhase => 7,
            Self::Cleanup => 8,
            Self::FirstMainPhase => 9,
            Self::PostcombatMainPhase => 10,
            Self::MainPhase => 11,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Upkeep),
            2 => Some(Self::Draw),
            3 => Some(Self::End),
            4 => Some(Self::EndOfCombat),
            5 => Some(Self::BeginningOfCombat),
            6 => Some(Self::DeclareBlockers),
            7 => Some(Self::SecondMainPhase),
            8 => Some(Self::Cleanup),
            9 => Some(Self::FirstMainPhase),
            10 => Some(Self::PostcombatMainPhase),
            11 => Some(Self::MainPhase),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriggerConditionDefinition {
    SourceHasNoCounter {
        counter: crate::CounterKind,
    },
    SourceWasCast,
    SoulbondAvailable,
    SourceWasEvoked,
    /// The permanent's impending cost was paid and it has a time counter
    /// (CR 702.176a).
    SourceImpending,
    SourceWasWebSlung,
    SourceSpectaclePaid,
    SourceProwlPaid,
    SourceOffspringPaid(super::ManaCostExpr),
    /// Optional casualty sacrifice paid while casting this source spell.
    SourceCasualtyPaid(u16),
    /// Casualty X uses the announced X as its sacrifice power threshold.
    SourceCasualtyVariablePaid,
    NoSpellsCastLastTurn,
    PlayerCastTwoOrMoreSpellsLastTurn,
    SourceGiftPromised,
    SourceWasBargained,
    SourceChosenXAtLeast {
        minimum: u32,
    },
    SourceWasKicked,
    SourceManaSpentAtLeast {
        color: Option<crate::ManaColor>,
        minimum: u32,
    },
    SourceControlledSincePreviousUpkeep,
    NoPermanents {
        card_types: Vec<CardTypeId>,
    },
    AttachedObjectHasKeyword {
        keyword: KeywordAbilityId,
    },
    AttachedObjectIsTapped,
    SourceAttackedOrBlockedThisCombat,
    SourceNotRenowned,
    SourceTributeNotPaid,
    SourceNotSolved,
    /// How the entering object was cast (CR 400.7d).
    CastFact(crate::CastTest),
    /// An intervening "if" as a program, beside an event condition that holds
    /// the ability's condition program. It is tested as the ability would
    /// trigger and again as it resolves (rule 603.4).
    Program(crate::ProgramId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerControllerScope {
    Any,
    SourceController,
    AttachedController,
    OpponentOfSourceController,
    ChosenPlayer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerSubject {
    /// Sources that satisfy the trigger's object filter deal damage to the
    /// recipients of the watch (rule 120.1).
    MatchingDamage(crate::DamageWatch),
    /// Each controlled creature dealing combat damage to a player.
    ControlledCreatureCombatDamage,
    ControlledCreatureTokensCombatDamage,
    /// Each enchanted creature controlled by the ability controller dealing combat damage.
    ControlledEnchantedCreatureCombatDamage,
    /// Each controlled creature of this subtype dealing combat damage to a player.
    /// Catalog tag 33 is provisional until the next versioned artifact wave.
    ControlledCreatureSubtypeCombatDamage(SubtypeId),
    Any,
    /// "One or more ...": one trigger for each simultaneous event that has at
    /// least one member the trigger describes (CR 603.2c). The trigger keeps
    /// no member of the event.
    SimultaneousMatching,
    /// An entering permanent whose committed battlefield state is tapped.
    EnteredTappedPermanent,
    Source,
    /// The source itself, or an object satisfying the filter and controller scope.
    SourceOrMatching,
    SourceCombatDamage,
    /// A token created by this ability's source object. The creator is an
    /// incarnation reference, so a later re-entry does not relink old tokens.
    TokenCreatedBySource,
    AttachedObject,
    /// Damage received by the attached object; capture its identity and amount.
    DamageRecipientAttachedObject,
    /// The bound attachment must also satisfy an explicit observation filter.
    AttachedObjectMatching,
    /// Combat damage dealt by the attached object, per damaged player.
    AttachedObjectCombatDamage,
    /// A creature attached to this source deals combat damage, regardless of
    /// which player controls that creature.
    AttachedCreatureCombatDamage,
    /// A creature attached to this source deals damage to a player.
    AttachedCreatureDamage,
    /// Combat damage to a player, retaining that damaged player for resolution.
    AttachedCombatDamageRecipient,
    /// Damage received by the attachment host, with source-only resolution.
    DamagedAttachedObject,
    /// Damage dealt by an attached creature, retaining the damaged object.
    AttachedDamageRecipientObject,
    DamagedBySourceThisTurn,
    /// A creature damaged this turn by the permanent attached to this ability source.
    DamagedByAttachedSourceThisTurn,
    /// The creature attached to this ability source dealt combat damage to a player.
    EnchantedCreatureCombatDamage,
    DamageRecipientSource,
    DamageRecipientController,
    /// The one creature declared as an attacker; a non-intervening event condition.
    LoneAttacker,
    /// The source declared an attack together with at least two other creatures.
    /// This is an event condition, not an intervening-if condition.
    SourceWithTwoOtherAttackers,
    /// The source and another creature of strictly greater current power attack together.
    /// Evaluated only for the declared batch, never again during resolution.
    SourceWithGreaterPowerAttacker,
    /// The source declared attacking a player tied for greatest life among all players.
    /// Evaluated only at declaration, not again when the trigger resolves.
    SourceAttackingMostLifePlayer,
    /// The source was the only creature declared as an attacker (CR 506.5).
    SourceAttackingAlone,
    /// Each creature declared attacking this controller or a planeswalker they control.
    AttackerAgainstController,
    /// One attack declaration by the source controller against the player attached to the source.
    AttacksAttachedPlayer,
    /// One attack declaration connecting the source controller and its attached player in either direction.
    AttacksAttachedOrSourcePlayer,
    /// One attack declaration by each player attacking the source controller.
    PlayerAttacksSourceController,
    CombatAttacker,
    CombatBlocker,
    /// Observe each pair from the battlefield, including when the source
    /// is neither creature. The object filter describes the opposite member.
    EachBlockedAttacker {
        lesser_power_only: bool,
    },
    /// A creature that enters already blocking did not block (rule 509.3a).
    EachBlockingCreature {
        lesser_power_only: bool,
    },
    /// The creature that this source is attached to, as the attacker of a
    /// block pair: one trigger for each creature that blocks it (rule
    /// 509.3d).
    AttachedAttacker,
    /// Each player that a spell or ability newly chooses as a target and that
    /// the controller scope admits (rule 603.2). It stores that spell or
    /// ability.
    TargetedPlayer,
    /// A step or phase of a player other than the source controller, including a teammate.
    OtherPlayerStep,
}

impl TriggerSubject {
    /// A battlefield observer, as opposed to a combatant or its attachment.
    #[must_use]
    pub const fn observes_block_pairs(self) -> bool {
        matches!(
            self,
            Self::EachBlockedAttacker { .. } | Self::EachBlockingCreature { .. }
        )
    }

    /// Stable catalog and semantic hash tag for an observation subject.
    #[must_use]
    pub const fn runtime_tag(self) -> u8 {
        match self {
            Self::Any => 1,
            Self::AttackerAgainstController => 16,
            Self::AttacksAttachedPlayer => 20,
            Self::AttacksAttachedOrSourcePlayer => 21,
            Self::PlayerAttacksSourceController => 22,
            Self::ControlledCreatureTokensCombatDamage => 15,
            Self::ControlledEnchantedCreatureCombatDamage => 19,
            Self::ControlledCreatureSubtypeCombatDamage(_) => 33,
            Self::ControlledCreatureCombatDamage => 35,
            Self::EnteredTappedPermanent => 11,
            Self::SimultaneousMatching => 40,
            Self::SourceOrMatching => 12,
            Self::LoneAttacker => 13,
            Self::SourceWithTwoOtherAttackers => 14,
            Self::SourceWithGreaterPowerAttacker => 17,
            Self::SourceAttackingMostLifePlayer => 18,
            Self::SourceAttackingAlone => 34,
            Self::Source => 2,
            Self::SourceCombatDamage => 10,
            Self::TokenCreatedBySource => 9,
            Self::AttachedObject => 3,
            Self::AttachedAttacker => 62,
            Self::EachBlockedAttacker {
                lesser_power_only: false,
            } => 63,
            Self::EachBlockingCreature {
                lesser_power_only: false,
            } => 64,
            Self::EachBlockedAttacker {
                lesser_power_only: true,
            } => 65,
            Self::EachBlockingCreature {
                lesser_power_only: true,
            } => 66,
            Self::DamageRecipientAttachedObject => 23,
            Self::AttachedObjectCombatDamage => 24,
            Self::AttachedObjectMatching => 25,
            Self::AttachedCreatureCombatDamage => 26,
            Self::AttachedCreatureDamage => 27,
            Self::AttachedCombatDamageRecipient => 28,
            Self::DamagedAttachedObject => 29,
            Self::AttachedDamageRecipientObject => 30,
            Self::DamagedBySourceThisTurn => 4,
            Self::DamagedByAttachedSourceThisTurn => 31,
            Self::EnchantedCreatureCombatDamage => 32,
            Self::DamageRecipientSource => 5,
            Self::DamageRecipientController => 6,
            Self::CombatAttacker => 7,
            Self::CombatBlocker => 8,
            Self::TargetedPlayer => 42,
            Self::OtherPlayerStep => 67,
            Self::MatchingDamage(watch) => match watch.fixed_tag() {
                Some(tag) => tag,
                None => crate::DamageWatch::CODED_TAG,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneChangeReasonFilter {
    /// A sacrifice performed by the live source's exploit ability.
    ExploitedBySource,
    Any,
    Sacrifice,
    NotSacrifice,
    Discard,
    /// Discard committed as the source cost of a cycling ability.
    Cycling,
    /// Battlefield departure to exile, or a creature dying.
    DiesOrExiled,
    /// A mill moved the card out of a library (rule 701.17).
    Mill,
    /// "A player mills one or more cards": a mill that is one occurrence for
    /// each player who mills (rule 603.2c), not one for the whole event.
    MillByEachPlayer,
    /// The source leaves the battlefield for exile during its controller's
    /// activation of a craft ability (rules 602.2b and 702.167).
    WhileControllerActivatesCraft,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SourceTapCondition {
    Any,
    Tapped,
    Untapped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TriggerCapture {
    /// The number of player counters actually paid by the parent instruction.
    PaidCounterAmount,
    /// Source spell's repeated kicker count, observed before it becomes a permanent.
    TimesKicked,
    /// Whether this observed sacrifice was caused by the source's exploit.
    ExploitedBySource,
    /// The object observed by an ability-activation trigger.
    EnlistedCreature,
    ActivatedObject,
    /// The spell or ability on the stack that an activation or a targeting
    /// event names. It takes the place of the event's object.
    ActivatedStackAbility,
    /// The new incarnation in the destination of a watched zone change.
    ZoneChangeSuccessor,
    /// The source itself, following its first departure before trigger placement.
    /// Later zone changes retire the captured incarnation rather than retarget it.
    SourceZoneChangeSuccessor,
    ActivePlayerUntappedLandsAtTurnStart,
    /// One creature that this source damaged this turn and that died before
    /// the observed step. The runtime appends a mode integer to the capture:
    /// zero performs the return, while one is the bound control-loss cleanup.
    DamagedBySourceThisTurnDied,
    LifeLost,
    /// The positive gain in the committed life-change event.
    LifeGained,
    DefendingPlayer,
    /// The opponent promised this permanent's gift at casting.
    GiftRecipient,
    /// All players' casts before this spell, captured when it is cast.
    PriorSpellsCastThisTurn,
    /// The casts of one kind of spell before the observed spell, captured
    /// when it is cast.
    PriorQualifiedCasts(PriorCasts),
    /// Total actual mana paid for the observed spell, including colorless mana.
    SpellManaSpent,
    /// The number of colors of mana spent to cast the observed spell.
    SpellColorsSpent,
    /// The colored mana spent to cast the observed spell.
    SpellColoredManaSpent,
    /// The casting election for this ability, with its repeatable printed cost.
    ReplicatePayments(crate::ReplicateCost<crate::CostExprId>),
    /// Instance-local optional tap-two casting payment (CR 702.78).
    ConspirePaid,
    /// The hand caster and whether the entering source was cast from hand.
    SourceCastFromHand,
    /// Immutable information about the observed object before its zone change.
    ZoneChangePredecessor,
    /// Squad count retained from the casting spell before its entry.
    SquadPayments(crate::SquadCost<crate::CostExprId>),
    /// The player who declared the attack that caused this trigger.
    AttackingPlayer,
    /// The object damaged by the observed damage event.
    DamageRecipientObject,
    /// The permanent attached to the source when the turn boundary occurs.
    StepAttachedObject,
    /// The player who put the observed permanent onto the battlefield.
    BattlefieldEntryActor,
    /// The player who completed the observed cast.
    SpellCaster,
    /// The player who drew the observed card.
    DrawingPlayer,
    /// The permanent's controller as it entered, before later changes.
    BattlefieldEntryController,
    /// The player whose hand the card left in a discard (CR 701.9).
    DiscardingPlayer,
    /// Controller of the resolving spell or ability that caused a discard.
    DiscardCauseController,
    /// The members of the grouped event that the trigger observed (rule
    /// 603.2c): one object for each, as "those creatures" names them.
    /// A manifest dread group begins with the participating player whose
    /// graveyard received those objects (rule 701.62).
    EventMembers,
    /// The creatures of a block pair as of the event: the other creature, the
    /// attacker and the blocker (rules 509.3a, 603.10a and 608.2h).
    BlockPairMembers,
}

/// Which earlier casts of this turn a trigger counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PriorCasts {
    pub qualifier: SpellCastQualifier,
    /// Only the casts of the controller of the ability.
    pub by_you: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerDefinition {
    pub event: TriggerEventKind,
    pub additional_events: Vec<TriggerEventKind>,
    pub step: Option<TriggerStep>,
    pub source_tap_condition: SourceTapCondition,
    pub activation_cost_filter: TriggerActivationCostFilter,
    pub activation_kind_filter: TriggerActivationKindFilter,
    pub condition_program: Option<ProgramId>,
    pub intervening_condition: Option<TriggerConditionDefinition>,
    pub from_zone: Option<AbilityZone>,
    pub to_zone: Option<AbilityZone>,
    pub zone_change_reason: ZoneChangeReasonFilter,
    pub object_filter: Option<TargetPredicate>,
    pub controller_scope: TriggerControllerScope,
    pub exclude_source: bool,
    pub subject: TriggerSubject,
    pub captures: Vec<TriggerCapture>,
    pub observation_condition: Option<TriggerObservationCondition>,
}

/// Public spell characteristics with a turn-local cast tally.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpellCastQualifier {
    ManaCostContainsX,
    Enchantment,
    Noncreature,
    Instant,
    InstantOrSorcery,
    Multicolored,
}

impl SpellCastQualifier {
    pub const ALL: [Self; 6] = [
        Self::ManaCostContainsX,
        Self::Enchantment,
        Self::Noncreature,
        Self::Instant,
        Self::InstantOrSorcery,
        Self::Multicolored,
    ];

    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::ManaCostContainsX => 1,
            Self::Enchantment => 2,
            Self::Noncreature => 3,
            Self::Instant => 4,
            Self::InstantOrSorcery => 5,
            Self::Multicolored => 6,
        }
    }

    #[must_use]
    pub const fn index(self) -> usize {
        (self.tag() - 1) as usize
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::ManaCostContainsX),
            2 => Some(Self::Enchantment),
            3 => Some(Self::Noncreature),
            4 => Some(Self::Instant),
            5 => Some(Self::InstantOrSorcery),
            6 => Some(Self::Multicolored),
            _ => None,
        }
    }
}

/// The kind of stack object that a targeting cause admits. The numbers are
/// the ones that the catalog stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackCauseKind {
    /// Any spell or ability.
    Any = 0,
    /// A spell alone. The description of the cause is that of the spell.
    Spells = 1,
    /// An ability alone. The description of the cause is that of the source
    /// of the ability.
    Abilities = 2,
}

impl StackCauseKind {
    /// The kind of one stored number.
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            0 => Some(Self::Any),
            1 => Some(Self::Spells),
            2 => Some(Self::Abilities),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriggerObservationCondition {
    /// The dying object is the exact permanent haunted by this exiled card.
    HauntedCreatureDies,
    /// The moving object or the source of an activation originated in
    /// the triggering controller's player-owned zone.
    FromSourceControllersZone,
    /// The observed object moved to the triggering controller's player-owned zone.
    ToSourceControllersZone,
    /// The completed casting announcement originated outside the hand.
    SpellCastOutsideHand,
    /// The completed casting announcement originated in the caster's hand.
    SpellCastFromHand,
    SpellManaValueParity {
        odd: bool,
    },
    SpellManaValueAtMost(u32),
    SpellManaValueAtLeast(u32),
    /// A name of the spell is also a name of a card in its caster's
    /// graveyard when casting finishes (rules 201.2a and 601.2i).
    SpellNameInCasterGraveyard,
    SpellCardProperty(vizier_rules::CardProperty),
    PermanentSet(crate::PermanentSetCondition),
    /// The observed spell is this cast of its caster in the current turn:
    /// `0` is each cast but the first one, in this variant and in the next.
    SpellCastOrdinal(u32),
    QualifiedSpellCastOrdinal {
        qualifier: crate::SpellCastQualifier,
        ordinal: u32,
    },
    /// The observed spell is the ordinal one that all players cast in the
    /// current turn. The qualifier states which spells count.
    TurnSpellOrdinal {
        qualifier: Option<crate::SpellCastQualifier>,
        ordinal: u32,
    },
    /// The observed card is this player's ordinal draw in the current turn.
    DrawOrdinal(u32),
    /// The observed card is not the first one that its player draws in a draw
    /// step of their own (rule 121.2).
    ExceptFirstDrawOfDrawStep,
    /// The mana that a player spent on spells this turn reaches this number
    /// (CR 700.14).
    ManaSpentReaches(u32),
    /// One placement raises the source's counters of the watched kind from
    /// below this number to it or above (CR 122.6 and 603.2).
    CounterTotalReaches(u32),
    /// The loss of life is exactly this amount (rule 119.3). The triggers of
    /// one event that the ability has for several players are one (603.2c).
    LifeLostExactly(u32),
    /// The player who puts the counters stands in this relation to the
    /// ability's controller (rule 122.6).
    CountersBy(TriggerControllerScope),
    /// A player plays a card from exile (rule 601.1a).
    CardPlayedFromExile,
    /// A player plays a card from anywhere other than their hand.
    CardPlayedOutsideHand,
    /// A spell or ability that an opponent of the ability's controller
    /// controls causes the discard.
    CausedByOpponent,
    /// `CausedByOpponent` and `ToSourceControllersZone` for one move.
    CausedByOpponentToOwnZone,
    /// The source of the ability was not declared as an attacker earlier in
    /// the turn: "attacks for the first time each turn" (rule 508.3a).
    FirstAttackThisTurn,
    /// "For the first time each turn": nothing of this kind happened to the
    /// same object earlier in the turn.
    FirstForObjectThisTurn,
    /// A permanent leaves the battlefield for a zone other than a graveyard
    /// (rule 700.4).
    LeavesWithoutDying,
    /// A card is put into a zone from anywhere other than the battlefield.
    OriginNotBattlefield,
    /// The permanent is sacrificed to an exploit ability (rule 702.110b).
    Exploited,
    /// The tap is not the one that declares the creature as an attacker
    /// (rule 508.1f).
    NotDeclaredAsAttacker,
    /// The source becomes a target of a spell or ability its controller controls.
    FriendlyTargetOrdinal(u32),
    /// At observation, at least one announced target is a permanent of these types.
    SpellTargetsPermanentTypes(Vec<CardTypeId>),
    SourceSaddled,
    ControllerControlsCreaturePowerAtLeast(i64),
    /// Historical total sampled at the simultaneous attack declaration.
    DeclaredAttackersTotalPowerAtLeast(i64),
    /// One declaration of attackers in which at least `minimum` creatures
    /// satisfy the trigger's object filter, and the source is one of them
    /// when `with_source` (rules 508.1m and 603.2c).
    DeclaredAttackers {
        minimum: u16,
        with_source: bool,
    },
    /// One declaration of attackers that has the source, or with `host` the
    /// creature that the source is attached to, and at least `others` other
    /// creatures that the object filter describes (rules 508.1m and 603.2c).
    DeclaredAttackersBeside {
        others: u16,
        host: bool,
    },
    /// One declaration of attackers, grouped by what is attacked: one
    /// trigger for each attacked player or planeswalker that at least
    /// `minimum` creatures of the trigger's object filter attack (rules
    /// 508.1m and 603.2c).
    AttackGroup {
        minimum: u16,
        planeswalkers: bool,
        defenders: AttackGroupDefenders,
    },
    /// A state trigger observes this keyword without rechecking at resolution.
    SourceHasKeyword(KeywordAbilityId),
    /// Suppress later observations of this source ability during the current turn.
    OnlyOnceEachTurn,
    /// The observed event is a player playing a card (CR 601.1a): every land
    /// play, or a cast of a spell that is a card.
    CardPlayed,
    /// The permanent that a damage watch saw damaged satisfies this predicate
    /// as the damage is dealt (CR 603.2).
    DamagedPermanent(Box<crate::TargetPredicate>),
    /// At least one recipient took this much from this source in this event.
    RecipientDamageEquals(u32),
    /// The amount from one source equals the matching permanent's toughness
    /// as the damage was dealt, before state-based actions (CR 120, 603.2).
    DamageEqualsToughness(Box<crate::TargetPredicate>),
    /// The spell or ability that chose this permanent as a target is one that
    /// the trigger describes (CR 603.2): a spell alone, its controller against
    /// the observer's, and for a spell its characteristics.
    StackCause {
        kind: StackCauseKind,
        controller: TriggerControllerScope,
        spell: Option<Box<crate::TargetPredicate>>,
    },
    /// The second object of an act of one object on another: the source of
    /// the ability when there is no predicate, else one that satisfies it.
    ActsOn(Option<Box<crate::TargetPredicate>>),
}

impl TriggerObservationCondition {
    /// Whether the observed event is a player playing a card: every land
    /// play, or a cast of a spell that is a card.
    #[must_use]
    pub const fn marks_card_play(&self) -> bool {
        matches!(
            self,
            Self::CardPlayed | Self::CardPlayedFromExile | Self::CardPlayedOutsideHand
        )
    }
}

impl TriggerDefinition {
    /// The single number that a target reads of the source's casting
    /// payment when it enters (rules 400.7d and 603.3d).
    #[must_use]
    pub fn entry_target_payment(&self) -> Option<TriggerCapture> {
        let [measure @ (TriggerCapture::SpellManaSpent | TriggerCapture::SpellColorsSpent)] =
            self.captures.as_slice()
        else {
            return None;
        };
        (self.event == TriggerEventKind::ZoneChange
            && self.subject == TriggerSubject::Source
            && self.to_zone == Some(AbilityZone::Battlefield)
            && self.additional_events.is_empty()
            && self.intervening_condition.is_none()
            && self.condition_program.is_none())
        .then_some(*measure)
    }

    /// A zone check on the activation source, independent of who activated it.
    #[must_use]
    pub fn observes_graveyard_activation(&self) -> bool {
        self.event == TriggerEventKind::AbilityActivated
            && self.additional_events.is_empty()
            && self.subject == TriggerSubject::Any
            && self.from_zone == Some(AbilityZone::Graveyard)
            && self.to_zone.is_none()
            && self.observation_condition
                == Some(TriggerObservationCondition::FromSourceControllersZone)
            && self.object_filter.is_none()
            && !self.exclude_source
            && self.activation_cost_filter == TriggerActivationCostFilter::Any
            && matches!(
                self.activation_kind_filter,
                TriggerActivationKindFilter::Any
                    | TriggerActivationKindFilter::Mana
                    | TriggerActivationKindFilter::NonMana
            )
            && matches!(
                self.controller_scope,
                TriggerControllerScope::Any
                    | TriggerControllerScope::SourceController
                    | TriggerControllerScope::OpponentOfSourceController
            )
            && self.captures.is_empty()
    }

    /// A cause is known for a discard of this card by an opponent's
    /// resolving spell or ability. A discard cost has no such controller.
    #[must_use]
    pub fn captures_discard_cause(&self) -> bool {
        self.captures == [TriggerCapture::DiscardCauseController]
            && self.event == TriggerEventKind::ZoneChange
            && self.subject == TriggerSubject::Source
            && self.controller_scope == TriggerControllerScope::SourceController
            && self.from_zone == Some(AbilityZone::Hand)
            && self.to_zone.is_none()
            && self.zone_change_reason == ZoneChangeReasonFilter::Discard
            && self.observation_condition == Some(TriggerObservationCondition::CausedByOpponent)
            && self.additional_events.is_empty()
            && self.step.is_none()
            && self.condition_program.is_none()
            && self.intervening_condition.is_none()
            && self.object_filter.is_none()
            && !self.exclude_source
    }

    /// One unqualified discard supplies one player, independent of the
    /// card's ultimate destination or the source's controller.
    #[must_use]
    pub fn captures_discarding_player(&self) -> bool {
        self.captures == [TriggerCapture::DiscardingPlayer]
            && self.event == TriggerEventKind::ZoneChange
            && self.subject == TriggerSubject::Any
            && self.from_zone == Some(AbilityZone::Hand)
            && self.to_zone.is_none()
            && self.zone_change_reason == ZoneChangeReasonFilter::Discard
            && matches!(
                self.controller_scope,
                TriggerControllerScope::Any
                    | TriggerControllerScope::SourceController
                    | TriggerControllerScope::OpponentOfSourceController
            )
            && self.additional_events.is_empty()
            && self.step.is_none()
            && self.condition_program.is_none()
            && self.intervening_condition.is_none()
            && self.observation_condition.is_none()
            && self.object_filter.is_none()
            && !self.exclude_source
    }

    #[must_use]
    pub fn observes(&self, event: TriggerEventKind) -> bool {
        self.event == event || self.additional_events.binary_search(&event).is_ok()
    }

    /// Whether the trigger event is counters that are put on a permanent or
    /// removed from one.
    #[must_use]
    pub const fn watches_counters(&self) -> bool {
        matches!(
            self.event,
            TriggerEventKind::CountersPlaced(_)
                | TriggerEventKind::AnyCountersPlaced
                | TriggerEventKind::CounterPlaced(_)
                | TriggerEventKind::CountersRemoved(_)
                | TriggerEventKind::AnyCountersRemoved
                | TriggerEventKind::CounterRemoved(_)
        )
    }

    /// The filter of a trigger whose subject is each permanent that the
    /// filter describes, not a fixed role such as the source. Only the
    /// events named here have a collector that tests the filter.
    #[must_use]
    pub fn described_subject(
        &self,
    ) -> Option<(&vizier_rules::ObjectPredicate, &[TargetPredicateInput])> {
        // The permanents that one change taps are one group (rule 603.2c).
        let grouped = self.subject == TriggerSubject::SimultaneousMatching
            && self.event == TriggerEventKind::PermanentTapped;
        let collected = grouped
            || (self.subject == TriggerSubject::Any
                && (self.watches_counters()
                    || [
                        TriggerEventKind::AttackersDeclared,
                        TriggerEventKind::AttackerUnblocked,
                        TriggerEventKind::BecomesBlocking,
                        TriggerEventKind::BecomesBlocked,
                        TriggerEventKind::PermanentTapped,
                        TriggerEventKind::BecomesUntapped,
                        TriggerEventKind::TurnsFaceUp,
                        TriggerEventKind::Transforms,
                        TriggerEventKind::Mutates,
                        TriggerEventKind::BecomesTarget,
                    ]
                    .contains(&self.event)))
            || (self.subject == TriggerSubject::LoneAttacker
                && self.event == TriggerEventKind::AttackersDeclared);
        let Some(TargetPredicate::ObjectMatching {
            domain: crate::TargetObjectDomain::Permanent,
            predicate,
            inputs,
        }) = &self.object_filter
        else {
            return None;
        };
        (collected
            && self.additional_events.is_empty()
            && self.controller_scope == TriggerControllerScope::Any
            && !self.exclude_source
            && (self.observation_condition.is_none()
                // The observer of the tap tests this one (rule 508.1f).
                || self.event == TriggerEventKind::PermanentTapped
                    && self.observation_condition
                        == Some(TriggerObservationCondition::NotDeclaredAsAttacker)
                || (self.watches_counters()
                    || matches!(
                        self.event,
                        TriggerEventKind::BecomesTarget | TriggerEventKind::PermanentTapped
                    ))
                    && self.observation_condition
                        == Some(TriggerObservationCondition::FirstForObjectThisTurn)
                // The targeting observer tests the cause first.
                || self.event == TriggerEventKind::BecomesTarget
                    && matches!(
                        self.observation_condition,
                        Some(TriggerObservationCondition::StackCause { .. })
                    )
                || self.watches_counters()
                    && matches!(
                        self.observation_condition,
                        Some(
                            TriggerObservationCondition::OnlyOnceEachTurn
                                | TriggerObservationCondition::CountersBy(_)
                        )
                    )))
        .then_some((predicate, inputs.as_slice()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolutionPaymentOutcome {
    Paid,
    Declined,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolutionPaymentDefinition {
    pub cost: ResolutionPaymentCost,
    pub payer: TriggerPlayer,
    pub effect_on: ResolutionPaymentOutcome,
    pub preparation_program: Option<ProgramId>,
    pub alternate_program: Option<ProgramId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolutionPaymentRepetition {
    Once,
    ForEachLifeLost,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolutionPaymentCost {
    /// Optionally pay exactly this many player counters.
    FixedPlayerCounters {
        counter: crate::CounterKind,
        amount: u16,
    },
    /// Optionally pay at least this many player counters; create the bound reflexive trigger.
    PlayerCounters {
        counter: crate::CounterKind,
        minimum: u16,
        reflexive_ordinal: u32,
    },
    /// Exile a chosen subset of the payer's graveyard with at least this mana value.
    CollectEvidence {
        /// Also exile the captured zone-change successor as a separate cost.
        /// It cannot contribute to the chosen cards' mana value.
        exile_event_card: bool,
        minimum_mana_value: u16,
        reflexive_ordinal: Option<u32>,
    },
    Fixed(CostExprId),
    FixedReflexive {
        cost: CostExprId,
        reflexive_ordinal: u32,
    },
    AnyAmount,
    /// The controller chooses how much life to pay, from 0 to their life
    /// total (rules 119.4 and 118.3b). The resolution binds that amount to
    /// its integer parameter. Without `optional`, the payment cannot be
    /// declined.
    AnyLife {
        optional: bool,
    },
    DynamicGeneric(ResolutionNumberExpression),
    SourceCounters {
        counter: crate::CounterKind,
        amount: ResolutionNumberExpression,
    },
    MoveSelectedPermanents {
        destination: crate::AbilityZone,
        selection: ResolutionPermanentSelectionDefinition,
        mandatory: bool,
        quantity_variable: u16,
        minimum: u16,
        maximum: u16,
        /// When present, payment requires exactly this many permanents after
        /// preparation effects have committed.
        exact_source_counter: Option<crate::CounterKind>,
    },
    PerSelectedPermanent {
        cost: CostExprId,
        selection: ResolutionPermanentSelectionDefinition,
    },
    /// Optionally move exactly `count` cards that the payer chooses on
    /// resolution (rule 608.2d) from `zone` to `destination`. `owner` names
    /// whose cards: the payer's own, or an opponent's. A `destination` of
    /// [`crate::AbilityZone::Library`] is the bottom of the owner's library.
    MoveSelectedCards {
        zone: crate::AbilityZone,
        owner: crate::TargetOwnerRelation,
        /// `None` matches every card, face up or face down.
        object: Option<SelectionPredicateDefinition>,
        count: u16,
        destination: crate::AbilityZone,
    },
    PerSourceCounter {
        cost: CostExprId,
        counter: crate::CounterKind,
    },
    /// Life equal to the power of the source as it last was (rule 119.4).
    SourcePowerLife,
    PerSourceCounterLife {
        amount: u16,
        counter: crate::CounterKind,
    },
    PerSourceCounterPlacement {
        counter: crate::CounterKind,
        placed_counter: crate::CounterKind,
        amount: u16,
    },
    PerSourceCounterAndLife {
        cost: CostExprId,
        counter: crate::CounterKind,
        life: u16,
    },
    DiscardCards {
        count: u16,
    },
    /// Mill exactly this many cards from the payer's library.
    MillCards {
        count: u16,
    },
    Life {
        amount: u16,
    },
    /// Put the payer's top library card into the ante region.
    ///
    /// The payer owns the card and the region is rule-defined, so this stage
    /// needs no selection: declining leaves the library untouched and reports
    /// `Declined` to the ability's `effect_on` gate.
    AnteTopCardOfLibrary,
    /// Mana and other cost parts that the payer pays as one cost while the
    /// ability resolves (118.12, 601.2h). The parts follow the same rule as a
    /// cost list, `cost_list_payable`.
    CostList {
        mana: Option<CostExprId>,
        parts: Vec<crate::AdditionalCostDefinition>,
    },
}

impl ResolutionPaymentCost {
    /// The ordinal of the reflexive ability that a payment of this cost
    /// creates, when the cost names one (CR 603.12).
    #[must_use]
    pub const fn reflexive_ordinal(&self) -> Option<u32> {
        match self {
            Self::PlayerCounters {
                reflexive_ordinal, ..
            }
            | Self::FixedReflexive {
                reflexive_ordinal, ..
            } => Some(*reflexive_ordinal),
            Self::CollectEvidence {
                reflexive_ordinal, ..
            } => *reflexive_ordinal,
            Self::FixedPlayerCounters { .. }
            | Self::Fixed(_)
            | Self::CostList { .. }
            | Self::AnyAmount
            | Self::AnyLife { .. }
            | Self::DynamicGeneric(_)
            | Self::SourceCounters { .. }
            | Self::MoveSelectedPermanents { .. }
            | Self::MoveSelectedCards { .. }
            | Self::PerSelectedPermanent { .. }
            | Self::PerSourceCounter { .. }
            | Self::SourcePowerLife
            | Self::PerSourceCounterLife { .. }
            | Self::PerSourceCounterPlacement { .. }
            | Self::PerSourceCounterAndLife { .. }
            | Self::DiscardCards { .. }
            | Self::MillCards { .. }
            | Self::Life { .. }
            | Self::AnteTopCardOfLibrary => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResolutionObjectDefinition {
    Source,
    TargetGroup(u16),
}

/// One bounded numeric value locked from choices made while an ability resolves.
///
/// Keeping this independent from payments lets later resolving effects reuse the
/// same value language without adding card-shaped cost variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolutionNumberExpression {
    /// Matching colored mana symbols among the resolving controller's permanents.
    ControllerDevotion {
        color: crate::ManaColor,
    },
    /// Current power of the source incarnation, with last-known information off battlefield.
    SourcePower,
    /// Actual damage dealt to all opponents of the resolving controller this turn.
    OpponentsDamageThisTurn,
    Constant(i64),
    /// The X announced when casting the resolving spell.
    AnnouncedSpellX,
    ResolutionVariable {
        variable: u16,
    },
    ActivationVariable {
        variable: u16,
    },
    SourceCounterCount {
        counter: crate::CounterKind,
    },
    SourceCharacteristicCount {
        count: crate::CharacteristicCount,
    },
    ObjectManaValue {
        object_index: u16,
    },
    /// Emerge's sacrificed creature toughness, or the ordinary quantity if not paid.
    EmergeSacrificeToughness {
        object_index: u16,
        otherwise: i64,
    },
    SubtractFloorZero {
        minuend: Box<Self>,
        subtrahend: Box<Self>,
    },
}

/// One controller-chosen integer bound when a stack ability begins resolving.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolutionNumberChoiceDefinition {
    pub variable: u16,
    pub minimum: ResolutionNumberExpression,
    pub maximum: ResolutionNumberExpression,
}

/// An object choice made after resolution has begun.
///
/// The predicate owns the typed source-zone and characteristic filter. Player
/// roles remain relative to the resolving ability so this contract works for
/// spells, activated abilities, and triggered abilities alike.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolutionObjectChoiceDefinition {
    pub predicate: TargetPredicate,
    pub source_player: TriggerPlayer,
    pub chooser: TriggerPlayer,
    pub minimum: u16,
    pub maximum: u16,
    pub reveal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolutionPermanentSelectionDefinition {
    pub card_types: Vec<CardTypeId>,
    pub required_subtypes: Vec<SubtypeId>,
    pub color: Option<ManaColor>,
    pub tapped: Option<bool>,
    pub excluded_keywords: Vec<KeywordAbilityId>,
    pub controller: Option<TriggerPlayer>,
    pub creator: Option<ResolutionObjectDefinition>,
    /// What the fields above cannot state. A candidate satisfies both.
    pub object: Option<SelectionPredicateDefinition>,
}

/// The shared object predicate over one permanent, with the values of the
/// resolving ability that its input atoms read by position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionPredicateDefinition {
    pub predicate: vizier_rules::ObjectPredicate,
    pub inputs: Vec<TargetPredicateInput>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolutionSacrificeOutcome {
    Sacrificed,
    Unavailable,
    Declined,
    DeclinedOrUnavailable,
    Always,
}

impl ResolutionSacrificeOutcome {
    #[must_use]
    pub const fn matches(self, outcome: Self) -> bool {
        match self {
            Self::Always => true,
            Self::DeclinedOrUnavailable => {
                matches!(outcome, Self::Declined | Self::Unavailable)
            }
            _ => self as u8 == outcome as u8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolutionSacrificeChooser {
    Controller,
    OpponentChosenByAbilityController,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolutionSacrificeDefinition {
    pub unless_opponent_counters: Option<crate::OpponentCounterThreshold>,
    pub predicate: TargetPredicate,
    pub controller: TriggerPlayer,
    pub chooser: ResolutionSacrificeChooser,
    pub exclude_source: bool,
    pub source_only: bool,
    pub minimum: u16,
    pub effect_on: ResolutionSacrificeOutcome,
}

/// How often a triggered ability can trigger (rule 603.2h): the uses that one
/// instance of it has, and whether they last as long as its source is this
/// object rather than one turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TriggerUseLimit {
    pub uses: u32,
    pub each_turn: bool,
}

/// The use limit that the traits of an ability state.
#[must_use]
pub fn trigger_use_limit(ability: &crate::AbilityDefinition) -> Option<TriggerUseLimit> {
    ability.traits.iter().find_map(|value| {
        if *value == crate::AbilityTrait::TriggerOnceEachTurn {
            Some(TriggerUseLimit {
                uses: 1,
                each_turn: true,
            })
        } else if *value == crate::AbilityTrait::TriggerOnlyOnce {
            Some(TriggerUseLimit {
                uses: 1,
                each_turn: false,
            })
        } else if let crate::AbilityTrait::TriggerTimesEachTurn(uses) = *value {
            Some(TriggerUseLimit {
                uses,
                each_turn: true,
            })
        } else {
            None
        }
    })
}
