use crate::ascend_action_contract;
#[path = "devour_action_contract.rs"]
mod devour_action_contract;
#[path = "tribute_action_contract.rs"]
mod tribute_action_contract;
use std::collections::BTreeSet;

use crate::{DurationKind, ScheduleBoundaryKind};

pub use action_contract::{ENTRY_OFFER_CAPTURE, RevealedDrawDisposition};

#[path = "model_action_contract.rs"]
mod action_contract;
#[cfg(test)]
#[path = "model_reattach_trigger_action_contract_tests.rs"]
mod reattach_trigger_action_contract_tests;
use action_contract::{
    attach_target_contract, captured_rule_contract, combat_assignment_contract,
    combat_target_payment_contract, copy_decision_contract, counter_payment_contract,
    define_entry_characteristics_option_contract, discard_hand_contract,
    each_player_damage_payment_contract, entry_counter_choice_contract, entry_decision_contract,
    entry_integer_decision_contract, entry_objects_contract, entry_payment_contract,
    life_paid_mana_permission_contract, move_hands_to_libraries_contract,
    object_integer_decision_contract, object_owner_contract, object_set_zone_change_contract,
    optional_player_int_contract, ordered_zone_contract, prevention_contract,
    public_decision_contract, reassign_spell_target_contract, retarget_stack_object_contract,
    simple_action_contract, tap_target_for_mana_value_contract, tapped_contract,
    target_player_mana_contract, unpreventable_creature_damage_contract,
};
#[path = "backup_action_contract.rs"]
mod backup_action_contract;
#[path = "model_cascade_contract.rs"]
mod cascade_contract;
#[path = "model_connive_contract.rs"]
mod connive_contract;
#[path = "model_connive_plan_contract.rs"]
mod connive_plan_contract;
#[path = "creation_attachment_action_contract.rs"]
mod creation_attachment_action_contract;
#[path = "decision_action_contract.rs"]
mod decision_action_contract;
#[path = "model_discover_contract.rs"]
mod discover_contract;
#[path = "effect_action_contract.rs"]
mod effect_action_contract;
#[path = "model_energy_cast_contract.rs"]
mod energy_cast_contract;
#[path = "model_action_explore_contract.rs"]
mod explore_action_contract;
#[path = "face_up_action_contract.rs"]
mod face_up_action_contract;
#[path = "incubate_contract.rs"]
mod incubate_contract;
#[path = "model_inspect.rs"]
mod inspect;
#[path = "model_recruit_contract.rs"]
mod recruit_contract;
#[path = "room_action_contract.rs"]
mod room_action_contract;
use venture_action_contract::monstrosity_action_contract;
mod meld_action_contract {
    //! Meld consumes two object targets and the ability's printed relationship.
    use super::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind, ValueType};

    pub(super) const fn contract() -> ActionContract {
        ActionContract {
            inputs: &[
                ValueType::Target,
                ValueType::Target,
                ValueType::Ability,
                ValueType::Player,
                ValueType::Bool,
            ],
            required_capabilities: &[super::Capability::ZoneMoveProposal],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 4,
            per_item_work: 1,
        }
    }
}
#[path = "mutate_action.rs"]
mod mutate_action;
#[path = "model_object_state.rs"]
mod object_state;
#[path = "model_predicate.rs"]
mod predicate;
#[path = "model_selector.rs"]
mod selector;
#[path = "model_action_venture_contract.rs"]
pub(crate) mod venture_action_contract;
use decision_action_contract as decision_contract;
#[path = "model_restriction_kind.rs"]
mod restriction_kind;
pub use object_state::ObjectStateFact;
pub use predicate::{
    AttackedKind, BlockRole, COUNTERS_MEASURE_TAG, CastZone, CastZoneOwner, KeywordFamilyFact,
    MAXIMUM_PREDICATE_DEPTH, MAXIMUM_PREDICATE_NODES, ObjectMeasure, ObjectNumber, ObjectPredicate,
    ObjectQuality, ObjectReduction, PairAct, PairRole, PresentSet, SHARED_CARD_TYPE_AMONG_TAG,
    SharedQuality, SharedWith, StackFact, StackManaAmount, TargetedPlayers,
};
pub use restriction_kind::RestrictionKind;
pub use selector::{
    CARD_NAME_HASH_WORDS, CardProperty, MAXIMUM_MANA_VALUE_COMPARISONS, MAXIMUM_NAME_ALTERNATIVES,
    MAXIMUM_OBJECT_SUBSETS, MAXIMUM_SUBTYPE_ALTERNATIVES, ObjectRelationKind, RegionKind,
    SelectorKind,
};

pub const IR_VERSION: u16 = 157;
pub const CONTINUATION_VERSION: u16 = 2;
pub const MAXIMUM_BOUNDED_ITEMS: u16 = 1_024;
/// Reserved target-spec tag for validating a program's live source object.
pub const LIVE_SOURCE_OBJECT_TARGET_SPEC: u32 = 0;
/// Reserved guard for a live source permanent controlled by the resolving player.
/// Unlike ordinary target groups, this does not make the source a spell target.
pub const CONTROLLED_SOURCE_OBJECT_TARGET_SPEC: u32 = u32::MAX;
/// Reserved typed capture that selects the object dealing subsequent damage.
/// The value is an `Object` information reference, including a departed source.
pub const DAMAGE_SOURCE_CAPTURE: u16 = 0xfffd;
/// Reserved capture of the tokens that this resolution created. A scheduled
/// program receives one capture for each of them and no other capture (603.7c).
pub const CREATED_OBJECTS_CAPTURE: u16 = 65_520;
/// Whether discover found a card. A zero mana value cannot answer this.
pub const DISCOVERED_CARD_CAPTURE: u16 = 65_502;
/// Mana value of the discovered card in exile, before the cast or hand move.
pub const DISCOVERED_MANA_VALUE_CAPTURE: u16 = 65_503;
/// The resolving program's captured result of its most recent die roll.
pub const DIE_RESULT_CAPTURE: u16 = 65_514;
/// Of a roll of several dice, how many showed an odd result. That roll keeps
/// the total of the results under [`DIE_RESULT_CAPTURE`].
pub const DIE_ODD_CAPTURE: u16 = 65_531;
/// The left or right direction a player chose during resolution.
pub const CHOSEN_DIRECTION_CAPTURE: u16 = 65_457;
/// Of a roll of several dice with at most six sides, how many showed each
/// face, in the order of the faces 1 to 6.
pub const DIE_FACE_CAPTURES: [u16; 6] = [65_430, 65_431, 65_432, 65_433, 65_434, 65_435];
/// Of a roll of several dice, the lowest result that it keeps.
pub const DIE_LOW_CAPTURE: u16 = 65_459;
/// Of a roll of several dice, how many different results it showed.
pub const DIE_DIFFERENT_CAPTURE: u16 = 65_532;
/// Reserved capture tag that narrows [`ActionKind::CreateObjectCombatDamagePrevention`]
/// to the combat damage its target would *deal*. A program that captures `true`
/// here shields only that source; without the capture the action keeps its
/// original meaning and also prevents damage dealt to the target. Compiler,
/// engine and rules-text all read this one constant.
pub const SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE: u16 = 0;

