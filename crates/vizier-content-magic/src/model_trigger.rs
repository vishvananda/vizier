#[path = "model_trigger_tags.rs"]
mod tags;

use super::{
    AbilityZone, CardTypeId, CostExprId, KeywordAbilityId, ManaColor, ProgramId, SubtypeId,
    TargetPredicate, TriggerPlayer,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TriggerEventKind {
    DayNightChanged,
    EvidenceCollected,
    /// An explicitly bound trigger created by a resolving ability (CR 603.12).
    Reflexive,
    /// A committed removal changes a positive counter count to zero.
    LastCounterRemoved(super::CounterKind),
    /// The card was revealed using its first-draw miracle permission.
    MiracleRevealed,
    /// One or more doors unlock and the Room becomes fully unlocked (CR 700.11).
    RoomFullyUnlocked,
    /// A particular door of the source Room unlocks (CR 709.5h).
    RoomDoorUnlocked,
    /// The source permanent changes from face down to face up.
    TurnsFaceUp,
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
    /// A creature actually blocks, excluding entry already blocking (CR 509.3a).
    CreatureBlocks,
    SpellCopied,
    /// A committed increase in a player's life total.
    LifeGain,
    /// A lore counter increase crosses this chapter number (CR 714.2b).
    SagaChapter(u32),
    /// A dungeon owner moved their marker into this local room (CR 309.4c).
    DungeonRoomEntered(crate::dungeon::DungeonRoomId),
}
impl TriggerEventKind {
    /// Events with a per-instance usage checkpoint at observation time.
    #[must_use]
    pub fn supports_once_each_turn(
        self,
        from: Option<AbilityZone>,
        to: Option<AbilityZone>,
    ) -> bool {
        self == Self::SpellCast
            || (self == Self::ZoneChange && from.is_none() && to == Some(AbilityZone::Battlefield))
            || self.observes_battlefield_death(from, to)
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
            Self::DayNightChanged => 32,
            Self::EvidenceCollected => 27,
            Self::Reflexive => 33,
            Self::LastCounterRemoved(_) => 28,
            Self::MiracleRevealed => 29,
            Self::RoomFullyUnlocked => 30,
            Self::RoomDoorUnlocked => 34,
            Self::TurnsFaceUp => 35,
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
            Self::DungeonRoomEntered(_) => 26,
        }
    }
    pub fn hash_into(self, hash: &mut vizier_core::CanonicalHasher) {
        hash.tag(self.tag());
        if let Self::LastCounterRemoved(counter) = self {
            hash.tag(counter.tag());
        }
        if let Self::ClassLevel(level) | Self::SagaChapter(level) = self {
            hash.u32(level);
        }
        if let Self::DungeonRoomEntered(room) = self {
            hash.u32(u32::from(room.0));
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
}

impl From<vizier_rules::ScheduleStep> for TriggerStep {
    fn from(step: vizier_rules::ScheduleStep) -> Self {
        match step {
            vizier_rules::ScheduleStep::Upkeep => Self::Upkeep,
            vizier_rules::ScheduleStep::EndOfCombat
            | vizier_rules::ScheduleStep::ThisTurnEndOfCombat => Self::EndOfCombat,
            vizier_rules::ScheduleStep::End => Self::End,
            vizier_rules::ScheduleStep::Draw => Self::Draw,
            vizier_rules::ScheduleStep::Cleanup => Self::Cleanup,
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
            | Self::SecondMainPhase => return None,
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
    ControlledCreatureTokensCombatDamage,
    /// Each enchanted creature controlled by the ability controller dealing combat damage.
    ControlledEnchantedCreatureCombatDamage,
    /// Each controlled creature of this subtype dealing combat damage to a player.
    /// Catalog tag 33 is provisional until the next versioned artifact wave.
    ControlledCreatureSubtypeCombatDamage(SubtypeId),
    Any,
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
}

impl TriggerSubject {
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
            Self::EnteredTappedPermanent => 11,
            Self::SourceOrMatching => 12,
            Self::LoneAttacker => 13,
            Self::SourceWithTwoOtherAttackers => 14,
            Self::SourceWithGreaterPowerAttacker => 17,
            Self::SourceAttackingMostLifePlayer => 18,
            Self::Source => 2,
            Self::SourceCombatDamage => 10,
            Self::TokenCreatedBySource => 9,
            Self::AttachedObject => 3,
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
    /// Battlefield departure to exile, or a creature dying.
    DiesOrExiled,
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
    DefendingPlayer,
    /// The opponent promised this permanent's gift at casting.
    GiftRecipient,
    /// All players' casts before this spell, captured when it is cast.
    PriorSpellsCastThisTurn,
    /// Total actual mana paid for the observed spell, including colorless mana.
    SpellManaSpent,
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriggerObservationCondition {
    /// The dying object is the exact permanent haunted by this exiled card.
    HauntedCreatureDies,
    /// The source moved from the triggering controller's player-owned zone.
    FromSourceControllersZone,
    /// The observed object moved to the triggering controller's player-owned zone.
    ToSourceControllersZone,
    /// The completed casting announcement originated outside the hand.
    SpellCastOutsideHand,
    SpellManaValueParity {
        odd: bool,
    },
    SpellManaValueAtMost(u32),
    SpellCardProperty(vizier_rules::CardProperty),
    PermanentSet(crate::PermanentSetCondition),
    SpellCastOrdinal(u32),
    QualifiedSpellCastOrdinal {
        qualifier: crate::SpellCastQualifier,
        ordinal: u32,
    },
    /// The observed card is this player's ordinal draw in the current turn.
    DrawOrdinal(u32),
    /// The source becomes a target of a spell or ability its controller controls.
    FriendlyTargetOrdinal(u32),
    /// At observation, at least one announced target is a permanent of these types.
    SpellTargetsPermanentTypes(Vec<CardTypeId>),
    SourceSaddled,
    ControllerControlsCreaturePowerAtLeast(i64),
    /// Historical total sampled at the simultaneous attack declaration.
    DeclaredAttackersTotalPowerAtLeast(i64),
    /// A state trigger observes this keyword without rechecking at resolution.
    SourceHasKeyword(KeywordAbilityId),
    /// Suppress later observations of this source ability during the current turn.
    OnlyOnceEachTurn,
}

impl TriggerDefinition {
    #[must_use]
    pub fn observes(&self, event: TriggerEventKind) -> bool {
        self.event == event || self.additional_events.binary_search(&event).is_ok()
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
    /// Optionally pay at least this many player counters; create the bound reflexive trigger.
    PlayerCounters {
        counter: crate::CounterKind,
        minimum: u16,
        reflexive_ordinal: u32,
    },
    /// Exile a chosen subset of the payer's graveyard with at least this mana value.
    CollectEvidence {
        minimum_mana_value: u16,
        reflexive_ordinal: Option<u32>,
    },
    Fixed(CostExprId),
    FixedReflexive {
        cost: CostExprId,
        reflexive_ordinal: u32,
    },
    AnyAmount,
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
    PerSourceCounter {
        cost: CostExprId,
        counter: crate::CounterKind,
    },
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