pub type Capability = CapabilityIr<ActionKind>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CapabilityIr<A> {
    TargetValidation,
    DamageProposal,
    LifeChangeProposal,
    DamagePrevention,
    ControllerQuery,
    CandidateSelection,
    CostCalculation,
    CostPayment,
    PlayerDecision,
    ZoneMoveProposal,
    DrawProposal,
    CounterChangeProposal,
    CreateTokenProposal,
    DiscardProposal,
    TapStateProposal,
    RevealProposal,
    ChoiceRecordProposal,
    OwnerQuery,
    RegionQuery,
    StateQuery,
    /// Ability-owned suspension for a separately scoped game and its result.
    Subgames,
    CoreAction(A),
    NativeMechanic(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProgramKind {
    Resolution,
    ActivatedCost,
    TriggerCondition,
    TriggerResolution,
    Replacement,
    ContinuousContribution,
    StateBasedAction,
    ProjectionContribution,
    /// A condition that is part of a trigger event (CR 603.2, 603.2e). It is
    /// tested once, as the event happens. A `TriggerCondition` program is
    /// also tested as the ability resolves (CR 603.4).
    TriggerEventCondition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ValueType {
    Bool,
    Int,
    Player,
    Object,
    ObjectSet,
    Region,
    Definition,
    Ability,
    Target,
    TargetSet,
    Cost,
    Payment,
    Characteristics,
    Duration,
    ScheduleBoundary,
    EventProposal,
    EventSet,
    DecisionOptionSet,
    Visibility,
    Unit,
    PlayerSet,
    Subtype,
    DamageResult,
    /// Constant-only metadata consumed by an entry declaration, not a chosen value.
    EntryValueDomain,
    VoteDomain,
    CapturedRule,
    CombatMembership,
    CardName,
    Color,
    BasicLandType,
    CounterKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Register {
    pub index: u16,
    pub value_type: ValueType,
}

impl Register {
    #[must_use]
    pub const fn new(index: u16, value_type: ValueType) -> Self {
        Self { index, value_type }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CaptureKind {
    SourceAtCreation,
    ControllerAtCreation,
    LockedTarget,
    LastKnownReference,
    ChosenValue,
    LinkedAbility,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureSpec {
    pub tag: u16,
    pub kind: CaptureKind,
    pub value_type: ValueType,
}

/// A result-bearing move binds two sets. Its output holds the departures
/// and this program-local capture holds every committed arrival.
#[must_use]
pub const fn zone_move_arrivals_capture(before: Register) -> Option<CaptureSpec> {
    if before.index >= 0x4000 {
        return None;
    }
    Some(CaptureSpec {
        tag: 0x8000 + before.index,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    })
}

/// The tags of the departures of the destructions and moves of a program.
const GRAVEYARD_DEPARTURES_CAPTURE: u16 = 0xc000;
const GRAVEYARD_DEPARTURES_CAPTURES: u16 = 0x3000;

/// Whether the capture holds departures. A program that offers the move can
/// read it after the offer was declined, and then nothing departed.
#[must_use]
pub fn holds_graveyard_departures(tag: u16) -> bool {
    (GRAVEYARD_DEPARTURES_CAPTURE..GRAVEYARD_DEPARTURES_CAPTURE + GRAVEYARD_DEPARTURES_CAPTURES)
        .contains(&tag)
}

/// The capture that holds, as they last existed, the objects that a
/// result-bearing move or destruction put into a graveyard: "put into a
/// graveyard this way" (rules 608.2h and 700.4). A program that does not
/// declare it keeps no such record. A replacement that sent an object to
/// another zone leaves it out.
#[must_use]
pub const fn graveyard_departures_capture(result: Register) -> Option<CaptureSpec> {
    if result.index >= GRAVEYARD_DEPARTURES_CAPTURES {
        return None;
    }
    Some(CaptureSpec {
        tag: GRAVEYARD_DEPARTURES_CAPTURE + result.index,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    })
}

tagged_kinds! {
    tag = u8;
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum QueryKind {
        Permission = 1,
        Restrictions = 2,
        Cost = 3,
        TargetLegal = 4,
        Controller = 5,
        Characteristics = 6,
        Visibility = 7,
        Terminal = 8,
        ProposalAffectedIsSource = 9,
        ProposalDamageAmount = 10,
        Owner = 11,
        ObjectManaValue = 12,
        ObjectToughness = 13,
        PlayerHandSize = 14,
        ControlledBasicLandCount = 15,
        ControlledSnowLandCount = 46,
        PlayerDamageThisTurn = 16,
        ObjectCounterCount = 17,
        CreaturesDiedThisTurn = 18,
        TargetController = 19,
        TargetPower = 20,
        ObjectChosenBasicLandType = 21,
        ObjectCharacteristicCount = 22,
        ObjectStoredInteger = 34,
        ObjectEntryLifePaid = 44,
        ObjectOwner = 23,
        PlayerLifeTotal = 24,
        AbilityActivationsThisTurn = 25,
        ObjectAttackedThisTurn = 26,
        ObjectBlockedOrWasBlockedSinceLastUpkeep = 41,
        /// Absent after the turn's player leaves: skip dependent instructions,
        /// just as for a `CurrentObject` query without a surviving object.
        ActivePlayer = 27,
        ObjectContinuouslyControlledBySinceTurnStart = 28,
        TargetSetSize = 29,
        ObjectsAboveSourceByCardTypeCount = 30,
        ObjectInRegion = 31,
        TargetManaValue = 32,
        /// Whether a target object has any color in a color-bit mask.
        TargetHasColors = 40,
        PlayerDamageByPermanentTypeThisTurn = 33,
        CurrentObject = 35,
        /// The object as it is, or its last known information once it has
        /// left (608.2h).
        ObjectInformation = 183,
        /// How many objects of a set on the stack can be countered (rule
        /// 701.6a).
        CounterableCount = 184,
        /// Cardinality of an already materialized object set; no state lookup.
        ObjectSetSize = 36,
        TargetMatchesCharacteristics = 37,
        ObjectHasCardName = 38,
        ObjectPower = 39,
        /// Counts battlefield permanents other than the source with an exact subtype.
        ObjectOtherBattlefieldSubtypeCount = 42,
        ObjectIsTapped = 43,
        OpponentOfPlayer = 45,
        ObjectIsSnow = 47,
        PlayerControlsSnowSwamp = 48,
        TargetToughness = 49,
        ObjectDealtDamageToOpponentThisTurn = 50,
        TargetHasKeyword = 51,
        /// Whether two players belong to opposing teams in the current game.
        PlayersAreOpponents = 52,
        TargetIsSnow = 53,
        AnyPlayerLifeAtMost = 54,
        SpellWasKicked = 55,
        ControlledBasicLandTypeCount = 56,
        PlayerAttackedThisTurn = 57,
        PlayerSpeed = 58,
        ControlledCreaturesWithCounterCount = 59,
        SpellManaColorsSpent = 60,
        /// Distinct colors of mana spent to activate the resolving ability.
        ActivationManaColorsSpent = 254,
        /// Colors of the mana spent to activate the resolving ability (rule 602.2b).
        ActivationManaColorMask = 250,
        /// The union of colors of the members of one bounded set (rule 105.4).
        ObjectSetColorMask = 252,
        /// Converts a live object target to an information reference to that incarnation.
        TargetObject = 61,
        ControlledCreaturesPowerAtLeastCount = 62,
        GiftWasPromised = 63,
        GiftRecipient = 64,
        /// The player who chose the modes of the resolving spell (rule 700.2e).
        ModeChooser = 143,
        /// Total damage dealt this turn to all opponents of the given player.
        OpponentsDamageThisTurn = 65,
        /// The cards that the opponents of a player drew this turn.
        OpponentsCardsDrawnThisTurn = 123,
        ControlledCreatureDistinctPowerCount = 66,
        ObjectIsSuspected = 67,
        /// Actual mana spent of the supplied color bit; zero means the largest single-color count.
        SpellManaSpent = 68,
        /// Count colored mana symbols on the controller's current permanents.
        ControllerDevotion = 69,
        /// Filter -1 counts creatures; otherwise the operand is a catalog subtype ID
        /// and counts every permanent with that subtype, including Kindred.
        ControlledPermanentCount = 70,
        PlayerPermanentLeftBattlefieldThisTurn = 71,
        MeldCandidates = 72,
        SpellUsedTeamwork = 73,
        SourceCanTransform = 74,
        /// Recorded source color as a mana-kind tag; colorless means no choice.
        ObjectChosenColor = 75,
        /// Count colors that the first object chose as it entered and
        /// that the second object has (rules 607.2d and 608.2h).
        MatchingChosenColors = 246,
        EmergeSacrificeToughness = 76,
        ControlledPermanentColorCount = 77,
        /// Magic: a nonland permanent left the battlefield or a spell was warped this turn.
        VoidCondition = 78,
        PlayerControlsOwnCommander = 79,
        PlayerGainedLifeThisTurn = 80,
        LibraryTopSharesSourceCreatureType = 81,
        PlayerOpponentsAttackedThisCombat = 82,
        PlayerCelebration = 83,
        ObjectOtherControlledSubtypeCount = 84,
        SpellCastDuringOwnMainPhase = 85,
        SpellProwlPaid = 86,
        ObjectSetManaSymbols = 87,
        ObjectIsSuspended = 88,
        PlayerNonhandSpellsCastThisTurn = 89,
        ObjectCastingManaColors = 90,
        PlayerCardsDrawnThisTurn = 91,
        OwnedCommandersOnBattlefieldOrCommand = 92,
        /// Current object only when it is the direct successor of the supplied incarnation.
        ImmediateSuccessor = 93,
        /// Resolves the permanent currently attached to the supplied Aura or Equipment.
        AttachedObject = 94,
        /// The same permanent as a set, empty while nothing is attached to
        /// it, so that a filter can name it beside other objects.
        AttachedObjects = 124,
        /// The permanents of a set that the resolving spell or ability can
        /// make their controllers sacrifice.
        SacrificeableObjects = 125,
        /// Counter count on a retained live or last-known incarnation.
        ObjectReferenceCounterCount = 95,
        /// The exact first successor of a departed object in a specified region.
        ImmediateSuccessorInRegion = 96,
        /// Counters on the resolving ability's source incarnation, using LKI after departure.
        ResolvingSourceCounterCount = 97,
        /// Whether a set contains the same object incarnation.
        ObjectInSet = 98,
        /// The supplied incarnation could have attacked at a declaration this turn.
        ObjectCouldAttackThisTurn = 99,
        /// This exact incarnation entered or changed to the named controller this turn.
        ObjectAcquiredByThisTurn = 100,
        /// Effective controller has continuously held the current incarnation since a saved timestamp.
        ObjectContinuouslyControlledSinceTimestamp = 101,
        /// Whether the player has at least this many participating opponents.
        OpponentsAtLeast = 102,
        /// Whether filtered battlefield permanents meet an inclusive count bound.
        ControlledPermanentThreshold = 103,
        /// Whether the exact retained battlefield incarnation had any counters.
        DepartedObjectHadCounters = 104,
        /// Whether the given player has the persistent city's blessing.
        PlayerHasCitysBlessing = 105,
        /// Cardinality of a resolved region, independent of its known members.
        RegionObjectCount = 106,
        /// Player identity, including for teammates who are not opponents.
        SamePlayer = 107,
        /// Count participating opponents of a player, excluding teammates.
        OpponentCount = 108,
        /// Actual life gained by one player during this turn.
        PlayerLifeGainedThisTurn = 109,
        /// Casts by a player this turn. Zero selects all spells, otherwise
        /// the operand is a spell qualifier recorded at cast time.
        PlayerSpellsCastThisTurn = 110,
        /// Distinct card types among cards in one player's graveyard.
        PlayerGraveyardCardTypeCount = 111,
        /// Largest party among creatures a player currently controls.
        PlayerPartySize = 112,
        /// Count deaths this turn by characteristics at battlefield departure.
        FilteredCreatureDeathsThisTurn = 113,
        /// Immutable life total at setup for this player in the active game.
        PlayerStartingLife = 114,
        /// Whether the resolving spell's cast satisfies the supplied cast test code.
        SpellCastTest = 115,
        /// One typed public fact about a player, selected by a `PlayerFact` tag.
        PlayerFact = 116,
        /// Whether the game is now in the `TurnWindow` with the supplied tag,
        /// for the supplied player.
        TurnWindow = 117,
        /// How many times the resolving spell was kicked (rule 702.33e).
        SpellTimesKicked = 118,
        /// The mark that a conjure starts after: every card that it creates
        /// is newer.
        ConjureMark = 119,
        /// The conjured cards that are newer than a mark.
        ConjuredSince = 120,
        /// What intensify added to the starting intensity of a card.
        IntensityAdded = 121,
        /// The only member of an object set, as a reference that keeps last
        /// known information. Absent when the set does not hold exactly one,
        /// so dependent instructions are skipped (rules 608.2h and 609.3).
        SoleObject = 166,
        /// The runtime tag of a chosen counter kind, for a change of that
        /// counter; no state lookup.
        CounterKindTag = 164,
        /// The defending player of one attacker, by its last known
        /// information once it has left (rules 508.5 and 508.5a). Absent for
        /// an object that did not attack.
        DefendingPlayer = 178,
        /// The player or planeswalker that one attacker attacks, as a target
        /// value, by last known information once it has left combat (rules
        /// 508.5 and 608.2h). Absent when it attacks neither.
        AttackedRecipient = 173,
        /// Whether a creature of the first player attacks the second now.
        PlayerAttacksPlayer = 179,
        /// The player an Aura is attached to.
        AttachedPlayer = 180,
        /// The player noted by the linked ability on the resolving ability's
        /// source. Absent when no such ability resolved (CR 607, 608.2h).
        RememberedPlayer = 249,
        /// The player chosen for an object.
        ChosenPlayer = 181,
        /// The object that an object chose as it entered, while it lasts.
        ChosenObject = 148,
        /// Whether the first player declared an attack on the second this turn.
        PlayerAttackedPlayerThisTurn = 182,
        /// Whether the first player declared an attack on the second during
        /// the last turn of the first that ended.
        PlayerAttackedPlayerLastTurn = 130,
        /// The greatest, smallest or total [`PlayerMeasure`] among the players
        /// that a [`PlayerScope`] names beside the given player (rule 608.2h).
        PlayerExtreme = 190,
        /// The greatest, smallest or total number of the objects of a set that
        /// one of those players controls.
        PlayerGroupExtreme = 191,
        /// The greatest, smallest or total number of counters of one kind
        /// among those players (rule 122.1).
        PlayerCounterExtreme = 192,
        /// Whether the object's entry choice is the anchor word with this
        /// tag (rule 607.2d). False while it has no choice.
        ChosenAnchorWord = 193,
        /// Whether the source of the resolving ability has not yet taken the
        /// action that the ability limits to once each turn (rule 603.2h).
        AbilityActionUntaken = 220,
        /// Whether the graveyard card directly above the target card, one
        /// place nearer the top, has a card type in the mask: one or zero.
        ObjectDirectlyAboveSourceByCardTypeCount = 221,
        /// How often the resolving ability of this object has resolved this
        /// turn, the current resolution included (rule 608.2h).
        AbilityResolutionsThisTurn = 196,
        /// The share of a divided total that its controller announced for one
        /// target (rule 601.2d).
        AnnouncedShare = 147,
        /// One number of the mana spent to cast the spell that the source of
        /// the resolving ability is or was (rule 400.7d).
        PermanentCastingMana = 197,
        /// Cardinality of a set of players.
        PlayerSetSize = 137,
        /// The player, once for each 1 of the number.
        PlayerCopies = 138,
        /// How many times the set names the player.
        PlayerCount = 139,
        /// How much more damage from the source in the second input is
        /// lethal to the creature of the first (rules 120.4a and 702.2c).
        DamageUntilLethal = 247,
        /// The X announced for a spell, and 0 for an object that is no
        /// spell (rules 107.3a and 107.3i).
        SpellAnnouncedX = 248,
        /// How many times the spell in the input was kicked (rule 702.33e).
        ObjectTimesKicked = 149,
        /// The one object that a spell on the stack targets, however many
        /// times, as a set of at most one (rules 115.1 and 707.10d). It is
        /// empty for a spell that targets a player or several objects.
        SpellObjectTarget = 244,
        /// The same amount for the resolving spell, which no register
        /// names (rule 120.4a).
        DamageUntilLethalFromResolving = 241,
        /// Whether a set of players contains the player.
        PlayerInSet = 253,
        /// Whether the player's life total can become the number (rules
        /// 119.7, 119.8 and 701.12g).
        PlayerLifeMayBecome = 154,
        /// The number of spells on the stack that are copies of a member of a
        /// set of cards (rule 707.12).
        StackCopiesOfCards = 251,
        /// The members of a set of cards that would enter the battlefield
        /// attached to a permanent, under their owners' control (rule
        /// 303.4i).
        AttachableToHost = 198,
        /// The player this many seats after a player. Turn order goes to the
        /// left (rules 101.4 and 103.1), so one seat after is the player to
        /// the left and minus one is the player to the right. A player who
        /// left the game has no seat (rule 800.4).
        PlayerSeatedAfter = 160,
        /// Whether the cast of an object that is still a spell satisfies the
        /// supplied cast test code.
        ObjectCastTest = 155,
        /// The permanent whose effect grants the activated ability, fixed as
        /// it was activated (rules 113.7a and 602.2). The operand is the
        /// parameter that the engine binds to it; the query returns it.
        GrantingObject = 230,
        /// The counters of one kind on the permanent whose effect created
        /// the token of the input, and 0 once that permanent left the
        /// battlefield (rules 111.3 and 608.2h).
        CreatorCounterCount = 150,
        /// Whether the protector of the battle, as it is now, is an opponent
        /// of the player (rule 310.9). False for a battle with no protector.
        ProtectedByOpponent = 208,
        /// Whether an exchange of control of the two permanents of the set can
        /// be made now (rules 701.12a and 701.12b). False for other sets.
        ControlExchangePossible = 222,
        /// The colors of the object as the runtime color bits, read from the
        /// current or the last known object (rules 105.2 and 608.2h).
        ObjectColorMask = 122,
        /// How often one permanent mutated (rule 702.140).
        ObjectTimesMutated = 167,
        /// The object as a target value of an action, also once it left: a
        /// creature that left still explores or connives (rules 701.44c and
        /// 701.50b). No target was announced.
        ObjectAsTarget = 132,
        /// The excess damage dealt to this object this turn (rule 120.10),
        /// read by its last known object after it left.
        ObjectExcessDamageThisTurn = 133,
        /// Number of different mana costs among the objects in a bounded set.
        DistinctManaCosts = 126,
    }
}

tagged_kinds! {
    tag = u8;
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    /// Which players a number over players visits.
    pub enum PlayerScope {
        All = 1,
        Opponents = 2,
        Others = 3,
    }
}

tagged_kinds! {
    tag = u8;
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    /// A public number that each player has.
    pub enum PlayerMeasure {
        Life = 1,
        HandSize = 2,
        GraveyardSize = 3,
        /// Total life lost this turn (rules 119.3, 119.4).
        LifeLost = 4,
        /// Damage dealt to the player this turn.
        DamageTaken = 5,
        CardsDrawn = 6,
        /// The player's speed (rule 702.179).
        Speed = 7,
        LibrarySize = 8,
        /// The cards that the resolving spell or ability can make the player
        /// discard from their hand: all of them, or none while a rule keeps
        /// it from causing the discard (rule 101.2).
        CardsThatMayBeDiscarded = 9,
    }
}

tagged_kinds! {
    tag = u8;
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    /// A part of a turn that a rule can name ("only during ...").
    pub enum TurnWindow {
        BeforeAttackersDeclared = 1,
        Combat = 2,
        Upkeep = 3,
        EndStep = 4,
        BeforeCombatDamage = 5,
        DeclareAttackersStep = 6,
        DeclareBlockersStep = 7,
        BeforeBlockersDeclared = 8,
        AfterBlockersDeclared = 9,
        MainPhase = 10,
        BeforeCombat = 11,
        AfterCombat = 12,
        EndOfCombatStep = 13,
        AfterUpkeep = 14,
        DrawStep = 15,
        /// The declare attackers step, when the player was attacked.
        AttackedThisStep = 16,
    }
}

tagged_kinds! {
    tag = u8;
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    /// What a player is, or has done this turn. A designation reads as zero or one.
    pub enum PlayerFact {
        Monarch = 1,
        Initiative = 2,
        /// Total life lost this turn (rules 119.3, 119.4).
        LifeLost = 3,
        /// Separate life-loss events this turn.
        LifeLossEvents = 4,
        CardsDiscarded = 5,
        /// Permanent cards put into this player's graveyard this turn (700.11).
        Descents = 6,
        /// Casts of a commander from the command zone by this player in this
        /// game (rule 903.8).
        CommanderCasts = 9,
        /// Lands this player has played this turn (rules 305.1, 305.4).
        LandsPlayed = 10,
        /// Times this player has scried this turn (rule 701.22).
        Scries = 11,
        /// Times this player has surveilled this turn (rule 701.25).
        Surveils = 12,
        /// The most life this player can pay: their life total, or zero while
        /// it cannot change (rules 119.4, 119.4b, 119.8).
        PayableLife = 13,
        /// Total life lost in the turn before this one.
        LifeLostLastTurn = 14,
        /// Separate life-loss events in the turn before this one.
        LifeLossEventsLastTurn = 15,
        /// The city's blessing (rule 702.131c).
        CitysBlessing = 16,
        /// Dungeons this player has completed in this game (rule 309.7).
        CompletedDungeons = 17,
        /// A full party (rule 700.8).
        FullParty = 18,
        /// It is this player's main phase (rule 505.1).
        MainPhase = 19,
        /// Poison counters on this player (rule 122.1f).
        PoisonCounters = 20,
        /// An enduring story, which a player keeps for the rest of the game.
        EnduringStory = 21,
        /// Whether it is night (rule 731.1), which is the same for each player.
        Night = 22,
        /// Separate life-gain events this turn (rule 119.9).
        LifeGainEvents = 23,
        /// A creature attacks this player now.
        BeingAttacked = 24,
        /// Crimes this player has committed this turn (rule 700.13).
        CrimesCommitted = 33,
        /// Combat damage dealt to this player this turn (rule 120.3).
        CombatDamageTaken = 34,
        /// Times a source dealt combat damage to this player this turn.
        CombatDamageEvents = 35,
        /// Other damage dealt to this player this turn.
        NoncombatDamageTaken = 36,
        /// Times a source dealt other damage to this player this turn.
        NoncombatDamageEvents = 37,
        /// Times the Ring has tempted this player (rule 701.54c).
        RingTemptations = 40,
        /// The player took the first turn of the game (rule 103.1).
        StartingPlayer = 57,
        /// A combat phase, and no more than one has begun this turn.
        InFirstCombatPhase = 58,
        /// An end step, and no more than one has begun this turn.
        InFirstEndStep = 59,
        /// Counters this player put on creatures this turn (rule 122.6).
        CountersOnCreatures = 60,
        /// The +1/+1 counters among them.
        PlusCountersOnCreatures = 61,
        /// The +1/+1 counters put this turn on permanents this player
        /// controls.
        PlusCountersOnYourPermanents = 62,
        /// The +1/+1 counters this player put this turn on creatures they
        /// control.
        PlusCountersOnYourCreatures = 63,
        /// Loyalty abilities this player activated this turn (rule 606).
        LoyaltyActivations = 64,
        /// Times this player searched their library this turn (rule 701.23).
        LibrarySearches = 65,
        /// Spells this player has cast in this game (rule 601.2i).
        SpellsCastThisGame = 66,
        /// Life this player has gained in this game (rule 119.3).
        LifeGainedThisGame = 67,
        /// Times a permanent this player controlled explored this turn.
        Explorations = 87,
        /// Cards this player cycled this turn (rule 702.29).
        CardsCycled = 88,
        /// The cards that the player played from exile this turn: each
        /// spell cast from exile and each land played from there.
        CardsPlayedFromExile = 89,
        /// One if combat damage reached the player since their last turn.
        CombatDamagedSinceTheirTurn = 91,
        /// Turns this player has begun in this game (rule 500.1).
        TurnsBegun = 138,
        NoncreaturesDestroyedByOpponents = 130,
        CreatureSpellsCounteredByOpponents = 131,
        /// Times a creature or planeswalker this player controlled was
        /// dealt excess damage this turn (rule 120.10).
        ExcessDamagedPermanents = 139,
        /// The mana in this player's pool now (rule 106.4).
        UnspentMana = 146,
        /// The players who have lost the game (rule 104.3). The number is
        /// the same for each player who reads it.
        PlayersWhoLost = 147,
        UnspentWhiteMana = 140,
        UnspentBlueMana = 141,
        UnspentBlackMana = 142,
        UnspentRedMana = 143,
        UnspentGreenMana = 144,
        UnspentColorlessMana = 145,
        /// One if this player can planeswalk: they are the planar controller
        /// of a Planechase game (rule 701.31a).
        MayPlaneswalk = 148,
        /// Lands this player played this turn from anywhere but their hand
        /// (rule 305.1).
        LandsPlayedOutsideHand = 168,
        /// Abilities of cards in a graveyard that this player activated this
        /// turn.
        GraveyardAbilityActivations = 169,
        /// Exhaust abilities that this player activated this turn.
        ExhaustActivations = 170,
        /// Times this player faced a dilemma this turn.
        DilemmasFaced = 171,
        /// Cards this player drew in the turn before this one.
        CardsDrawnLastTurn = 172,
        /// Dice this player rolled a 6 on this turn (rule 706.2).
        SixesRolled = 192,
        /// Events this turn in which this player discarded one or more
        /// cards (rule 603.2c). It is kept only for a pack that asks.
        DiscardEvents = 212,
        /// Those of them with a nonland card.
        NonlandDiscardEvents = 213,
        /// Events this turn that put one or more land cards into this
        /// player's graveyard. It is kept only for a pack that asks.
        LandArrivalEvents = 214,
        /// Dice this player rolled this turn (rule 706). It is kept only
        /// for a pack that asks.
        DiceRolled = 216,
        /// Permanents that entered face down under this player's control this turn.
        FaceDownEntries = 217,
        /// Permanents this player turned face up this turn (rule 708).
        PermanentsTurnedFaceUp = 218,
        /// One if no rule stops this player's searches of libraries now
        /// (rules 101.2 and 701.23a).
        MaySearchLibraries = 219,
    }
}

tagged_kinds! {
    tag = u8;
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    /// Filter on the retained permanent at death, before the zone change.
    pub enum CreatureDeathFilter {
        Controlled = 1,
        Owned = 2,
        Nontoken = 3,
        ControlledNontoken = 4,
        OwnedNontoken = 5,
    }
}

tagged_kinds! {
    tag = u8;
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum ProposalKind {
        Damage = 1,
        LifeChange = 2,
        ZoneMove = 3,
        Draw = 4,
        CounterChange = 5,
        CreateToken = 6,
        CreateTokenCopy = 11,
        Discard = 7,
        TapState = 8,
        Reveal = 9,
        RecordChosenValue = 10,
        /// Destroy a bounded set of objects as one instruction.
        DestroyObjects = 12,
    }
}

tagged_kinds! {
    tag = u16;
    route(kind) contract -> ActionContract;
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum ActionKind {
        AddResource = 1 => simple_action_contract(kind),
        DiscardRandom = 2 => simple_action_contract(kind),
        DiscardChosen = 3 => simple_action_contract(kind),
        SetObjectTapped = 4 => tapped_contract(kind),
        CounterStackObject = 5 => simple_action_contract(kind),
        DestroyObject = 6 => simple_action_contract(kind),
        DestroyObjects = 23 => simple_action_contract(kind),
        /// Note the player on the source for use by a linked ability.
        RememberPlayer = 1301 => simple_action_contract(kind),
        RegenerateObject = 7 => simple_action_contract(kind),
        CreateContinuousEffect = 8 => effect_action_contract::contract(kind),
        EntryContinuousEffect = 490 => effect_action_contract::contract(kind),
        CreateReplacementEffect = 9 => effect_action_contract::contract(kind),
        /// The next loss of the controller runs the ability's event body.
        ReplaceNextGameLoss = 1255 => effect_action_contract::contract(kind),
        ScheduleProgram = 10 => simple_action_contract(kind),
        ScheduleCancellableProgram = 76 => simple_action_contract(kind),
        GrantExtraTurn = 11 => simple_action_contract(kind),
        GrantExtraTurns = 1100 => simple_action_contract(kind),
        ControlPlayerNextTurn = 1170 => simple_action_contract(kind),
        GrantExtraTurnAfterNext = 1171 => simple_action_contract(kind),
        ControlPlayerNextCombat = 1172 => simple_action_contract(kind),
        InspectHand = 12 => simple_action_contract(kind),
        RelocateObject = 95 => effect_action_contract::contract(kind),
        LoseGame = 13 => simple_action_contract(kind),
        SearchRegion = 14 => ordered_zone_contract(kind),
        RandomlyExileTopCards = 97 => ordered_zone_contract(kind),
        ShuffleGraveyard = 1253 => ordered_zone_contract(kind),
        ShuffleLibrary = 15 => ordered_zone_contract(kind),
        SacrificeObject = 16 => simple_action_contract(kind),
        ReorderRegionTop = 17 => ordered_zone_contract(kind),
        MayShuffleLibrary = 18 => ordered_zone_contract(kind),
        MayDrawCards = 19 => optional_player_int_contract(kind),
        ColorChoice = 111 => simple_action_contract(kind),
        OptionalLifeGain = 108 => optional_player_int_contract(kind),
        OrderRegionCardsIntoRegion = 109 => ordered_zone_contract(kind),
        RepeatedRegionCardChoiceWithOptionalManaPayment = 110 => ordered_zone_contract(kind),
        DiscardHands = 20 => discard_hand_contract(kind),
        MoveHandsToLibraries = 21 => move_hands_to_libraries_contract(),
        PutEntryCounters = 22 => effect_action_contract::contract(kind),
        CreatePreventionShield = 24 => prevention_contract(kind),
        PreventionShieldWithCounterRider = 101 => prevention_contract(kind),
        CreateCombatDamagePrevention = 26 => prevention_contract(kind),
        CreateObjectCombatDamagePrevention = 69 => prevention_contract(kind),
        CreateDamageRedirectionToPlayer = 27 => prevention_contract(kind),
        CreateChosenSourceDamagePrevention = 28 => prevention_contract(kind),
        CreateChosenSourceDamageRedirection = 29 => prevention_contract(kind),
        CreateChosenSourceDamageReflection = 72 => prevention_contract(kind),
        CreateUnblockedCombatDamagePrevention = 30 => prevention_contract(kind),
        ChooseTextWordSubstitution = 31 => public_decision_contract(kind),
        ChooseTappedState = 32 => public_decision_contract(kind),
        ChooseEntryValue = 87 => entry_decision_contract(kind),
        ChooseEntryCopy = 35 => copy_decision_contract(kind),
        CopyTargetSpell = 36 => copy_decision_contract(kind),
        MayBecomeCopyOfTarget = 37 => copy_decision_contract(kind),
        CounterTargetUnlessControllerPays = 38 => counter_payment_contract(),
        DealTargetDamageUnpreventableIfCreature = 93 => unpreventable_creature_damage_contract(),
        DamageEachPlayerUnlessPlayerPays = 94 => each_player_damage_payment_contract(),
        TapLandsControlledByTargetPlayer = 39 => target_player_mana_contract(kind),
        EmptyTargetPlayerManaPool = 40 => target_player_mana_contract(kind),
        ReassignCombatBlocks = 41 => combat_assignment_contract(kind),
        ForceTargetBlocksAllAttackers = 42 => combat_assignment_contract(kind),
        ReassignSpellTarget = 90 => reassign_spell_target_contract(),
        AttachTargetToTarget = 91 => attach_target_contract(),
        CombatTargetPaymentChoice = 92 => combat_target_payment_contract(),
        CreateLifePaidManaPermission = 43 => life_paid_mana_permission_contract(),
        CreateRuleEffect = 88 => captured_rule_contract(),
        DiscardHand = 45 => discard_hand_contract(kind),
        ChangeObjectOwner = 46 => object_owner_contract(),
        MayRemoveSourceCountersGainLife = 47 => decision_contract::contract(kind),
        MayMoveObject = 48 => decision_contract::contract(kind),
        CreateDyingCreatureExileReplacement = 50 => effect_action_contract::contract(kind),
        GainLifeEqualToDamageDealtBoundedByRecipient = 51 => effect_action_contract::contract(kind),
        ChooseAndDestroyOneObject = 52 => decision_contract::contract(kind),
        MoveAttachedObject = 53 => effect_action_contract::contract(kind),
        RelocateAttachedObjectWithTapState = 104 => effect_action_contract::contract(kind),
        MayAttachObject = 54 => decision_contract::contract(kind),
        MayCastCreatureCardFaceDown = 55 => decision_contract::contract(kind),
        EqualizeLandHandCreatureCounts = 56 => decision_contract::contract(kind),
        ForceLandManaAbilitiesAndTransferPool = 57 => decision_contract::contract(kind),
        MarkLandWithCounteredBasicLandType = 58 => effect_action_contract::contract(kind),
        CreateMarkedLandCounterCleanup = 59 => effect_action_contract::contract(kind),
        DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount = 60 => effect_action_contract::contract(kind),
        PartitionDefendersAndRestrictBlocks = 64 => decision_contract::contract(kind),
        CreateRandomPileBlockDeclarationReplacement = 65 => effect_action_contract::contract(kind),
        ControlPlayerToPlayChosenHandCard = 66 => decision_contract::contract(kind),
        SetObjectTappedIfDamageDealtToTarget = 68 => tapped_contract(kind),
        ResolveRandomBinaryOutcome = 70 => simple_action_contract(kind),
        ResolveCoinFlipLifeStakes = 112 => simple_action_contract(kind),
        ChangeCombatMembership = 89 => simple_action_contract(kind),
        DefineEntryCharacteristicsOption = 73 => define_entry_characteristics_option_contract(),
        ChooseEntryCharacteristics = 74 => entry_decision_contract(kind),
        ChooseEntryObjectInteger = 79 => entry_integer_decision_contract(),
        ChooseObjectInteger = 80 => object_integer_decision_contract(),
        DrawThenDiscardChosen = 75 => simple_action_contract(kind),
        LibraryTopChoiceAfterDraw = 105 => decision_contract::contract(kind),
        TargetHandDiscardByChooser = 106 => decision_contract::contract(kind),
        LoseLifeDiscardAndSacrificeFraction = 107 => decision_contract::contract(kind),
        DrawRevealDiscardUnlessCardTypes = 82 => simple_action_contract(kind),
        CreateDelayedTriggeredAbility = 77 => simple_action_contract(kind),
        PhaseOutUntilSourceLeaves = 78 => simple_action_contract(kind),
        MoveTargetsToRegionInChosenOrder = 81 => ordered_zone_contract(kind),
        ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps = 83 => simple_action_contract(kind),
        ConsultLibraryForNamedCard = 102 => simple_action_contract(kind),
        ReturnTargetAndOwnedAurasToOwnersHands = 103 => simple_action_contract(kind),
        DistributeCounters = 98 => effect_action_contract::contract(kind),
        /// The controller may have one object assign no combat damage this
        /// turn; declining leaves the rest of its resolution undone.
        MayCreateObjectCombatDamagePrevention = 99 => prevention_contract(kind),
        /// Destroys a set of permanents, then offers each destroyed permanent's
        /// controller a generic payment in place of the source's damage.
        PayOrTakeDamageForDestroyedObjects = 100 => decision_contract::contract(kind),
        /// Retains or releases objects linked to an exact source incarnation.
        ManageLinkedExile = 113 => simple_action_contract(kind),
        /// Exile the permanents of a set until the source leaves the
        /// battlefield, then return them together (CR 610.3 and 610.3d).
        ManageLinkedExileSet = 842 => simple_action_contract(kind),
        ManageMonarchExile = 843 => simple_action_contract(kind),
        /// Performs a typed random-card procedure on a player's hand.
        RandomHandProcedure = 114 => simple_action_contract(kind),
        /// Adds mana after applying the encoded production constraint.
        AddValidatedResource = 117 => simple_action_contract(kind),
        /// Creates one of the typed nonstandard damage-prevention effects.
        SpecialDamagePrevention = 118 => prevention_contract(kind),
        RepeatCoinFlipDamage = 119 => simple_action_contract(kind),
        DestructionPayment = 120 => decision_contract::contract(kind),
        ObjectSetZoneChange = 121 => object_set_zone_change_contract(kind),
        AnyPlayerMaySacrificePermanentsOrTakeDamage = 122 => decision_contract::contract(kind),
        InspectLibraryTop = 123 => simple_action_contract(kind),
        EachPlayerResourceSequence = 124 => decision_contract::each_player_resource_sequence(),
        CoinFlipTargetSacrifice = 125 => simple_action_contract(kind),
        RestrictObjectUntap = 126 => effect_action_contract::contract(kind),
        CounteredObjectRelocation = 127 => effect_action_contract::contract(kind),
        DamageControllerWhenSourceDestroyed = 128 => effect_action_contract::contract(kind),
        ThisTurnDrawnCardsLifeSettlement = 129 => decision_contract::contract(kind),
        TapTargetForManaValue = 130 => tap_target_for_mana_value_contract(),
        ProgramForObjectControllerSchedule = 132 => simple_action_contract(kind),
        /// Arms a delayed trigger only when this destruction actually moves its target.
        ArmDelayedTriggerAfterTargetDestruction = 133 => effect_action_contract::contract(kind),
        DealSacrificedPowerDamageAndExile = 134 => simple_action_contract(kind),
        InstallObjectDamagePrevention = 135 => prevention_contract(kind),
        InstallAttackingCreaturesWithoutFlyingDamagePrevention = 136 => prevention_contract(kind),
        AttachSourceToTarget = 137 => action_contract::attach_source_contract(),
        TurnSourceFaceUp = 138 => face_up_action_contract::contract(),
        TransformObject = 139 => effect_action_contract::contract(kind),
        Fight = 140 => effect_action_contract::contract(kind),
        Proliferate = 141 => effect_action_contract::contract(kind),
        Explore = 142 => explore_action_contract::contract(),
        Amass = 143 => effect_action_contract::contract(kind),
        MadnessChoice = 144 => decision_contract::contract(kind),
        Connive = 145 => connive_contract::contract(),
        SubsetPhaseOut = 146 => connive_plan_contract::contract(),
        ManifestCards = 147 => effect_action_contract::contract(kind),
        CompleteManifestDread = 1208 => effect_action_contract::contract(kind),
        Unearth = 148 => effect_action_contract::contract(kind),
        PrepareObject = 149 => effect_action_contract::contract(kind),
        IncreaseSpeed = 150 => simple_action_contract(kind),
        /// Decrease a player's speed by an amount, subject to a lower bound.
        ReduceSpeed = 1202 => simple_action_contract(kind),
        Cascade = 151 => cascade_contract::contract(),
        PlotCard = 152 => effect_action_contract::contract(kind),
        PlotLibraryTop = 153 => effect_action_contract::contract(kind),
        AdvanceClassLevel = 154 => effect_action_contract::contract(kind),
        Monstrosity = 155 => effect_action_contract::contract(kind),
        TokenCreationAttached = 156 => effect_action_contract::contract(kind),
        ExertObject = 157 => effect_action_contract::contract(kind),
        Earthbend = 158 => effect_action_contract::contract(kind),
        ZoneMoveWithTapState = 159 => effect_action_contract::contract(kind),
        PutTappedAttacking = 160 => effect_action_contract::contract(kind),
        MergeMutatingSpell = 161 => mutate_action::contract(),
        Incubate = 162 => effect_action_contract::contract(kind),
        ReboundChoice = 163 => effect_action_contract::contract(kind),
        // The captured stack object may be a spell or an ability; tag 164 is unchanged.
        CopyStackObject = 164 => effect_action_contract::contract(kind),
        /// One copy of a spell or ability for each new target (CR 707.10d):
        /// the object, who controls the copies and whether every legal
        /// recipient gets one; then the named recipients and the exceptions.
        CopyStackObjectForEach = 672 => effect_action_contract::contract(kind),
        CopyResolvingSpell = 673 => effect_action_contract::contract(kind),
        /// Demonstrate (rule 702.144a): a copy of the spell for its
        /// controller, then one for an opponent of that player.
        DemonstrateCopy = 987 => effect_action_contract::contract(kind),
        SearchBasicLandToBattlefield = 165 => effect_action_contract::contract(kind),
        Ascend = 166 => ascend_action_contract::contract(),
        Populate = 167 => effect_action_contract::contract(kind),
        PhaseOutAttachedObjectUntilNextUntap = 168 => effect_action_contract::contract(kind),
        PositionAttachedObjectInLibrary = 169 => effect_action_contract::contract(kind),
        ProduceColoredMana = 170 => effect_action_contract::contract(kind),
        WarpExileSource = 172 => crate::warp_action::contract(),
        TurnSourceFaceUpWithPlusOneCounter = 173 => face_up_action_contract::contract(),
        BecomeSaddled = 174 => effect_action_contract::contract(kind),
        ManifestFromInspectedLibraryTop = 175 => effect_action_contract::contract(kind),
        Clash = 176 => crate::clash_action_contract::contract(),
        Discover = 177 => discover_contract::contract(),
        /// Discover and retain the result for dependent instructions (701.57c).
        DiscoverWithResult = 1263 => discover_contract::recording(),
        WaterbendOrDiscard = 178 => crate::waterbend_action_contract::contract(),
        PerformBlight = 179 => effect_action_contract::contract(kind),
        ProducePhaseMana = 180 => crate::phase_mana_contract::contract(),
        Backup = 181 => backup_action_contract::contract(),
        VentureIntoDungeon = 182 => effect_action_contract::contract(kind),
        PayResourceOrLoseLife = 184 => crate::resource_payment::contract(),
        RevealedDraw = 185 => simple_action_contract(kind),
        Exploit = 186 => crate::exploit_action_contract::contract(),
        FlipObject = 187 => effect_action_contract::status_change(),
        OfferAttackingCopiesForOtherOpponents = 188 => crate::attacking_copy_action_contract::contract(),
        RegionCardSelection = 189 => crate::region_card_move_contract::contract(),
        ReturnCraftedSource = 190 => crate::craft_action_contract::contract(kind),
        /// Returns a transforming card from its owner's graveyard with its back face up.
        ReturnCardTransformed = 303 => crate::craft_action_contract::transformed_return(),
        Bolster = 191 => crate::bolster_contract::contract(),
        PairObjects = 192 => crate::soulbond_action_contract::contract(),
        TokenCopyWithKeywordException = 193 => crate::token_copy_action_contract::contract(),
        Devour = 195 => effect_action_contract::contract(kind),
        Copy = 196 => crate::copy_object_contract::contract(),
        Renown = 197 => effect_action_contract::contract(kind),
        JobSelect = 198 => effect_action_contract::contract(kind),
        TokenCreationWithSourceAttachment = 199 => effect_action_contract::contract(kind),
        BecomeMonarch = 200 => crate::monarch_action_contract::contract(),
        SuspectObject = 201 => effect_action_contract::status_change(),
        ReanimateSuspectedObject = 202 => effect_action_contract::relocate_suspected(),
        RemoveSuspectedObject = 203 => effect_action_contract::status_change(),
        // Provisional tag: allocated by the next coordinated IR/catalog wave.
        ClearObjectStatus = 300 => ActionContract {
            inputs: &[ValueType::Target, ValueType::Int],
            ..effect_action_contract::status_change()
        },
        MeldObjects = 204 => meld_action_contract::contract(),
        DrainOpponentLife = 205 => effect_action_contract::drain_opponent_life(),
        DetachSource = 206 => crate::detach_source_contract::contract(),
        MiracleChoice = 207 => decision_contract::contract(kind),
        RevealHandDiscardByChooser = 208 => crate::hand_discard_action_contract::contract(),
        // Provisional allocation: review against the integrated action registry.
        RevealHandSpellDiscardByChooser = 293 => crate::hand_discard_action_contract::contract(),
        RoomDoorChange = 209 => room_action_contract::contract(),
        GrantEntryKeyword = 210 => effect_action_contract::contract(kind),
        GrantEntryAbility = 998 => effect_action_contract::contract(kind),
        CardCopyCast = 211 => crate::copy_card_action_contract::contract(),
        Awaken = 212 => effect_action_contract::contract(kind),
        EnergyCast = 213 => energy_cast_contract::contract(),
        CipherEncode = 214 => crate::cipher_action_contract::encode(),
        CipherCastCopy = 215 => crate::cipher_action_contract::cast_copy(),
        Embalm = 216 => effect_action_contract::contract(kind),
        Hideaway = 217 => crate::hideaway_contract::contract(),
        TakeExclusiveDesignation = 218 => crate::exclusive_designation_action_contract::contract(),
        VentureIntoUndercity = 219 => venture_action_contract::contract(),
        RevealCreatureWithCountersAndHexproof = 220 => crate::revealed_creature_action_contract::contract(),
        Airbend = 221 => crate::airbend_action_contract::contract(),
        TransferCounters = 222 => crate::counter_move_action_contract::transfer_contract(),
        Phasing = 223 => effect_action_contract::contract(kind),
        SolveCase = 224 => effect_action_contract::status_change(),
        HarnessObject = 1329 => effect_action_contract::status_change(),
        AttackingTokenBatchWithDelayedSacrifice = 225 => crate::attacking_tokens_contract::contract(),
        Riot = 226 => entry_integer_decision_contract(),
        Champion = 227 => effect_action_contract::champion(),
        RequireAttackAtPlayer = 228 => effect_action_contract::contract(kind),
        InstantiateCopy = 229 => crate::copy_object_contract::contract(),
        ReversibleAuraForm = 230 => crate::licid_action_contract::contract(),
        Tribute = 231 => tribute_action_contract::contract(),
        ConductBidding = 1345 => crate::bidding_action::contract(),
        ConductVote = 232 => crate::voting_action_contract::contract(),
        Haunt = 233 => effect_action_contract::haunt(),
        Recruit = 234 => recruit_contract::contract(),
        Amplify = 235 => crate::amplify_action_contract::contract(),
        // Tags 238-239 belonged to retired unpublished cloak drafts; do not reuse.
        Cloak = 240 => crate::cloak_action_contract::contract(),
        BindLibrarySelection = 291 => crate::object_selection_contract::library_search(),
        InspectObject = 292 => simple_action_contract(kind),
        /// Phase out each permanent of a set as one group (rule 702.26a).
        PhaseOutObjects = 665 => ActionContract {
            inputs: &[ValueType::ObjectSet],
            required_capabilities: &[],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 1,
        },
        /// Phase in each phased-out permanent of a set (rule 702.26c).
        PhaseInObjects = 1440 => ActionContract {
            inputs: &[ValueType::ObjectSet],
            required_capabilities: &[],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 1,
        },
        /// Turn each face-down exiled card of a set face up (rule 406.3).
        TurnExiledCardsFaceUp = 868 => ActionContract {
            inputs: &[ValueType::ObjectSet],
            required_capabilities: &[],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 1,
        },
        /// Give each exiled card of a set suspend (rule 702.62). The flag
        /// keeps the effect from a card that already has suspend.
        GainSuspend = 869 => ActionContract {
            inputs: &[ValueType::ObjectSet, ValueType::Bool],
            required_capabilities: &[],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 1,
        },
        /// Each exiled card of a set becomes plotted (rule 702.170c).
        PlotExiledCards = 870 => ActionContract {
            inputs: &[ValueType::ObjectSet],
            required_capabilities: &[],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 1,
        },
        /// Phase out a player's currently controlled permanents as one group.
        PhaseOutControlledPermanents = 301 => ActionContract {
            inputs: &[ValueType::Player],
            required_capabilities: &[],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 1,
        },
        ObjectSelection = 236 => crate::object_selection_contract::contract(),
        BatchSacrifice = 237 => crate::object_selection_contract::sacrifice(),
        InitializeDayAsEnters = 241 => crate::day_entry_action_contract::contract(),
        ReflexiveAttachedCreation = 242 => effect_action_contract::contract(kind),
        CasualtyLoyaltyCopy = 243 => effect_action_contract::contract(kind),
        CreationBatchWithDelayedEffect = 244 => crate::attacking_tokens_contract::batch_with_delayed_effect(),
        ShieldObjectFromChosenSource = 245 => prevention_contract(kind),
        PreventChosenSourceDamageToTarget = 246 => prevention_contract(kind),
        RedirectAttachedDamageToTarget = 247 => prevention_contract(kind),
        RemoveAllCountersFromObject = 248 => crate::remove_all_counters_action_contract::contract(),
        AttachmentContinuousEffect = 249 => effect_action_contract::contract(kind),
        AttachmentTapState = 250 => effect_action_contract::contract(kind),
        WinIfArtifactNameGroupAtLeast = 251 => effect_action_contract::contract(kind),
        DetachAttachedObject = 252 => crate::detach_attached_object_contract::contract(),
        TargetHandOptionalNonlandDiscardByChooser = 253 => decision_contract::contract(kind),
        CreateTokenWithAttachmentCounters = 254 => effect_action_contract::contract(kind),
        // Resolve one recipe from the linked subtype vocabulary (rules 111.3 and 607.2d).
        CreateTokensByChosenSubtype = 1305 => effect_action_contract::contract(kind),
        CreateTokensWithEntryCounters = 1080 => effect_action_contract::contract(kind),
        GraveyardAttachmentChoice = 255 => decision_action_contract::contract(kind),
        ReanimateTargetOnSourceHost = 256 => action_contract::return_target_attached_contract(),
        AuraReturn = 257 => effect_action_contract::contract(kind),
        BindReanimatedAura = 263 => action_contract::bind_reanimated_aura_contract(),
        ExileTopForPlay = 264 => ordered_zone_contract(kind),
        BatchOptionalSacrificeOrDamage = 265 => decision_contract::batch_optional_sacrifice_or_damage(),
        ChooseInspectedLibraryTopPlacement = 266 => ordered_zone_contract(kind),
        TransferChosenCounters = 267 => super::counter_move_action_contract::chosen_contract(),
        DuplicateDepartedCounters = 268 => super::counter_move_action_contract::duplicate_departed_contract(),
        // Rule 122.1: one more counter of each kind on a permanent or player.
        GiveAnotherOfEachCounter = 999 => super::counter_move_action_contract::another_of_each_contract(),
        PublicLibraryPileChoice = 269 => crate::library_pile_action::contract(),
        BoundedPlayerDraws = 275 => crate::bounded_draw_action::contract(),
        EmblemCreation = 270 => ActionContract {
            inputs: &[ValueType::Player, ValueType::Ability],
            required_capabilities: &[],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 1,
        },
        /// Retain the direction chosen by a resolving ability on its source (607.2d).
        RecordSourceDirection = 1311 => ActionContract {
            inputs: &[ValueType::Int],
            required_capabilities: &[Capability::ChoiceRecordProposal],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 1,
        },
        /// Damage can't be prevented for the rest of the turn (rule 615.12).
        ForbidDamagePreventionThisTurn = 750 => ActionContract {
            inputs: &[ValueType::Player],
            required_capabilities: &[],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 1,
        },
        /// The damage of the resolving spell can't be prevented (rule 615.12).
        ForbidOwnDamagePrevention = 834 => ActionContract {
            inputs: &[ValueType::Player],
            required_capabilities: &[],
            allowed_program_kinds: &[ProgramKind::Resolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 1,
        },
        ApplySourcePowerDamageToTarget = 271 => each_power_damage_contract(&[ValueType::TargetSet, ValueType::Target]),
        ApplyObjectPowerDamageToSelf = 272 => each_power_damage_contract(&[ValueType::ObjectSet]),
        ApplySourceAmountDamageToTarget = 1004 => each_power_damage_contract(&[ValueType::ObjectSet, ValueType::Target, ValueType::Int]),
        ApplySourceAmountDamageToController = 1500 => each_power_damage_contract(&[ValueType::ObjectSet, ValueType::Int]),
        AdjustExistingCounters = 273 => super::counter_move_action_contract::adjust_existing_contract(),
        /// Copy each distinct kind among the donors to one chosen recipient.
        DistributeCopiedCounterKinds = 1204 => super::counter_move_action_contract::copied_kinds_contract(),
        DistributeCountersAtResolution = 274 => super::counter_move_action_contract::distribution_contract(),
        /// The chooser names how many counters of each kind leave each holder
        /// (rule 608.2d), within a least and a most total.
        RemoveChosenCounters = 1090 => super::counter_move_action_contract::chosen_removal_contract(),
        /// The same choice, and each chosen counter goes to one permanent
        /// (rule 122.5).
        MoveChosenCounters = 1091 => super::counter_move_action_contract::chosen_move_contract(),
        /// Move chosen counters of one named kind, with the same per-holder choice.
        MoveChosenCountersOfKind = 1175 => super::counter_move_action_contract::chosen_move_of_kind_contract(),
        /// Choose how many counters of a named kind to move from one permanent
        /// to each member of an eligible set, sharing the donor's supply.
        DistributeMovedCounters = 1203 => super::counter_move_action_contract::distribute_moved_contract(),
        /// Choose a bounded total of one named kind to remove from holders.
        /// The committed removal contributes to `PERFORMED_COUNTERS_TAKEN_CAPTURE`.
        RemoveChosenCountersOfKind = 1176 => super::counter_move_action_contract::chosen_removal_of_kind_contract(),
        SimultaneousSacrifice = 276 => crate::object_selection_contract::simultaneous_sacrifice(),
        RequireSourceAttackAtRandomOpponent = 277 => effect_action_contract::contract(kind),
        InspectedLibraryCardToHand = 278 => ordered_zone_contract(kind),
        ExchangeLifeTotals = 279 => effect_action_contract::contract(kind),
        // Tag 280 belonged to the retired fixed coin batch; do not reuse.
        SampleUncalledCoinsPerObject = 282 => ActionContract {
            inputs: &[ValueType::ObjectSet, ValueType::Bool],
            required_capabilities: &[Capability::StateQuery, Capability::ZoneMoveProposal],
            allowed_program_kinds: &[ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 0,
        },
        PerpetualPowerToughness = 600 => crate::perpetual_action_contract::contract(kind),
        PerpetualKeyword = 601 => crate::perpetual_action_contract::contract(kind),
        PerpetualCost = 602 => crate::perpetual_action_contract::contract(kind),
        PerpetualCharacteristic = 603 => crate::perpetual_action_contract::contract(kind),
        ConjureCards = 604 => crate::conjure_action_contract::contract(),
        DoubleTeam = 608 => crate::conjure_action_contract::double_team(),
        /// Devour whose number is the count of creatures devoured (rule
        /// 702.82a).
        DevourPerDevoured = 863 => devour_action_contract::per_devoured(),
        /// A permanent turns face down (rule 708.2a).
        TurnFaceDown = 894 => effect_action_contract::contract(kind),
        /// Devour of a named quality: the incoming permanent, the counters
        /// for each permanent devoured and the quality.
        DevourNamed = 865 => devour_action_contract::named(),
        EntryExileCards = 1050 => devour_action_contract::exiled_cards(),
        /// An entry operation whose result changes how the permanent enters
        /// (rule 614.1c).
        EntryResult = 1028 => devour_action_contract::entry_result(),
        /// Counters that a permanent's "as turned face up" ability puts on
        /// it (rules 614.1e and 708.11).
        PutTurnedFaceUpCounters = 864 => face_up_action_contract::counters(),
        AttachAsTurnedFaceUp = 1140 => face_up_action_contract::attach(),
        /// What a player does with cards of their planar deck that an ability
        /// revealed (rules 701.31 and 901.3).
        PlanarDeckCards = 1141 => effect_action_contract::contract(kind),
        ConjureDuplicate = 609 => crate::conjure_action_contract::duplicate(),
        PerpetualAnyMana = 605 => crate::perpetual_action_contract::contract(kind),
        PerpetualSubtype = 606 => crate::perpetual_action_contract::contract(kind),
        PerpetualAbility = 607 => crate::perpetual_action_contract::contract(kind),
        // Tag 283 belonged to the retired one-card named conjure; do not reuse.
        // Tag 284 belonged to the retired linked coin series; do not reuse.
        PlaceRandomMissingCounter = 285 => effect_action_contract::contract(kind),
        /// "Repeat this process": the resolution goes back to the start of the
        /// program, which reads the state again (rule 608.2c). The program
        /// declares `REPEAT_COUNT_CAPTURE`, and `MAXIMUM_BOUNDED_ITEMS`
        /// bounds the repetitions.
        RepeatProcess = 625 => simple_action_contract(kind),
        /// "Repeat this process" with a number of passes (rule 608.2c). The
        /// input is the number of runs in all; the resolution goes back to the
        /// process until it has run that many times.
        RepeatProcessCapped = 966 => simple_action_contract(kind),
        /// Where a repeated process starts: a repeat goes back to here and not
        /// to the start of the program.
        ProcessStart = 967 => simple_action_contract(kind),
        PlaceTargetAtLibraryBottom = 286 => effect_action_contract::contract(kind),
        PlaceTargetInLibraryFromTop = 304 => effect_action_contract::contract(kind),
        MillUntilAndReanimate = 287 => ActionContract {
            inputs: &[ValueType::Target, ValueType::Int],
            required_capabilities: &[
                Capability::RegionQuery,
                Capability::StateQuery,
                Capability::ZoneMoveProposal,
            ],
            allowed_program_kinds: &[ProgramKind::Resolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 0,
        },
        ReorderLibraryObjects = 289 => ordered_zone_contract(kind),
        MillAllThenReturnEvenCreature = 290 => crate::milled_creature_action::contract(),
        OfferCraftedCreatureAttacking = 302 => crate::crafted_attacker_action_contract::contract(),
        WinGame = 305 => crate::game_action_contract::win(),
        ExchangeControl = 306 => crate::game_action_contract::exchange_control(),
        /// Each permanent goes to the player at its place in a list of players.
        PassControl = 1460 => crate::game_action_contract::pass_control(),
        SkipTurnPart = 307 => crate::game_action_contract::skip(),
        AddTurnPhases = 308 => crate::game_action_contract::add_phases(),
        /// CR 724.1.
        EndTheTurn = 730 => crate::game_action_contract::end_turn(),
        /// End the combat phase (rule 724.2).
        EndCombatPhase = 1501 => crate::game_action_contract::end_turn(),
        /// Phase in each phased-out creature that may phase in (rule 702.26).
        PhaseInCreatures = 1502 => crate::game_action_contract::end_turn(),
        RegisterTopExilePlayGrant = 288 => ActionContract {
            inputs: &[ValueType::Player],
            required_capabilities: &[Capability::ZoneMoveProposal],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 1,
        },
        /// A resolving spell exiles itself with a number of time counters.
        ExileResolvingSpell = 311 => crate::resolving_spell_exit::contract(kind),
        /// A resolving spell puts itself on the bottom of its owner's library.
        PutResolvingSpellOnLibraryBottom = 312 => crate::resolving_spell_exit::contract(kind),
        /// A resolving spell shuffles itself into its owner's library.
        ShuffleResolvingSpellIntoLibrary = 313 => crate::resolving_spell_exit::contract(kind),
        /// The resolving spell is exiled with counters of one kind.
        ExileResolvingSpellWithCounters = 1121 => crate::resolving_spell_exit::contract(kind),
        ElectEntryCost = 314 => entry_payment_contract(),
        ElectEntryObjects = 1000 => entry_objects_contract(),
        /// Players each choose objects of theirs; one later instruction acts
        /// on all chosen objects together (rule 608.2e).
        PlayersObjectSelection = 316 => crate::players_selection_contract::contract(),
        /// The Ring tempts a player (rules 701.54a-d). The set holds the
        /// creature that the player chose as Ring-bearer, or nothing.
        RingTemptation = 570 => ActionContract {
            inputs: &[ValueType::Player, ValueType::ObjectSet],
            required_capabilities: &[],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 1,
        },
        // Permanents become copies of one object for a duration (707).
        BecomeCopy = 317 => crate::become_copy_contract::contract(),
        /// Roll one die and capture its result (rule 706).
        RollDie = 318 => effect_action_contract::contract(kind),
        /// Roll a number of dice at once and capture the total of the
        /// results, how many are odd and how many differ (rule 706).
        RollDice = 866 => effect_action_contract::contract(kind),
        /// Roll a number of dice, ignore all but the highest result and
        /// capture that result (rules 706.2 and 706.6).
        RollKeepHighest = 1092 => effect_action_contract::contract(kind),
        /// Flip a number of coins and capture how many came up heads (rule 705).
        FlipCoins = 850 => effect_action_contract::contract(kind),
        FlipCalledCoins = 851 => effect_action_contract::contract(kind),
        FlipUntilLoss = 852 => effect_action_contract::contract(kind),
        MakeDayOrNight = 319 => effect_action_contract::contract(kind),
        /// A player planeswalks (rule 701.31) or chaos ensues (rule 311.7).
        PlanarAction = 992 => effect_action_contract::contract(kind),
        /// The controller gave a promised gift (CR 702.174a).
        RecordGivenGift = 993 => effect_action_contract::contract(kind),
        /// Attach each member of a set to one host (rule 701.3).
        AttachObjects = 320 => action_contract::attach_objects_contract(),
        /// Unattach each member of a set from what it is attached to (rule
        /// 701.3d).
        UnattachObjects = 1120 => action_contract::unattach_objects_contract(),
        /// Counter a spell and put its card somewhere else (rule 701.6a).
        CounterStackObjectTo = 321 => crate::counter_destination::contract(),
        SweepStackObjects = 1023 => crate::game_action_contract::sweep_stack(),
        /// One damage effect that a resolution creates (rules 614 and 615):
        /// prevention, redirection or a change of the amount.
        CreateDamageEffect = 410 => prevention_contract(kind),
        /// "If it would leave the battlefield, exile it instead" for one
        /// permanent that a resolution names (rules 614.1a and 614.6).
        CreateDepartureExileReplacement = 411 => effect_action_contract::contract(kind),
        /// Cast or play cards of a set while the ability resolves (rules 601.2
        /// and 608.2g). `OfferTerms` states what the offer permits.
        OfferPlays = 460 => ordered_zone_contract(kind),
        /// Record that the source took the once-each-turn action of the
        /// resolving ability (rule 603.2h).
        TakeAbilityAction = 480 => effect_action_contract::contract(kind),
        /// Create one token at a time, each as its own event, a computed
        /// number of times (rule 701.16a).
        CreateTokensSeparately = 420 => effect_action_contract::contract(kind),
        /// Put one object onto the battlefield tapped under a player, who
        /// chooses what the creature attacks as it enters (rule 508.4).
        PutAttackingWithChoice = 495 => effect_action_contract::contract(kind),
        /// Put one object onto the battlefield tapped under a player and
        /// attacking the player whom the effect names. A player who is no
        /// defending player leaves it out of combat (rule 508.4a).
        PutAttackingPlayer = 706 => effect_action_contract::contract(kind),
        /// New targets for a spell or ability on the stack (CR 115.7): the
        /// object, who chooses and the rule, then the named new target.
        RetargetStackObject = 670 => retarget_stack_object_contract(),
        CreateCopiesForEachOpponent = 671 => crate::attacking_tokens_contract::copies_for_each_opponent(),
        /// Which counters a permanent enters with (CR 122.1b).
        ChooseEntryCounters = 650 => entry_counter_choice_contract(),
        /// Choose a source of damage, with the properties it must have (rules
        /// 609.7a and 609.7b). The chosen object is captured.
        ChooseDamageSource = 651 => prevention_contract(kind),
        /// Put a set of cards onto the battlefield together, attached to one
        /// permanent (rules 301.5e, 303.4h and 303.4i).
        AttachedEntry = 913 => effect_action_contract::contract(kind),
        /// As `AttachedEntry`, but each card is attached to one permanent of a
        /// set, which its controller chooses as it enters (rule 303.4f).
        AttachedEntryAmongSet = 1001 => effect_action_contract::contract(kind),
        /// Move the resolving spell now, in place of its move to the graveyard
        /// (rule 608.2n). The operand is a `SpellExitZone` tag.
        MoveResolvingSpell = 914 => effect_action_contract::contract(kind),
        /// Put a set of cards onto the battlefield together, some of them
        /// tapped or with counters (rule 614.12).
        ConditionalEntry = 915 => effect_action_contract::contract(kind),
        /// A card becomes its specialized version of a color, or with color
        /// -1 it unspecializes. The change is perpetual.
        Specialize = 1040 => effect_action_contract::contract(kind),
        OpenAttraction = 1041 => effect_action_contract::contract(kind),
    }
}

const fn each_power_damage_contract(inputs: &'static [ValueType]) -> ActionContract {
    ActionContract {
        inputs,
        required_capabilities: &[Capability::DamageProposal],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}

pub const LINKED_EXILE_RETAIN_TARGET: i64 =
    crate::LinkedExileProcedureKind::RetainTarget.tag() as i64;
pub const LINKED_EXILE_RETAIN_WITH_AURAS: i64 =
    crate::LinkedExileProcedureKind::RetainTargetAndAurasUntilSourceLeavesOrUntaps.tag() as i64;
pub const LINKED_EXILE_SACRIFICE_AND_RETURN: i64 =
    crate::LinkedExileProcedureKind::SacrificeSourceAndReturn.tag() as i64;
pub const LINKED_EXILE_UNTIL_SOURCE_LEAVES: i64 =
    crate::LinkedExileProcedureKind::UntilSourceLeaves.tag() as i64;
pub const RANDOM_HAND_DISCARD_CREATURE: i64 =
    crate::RandomHandProcedureKind::RevealAndDiscardRandomCreature.tag() as i64;
pub const RANDOM_HAND_CONDITIONAL_LIFE: i64 =
    crate::RandomHandProcedureKind::RevealRandomCardForConditionalLife.tag() as i64;
pub const RANDOM_HAND_OWNERSHIP_EXCHANGE: i64 =
    crate::RandomHandProcedureKind::RevealRandomCardAndExchangeOwnership.tag() as i64;
pub const RESOURCE_VALIDATION_NONE: i64 = 0;
pub const RESOURCE_VALIDATION_OPPONENT_LAND: i64 = LandManaScope::Opponent as i64;
/// The mana of this action can be of any combination of the colors that the
/// ability offers. The activation names the combination (rule 605.3b).
pub const RESOURCE_VALIDATION_COMBINATION: i64 = 4;

/// Land sets available to a validated mana production program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum LandManaScope {
    Opponent = 1,
    Controller = 2,
    ControllerBasic = 3,
    /// `RESOURCE_VALIDATION_COMBINATION` is 4 in the same operand.
    ControllerGate = 5,
}

impl LandManaScope {
    #[must_use]
    pub const fn from_operand(value: i64) -> Option<Self> {
        match value {
            1 => Some(Self::Opponent),
            2 => Some(Self::Controller),
            3 => Some(Self::ControllerBasic),
            5 => Some(Self::ControllerGate),
            _ => None,
        }
    }
}
pub const SPECIAL_PREVENTION_CHOSEN_SOURCE_HALF: i64 = 1;
pub const SPECIAL_PREVENTION_FLYING_CREATURES: i64 = 2;
pub const EACH_PLAYER_RESOURCE_FRACTIONAL_LOSS: i64 =
    crate::ResourceSequenceMode::FractionalLoss.tag() as i64;
pub const EACH_PLAYER_RESOURCE_OPTIONAL_DISCARD_DAMAGE: i64 =
    crate::ResourceSequenceMode::OptionalDiscardThenDamage.tag() as i64;
pub const EACH_PLAYER_RESOURCE_COORDINATED_LAND_SELECTION: i64 =
    crate::ResourceSequenceMode::CoordinatedTapAndLandDestruction.tag() as i64;
pub const EACH_PLAYER_RESOURCE_PUT_PERMANENT_FROM_HAND: i64 =
    crate::ResourceSequenceMode::EachPlayerMayPutPermanentFromHand.tag() as i64;

pub use super::contribution_kind::ContributionKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionVisibility {
    Public,
    ControllerPrivate,
    RulesAuthority,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionSuspension {
    Never,
    TypedContinuation,
    TypedContinuationWithCaptures(&'static [CaptureSpec]),
}

pub type ActionContract = ActionContractIr<ActionKind>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionContractIr<A: 'static> {
    pub inputs: &'static [ValueType],
    pub required_capabilities: &'static [CapabilityIr<A>],
    pub allowed_program_kinds: &'static [ProgramKind],
    pub visibility: ActionVisibility,
    pub suspension: ActionSuspension,
    pub base_work: u64,
    pub per_item_work: u64,
}

type ActionContractParts = (
    &'static [ValueType],
    &'static [Capability],
    &'static [ProgramKind],
    ActionVisibility,
    ActionSuspension,
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DecisionKind {
    ChooseOne,
    ChooseMany,
    Order,
    Divide,
    NameValue,
    NameCard,
    Color,
    Boolean,
    BasicLandType,
    CreatureType,
    LandType,
    /// One of the nine card types of a deck (rules 205.2a and 300.1).
    CardType,
    CounterKind,
    Branch,
    /// A player of the game, named by the chooser (rule 608.2d).
    Player,
    /// A player of the game that the game draws at random. No one decides.
    PlayerAtRandom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IterationAuthority {
    FiniteCollection,
    MonotonicMeasure,
    PlayerShortcut,
    GameLoopResolver,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IntegerComparison {
    Equal,
    NotEqual,
    LessThan,
    LessThanOrEqual,
    GreaterThan,
    GreaterThanOrEqual,
}

impl IntegerComparison {
    pub const ALL: [Self; 6] = [
        Self::Equal,
        Self::NotEqual,
        Self::LessThan,
        Self::LessThanOrEqual,
        Self::GreaterThan,
        Self::GreaterThanOrEqual,
    ];

    #[must_use]
    pub const fn holds(self, left: i64, right: i64) -> bool {
        match self {
            Self::Equal => left == right,
            Self::NotEqual => left != right,
            Self::LessThan => left < right,
            Self::LessThanOrEqual => left <= right,
            Self::GreaterThan => left > right,
            Self::GreaterThanOrEqual => left >= right,
        }
    }

    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Equal => 1,
            Self::NotEqual => 2,
            Self::LessThan => 3,
            Self::LessThanOrEqual => 4,
            Self::GreaterThan => 5,
            Self::GreaterThanOrEqual => 6,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Equal),
            2 => Some(Self::NotEqual),
            3 => Some(Self::LessThan),
            4 => Some(Self::LessThanOrEqual),
            5 => Some(Self::GreaterThan),
            6 => Some(Self::GreaterThanOrEqual),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IntegerDivisionRounding {
    TowardZero,
    Floor,
    Ceiling,
}

impl IntegerDivisionRounding {
    pub const ALL: [Self; 3] = [Self::TowardZero, Self::Floor, Self::Ceiling];

    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::TowardZero => 1,
            Self::Floor => 2,
            Self::Ceiling => 3,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::TowardZero),
            2 => Some(Self::Floor),
            3 => Some(Self::Ceiling),
            _ => None,
        }
    }
}

/// A number function that no other operation states. Each is pure: it reads
/// its inputs and no state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IntegerFunction {
    /// The first input raised to the second, which is not negative.
    Power,
    /// Whether the input is a prime number. The result is a Boolean.
    IsPrime,
    /// The second input when the Boolean first input is true, else the third.
    Choose,
}

/// The largest number whose primality the engine tests. It bounds the trial
/// divisions of one operation by its square root.
pub const MAXIMUM_PRIME_TEST: i64 = 1_000_000;

impl IntegerFunction {
    pub const ALL: [Self; 3] = [Self::Power, Self::IsPrime, Self::Choose];

    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Power => 1,
            Self::IsPrime => 2,
            Self::Choose => 3,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Power),
            2 => Some(Self::IsPrime),
            3 => Some(Self::Choose),
            _ => None,
        }
    }

    #[must_use]
    pub const fn input_types(self) -> &'static [ValueType] {
        match self {
            Self::Power => &[ValueType::Int, ValueType::Int],
            Self::IsPrime => &[ValueType::Int],
            Self::Choose => &[ValueType::Bool, ValueType::Int, ValueType::Int],
        }
    }

    #[must_use]
    pub const fn result_type(self) -> ValueType {
        match self {
            Self::Power | Self::Choose => ValueType::Int,
            Self::IsPrime => ValueType::Bool,
        }
    }
}

/// Magic's existing query vocabulary on the shared instruction representation.
pub type Operation = OperationIr<QueryKind>;
pub type Program = ProgramIr<QueryKind>;

#[path = "resource_sequence_program.rs"]
mod resource_sequence_program;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationIr<Q, A = ActionKind, C = ContributionKind> {
    ConstInt {
        out: Register,
        value: i64,
    },
    ConstBool {
        out: Register,
        value: bool,
    },
    ConstDuration {
        out: Register,
        value: DurationKind,
    },
    ConstScheduleBoundary {
        out: Register,
        value: ScheduleBoundaryKind,
    },
    ConstVoteDomain {
        out: Register,
        value: crate::VoteDomain,
    },
    ConstEntryValueDomain {
        out: Register,
        value: crate::EntryValueKind,
    },
    ConstCapturedRule {
        out: Register,
        value: crate::CapturedRuleKind,
    },
    ConstCombatMembership {
        out: Register,
        value: crate::CombatMembershipKind,
    },
    AsObjectSet {
        out: Register,
        input: Register,
    },
    ConstSubtype {
        out: Register,
        value: String,
    },
    LoadCapture {
        out: Register,
        capture_tag: u16,
    },
    Query {
        out: Register,
        kind: Q,
        inputs: Vec<Register>,
    },
    ResolveRegion {
        out: Register,
        kind: RegionKind,
        owner: Option<Register>,
    },
    Select {
        out: Register,
        selector: SelectorKind,
        inputs: Vec<Register>,
        maximum: u16,
    },
    /// Keep the members of `objects` that satisfy `predicate`, in order.
    /// Each member is visited once; `maximum` bounds `objects`.
    SelectMatching {
        out: Register,
        objects: Register,
        predicate: ObjectPredicate,
        inputs: Vec<Register>,
        maximum: u16,
    },
    /// Keep the members of `objects` that would satisfy `predicate` as
    /// permanents if they entered the battlefield together (rule 614.12), in
    /// order. `maximum` bounds `objects`.
    SelectEntering {
        out: Register,
        objects: Register,
        predicate: ObjectPredicate,
        inputs: Vec<Register>,
        maximum: u16,
        /// Each card is read under its owner's control, and otherwise under
        /// the control of the ability's controller.
        owners_control: bool,
    },
    /// Count the moves of objects in this turn's rules history that `moves`
    /// reads and that satisfy `predicate`. One pass over the facts of the turn.
    CountMoves {
        out: Register,
        moves: crate::HistoryMoveQuery,
        predicate: Option<ObjectPredicate>,
        inputs: Vec<Register>,
    },
    /// Reduce a bounded object set once, without producing an intermediate set.
    AggregateObjects {
        out: Register,
        objects: Register,
        measure: ObjectMeasure,
        reduction: ObjectReduction,
        maximum: u16,
    },
    ValidateTarget {
        target: Register,
        target_spec: u32,
    },
    CalculateCost {
        out: Register,
        base: Register,
        payer: Register,
    },
    /// Ask `payer` to pay one mana cost. `out` receives whether it was paid
    /// (rule 118.12).
    PayCost {
        out: Register,
        cost: crate::ManaCostOperand,
        payer: Register,
    },
    Choose {
        out: Register,
        player: Register,
        options: Register,
        kind: DecisionKind,
        continuation_slot: u16,
        maximum: u16,
    },
    Capture {
        capture_tag: u16,
        value: Register,
    },
    CheckedSubtractFloorZero {
        out: Register,
        left: Register,
        right: Register,
    },
    CheckedAdd {
        out: Register,
        left: Register,
        right: Register,
    },
    CheckedSubtract {
        out: Register,
        left: Register,
        right: Register,
    },
    CompareInt {
        out: Register,
        left: Register,
        right: Register,
        comparison: IntegerComparison,
    },
    CheckedDivide {
        out: Register,
        dividend: Register,
        divisor: Register,
        rounding: IntegerDivisionRounding,
    },
    CheckedNegate {
        out: Register,
        input: Register,
    },
    CheckedMultiply {
        out: Register,
        left: Register,
        right: Register,
    },
    IntegerFunction {
        out: Register,
        function: IntegerFunction,
        inputs: Vec<Register>,
    },
    /// Converts an addressable player or live object into the common target
    /// reference value. This conversion does not perform rules targeting;
    /// `ValidateTarget` remains the sole targeting-legality operation.
    AsTarget {
        out: Register,
        input: Register,
    },
    ProposeEvent {
        kind: ProposalKind,
        inputs: Vec<Register>,
    },
    /// Proposes an event and exposes its resolved result to later operations.
    /// Result-bearing proposals are evaluated in order by the runtime.
    ProposeEventWithResult {
        out: Register,
        kind: ProposalKind,
        inputs: Vec<Register>,
    },
    /// Proposes one zone move and evaluates the bounded nested proposal block
    /// only when that object reaches the requested region after replacement.
    ProposeZoneMoveThen {
        inputs: Vec<Register>,
        operations: Vec<Self>,
    },
    ReplaceDamage {
        proposal: Register,
        new_amount: Register,
    },
    NativeCall {
        operation_id: u32,
        inputs: Vec<Register>,
        output: Option<Register>,
        item_bound: u16,
    },
    ApplyAction {
        kind: A,
        inputs: Vec<Register>,
        continuation_slot: Option<u16>,
        item_bound: u16,
    },
    EmitContribution {
        kind: C,
        inputs: Vec<Register>,
    },
    /// Adjust the generic mana of each spell that satisfies `predicate`, as
    /// it is cast (rule 601.2f). No predicate accepts every spell. `inputs`
    /// hold the subtype words the predicate reads.
    EmitSpellCostAdjustment {
        payer: crate::SpellCostPayer,
        predicate: Option<ObjectPredicate>,
        inputs: Vec<Register>,
        amount: u32,
        increase: bool,
    },
    /// Change a spell (rule 611.2). With `next`, the first of `inputs` is
    /// the player, and the changes wait for the next spell that player casts
    /// and `next` describes; the other inputs are the subtype words that its
    /// predicate reads. Without `next`, the only input is the spell.
    ChangeSpell {
        inputs: Vec<Register>,
        next: Option<crate::NextSpell>,
        changes: Vec<crate::SpellChange>,
    },
    /// Permit the player to play cards from a zone (rules 116.2a and
    /// 601.3). `predicate` accepts a card by the characteristics of the face
    /// that is played; no predicate accepts every card. `inputs` hold the
    /// subtype words the predicate reads. A static library cast may
    /// additionally bind its source object after the words (rule 607.2d).
    EmitPlayPermission {
        permission: crate::PlayPermission,
        predicate: Option<ObjectPredicate>,
        inputs: Vec<Register>,
    },
    /// Protection from each source that satisfies `quality`, for the
    /// permanent that receives this contribution (rule 702.16a). `inputs`
    /// hold the subtype words the quality reads.
    EmitProtection {
        quality: ObjectPredicate,
        inputs: Vec<Register>,
    },
    /// A prohibition of one act (rule 101.2). `predicate` describes the
    /// spells or the blockers that it covers, and `inputs` hold the subtype
    /// words that the predicate reads.
    EmitProhibition {
        act: crate::ProhibitedAct,
        predicate: Option<ObjectPredicate>,
        inputs: Vec<Register>,
    },
    /// A change of damage before it is dealt (rules 614.1a and 615.1). The
    /// inputs of its predicates hold subtype words and the parameters that
    /// bind the controller and the source.
    EmitDamageRule {
        rule: Box<crate::DamageRule<Register>>,
    },
    EmitRestriction {
        kind: RestrictionKind,
        inputs: Vec<Register>,
    },
    /// An object that `predicate` accepts, and that would be put into a
    /// graveyard, is exiled instead (rules 614.1a and 614.12a). The predicate
    /// reads the object as it is before the move; no predicate accepts every
    /// object. `inputs` hold subtype words and the parameters that bind the
    /// controller and the source.
    EmitGraveyardExile {
        predicate: Option<ObjectPredicate>,
        inputs: Vec<Register>,
        /// Only a card moves: not a token and not a copy of a spell.
        cards_only: bool,
        /// Only a move from the battlefield is replaced.
        from_battlefield: bool,
        /// The counters that the object has as it arrives in exile (rule
        /// 122.6).
        counters: Option<(crate::CounterKind, u8)>,
    },
    If {
        condition: Register,
        then_operations: Vec<Self>,
        else_operations: Vec<Self>,
    },
    ForEach {
        collection: Register,
        item: Register,
        maximum: u16,
        authority: IterationAuthority,
        operations: Vec<Self>,
    },
    /// Evaluates a bounded block of homogeneous zone-move, damage, counter-change, life-change or
    /// token creation proposals
    /// as one simultaneous event batch. Data and control flow may be nested,
    /// but other externally visible effects cannot be mixed into the batch.
    /// The nonzero aggregate bound may combine separately bounded collections.
    Simultaneous {
        maximum: u16,
        operations: Vec<Self>,
    },
    Return,
    Fail {
        code: u16,
    },
    /// `player` chooses one card that they own outside the game and that
    /// satisfies `predicate` (rule 400.11), or one card of `also`, and puts
    /// it into their hand, or on top of their library with `top_of_library`.
    /// With `reveal` they show the card. With no such card, nothing happens.
    /// One pass over the pool.
    ChooseOutsideCard {
        player: Register,
        predicate: ObjectPredicate,
        inputs: Vec<Register>,
        also: Option<Register>,
        top_of_library: bool,
        reveal: bool,
        continuation_slot: u16,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramIr<Q, A = ActionKind, C = ContributionKind> {
    pub version: u16,
    pub continuation_version: u16,
    pub kind: ProgramKind,
    pub parameters: Vec<Register>,
    pub captures: Vec<CaptureSpec>,
    pub required_capabilities: BTreeSet<CapabilityIr<A>>,
    pub operations: Vec<OperationIr<Q, A, C>>,
}

#[cfg(test)]
#[path = "model_kind_tag_tests.rs"]
mod integrated_kind_tag_tests;
