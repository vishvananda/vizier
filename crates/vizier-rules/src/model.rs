use crate::ascend_action_contract;
#[path = "devour_action_contract.rs"]
mod devour_action_contract;
#[path = "tribute_action_contract.rs"]
mod tribute_action_contract;
use std::collections::BTreeSet;

use crate::{DurationKind, ScheduleBoundaryKind};

pub use action_contract::RevealedDrawDisposition;

#[path = "model_action_contract.rs"]
mod action_contract;
#[cfg(test)]
#[path = "model_reattach_trigger_action_contract_tests.rs"]
mod reattach_trigger_action_contract_tests;
use action_contract::{
    attach_target_contract, captured_rule_contract, combat_assignment_contract,
    combat_target_payment_contract, copy_decision_contract, counter_payment_contract,
    define_entry_characteristics_option_contract, discard_hand_contract,
    each_player_damage_payment_contract, entry_decision_contract, entry_integer_decision_contract,
    life_paid_mana_permission_contract, move_hands_to_libraries_contract,
    object_integer_decision_contract, object_owner_contract, object_set_zone_change_contract,
    optional_player_int_contract, ordered_zone_contract, prevention_contract,
    public_decision_contract, reassign_spell_target_contract, simple_action_contract,
    tap_target_for_mana_value_contract, tapped_contract, target_player_mana_contract,
    unpreventable_creature_damage_contract,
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
#[path = "model_selector.rs"]
mod selector;
#[path = "model_action_venture_contract.rs"]
pub(crate) mod venture_action_contract;
use decision_action_contract as decision_contract;
pub use selector::{
    CARD_NAME_HASH_WORDS, CardProperty, MAXIMUM_MANA_VALUE_COMPARISONS, MAXIMUM_NAME_ALTERNATIVES,
    MAXIMUM_OBJECT_SUBSETS, MAXIMUM_SUBTYPE_ALTERNATIVES, ObjectRelationKind, RegionKind,
    SelectorKind,
};

pub const IR_VERSION: u16 = 139;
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
        /// Converts a live object target to an information reference to that incarnation.
        TargetObject = 61,
        ControlledCreaturesPowerAtLeastCount = 62,
        GiftWasPromised = 63,
        GiftRecipient = 64,
        /// Total damage dealt this turn to all opponents of the given player.
        OpponentsDamageThisTurn = 65,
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
        RegenerateObject = 7 => simple_action_contract(kind),
        CreateContinuousEffect = 8 => effect_action_contract::contract(kind),
        CreateReplacementEffect = 9 => effect_action_contract::contract(kind),
        ScheduleProgram = 10 => simple_action_contract(kind),
        ScheduleCancellableProgram = 76 => simple_action_contract(kind),
        GrantExtraTurn = 11 => simple_action_contract(kind),
        InspectHand = 12 => simple_action_contract(kind),
        RelocateObject = 95 => effect_action_contract::contract(kind),
        LoseGame = 13 => simple_action_contract(kind),
        SearchRegion = 14 => ordered_zone_contract(kind),
        RandomlyExileTopCards = 97 => ordered_zone_contract(kind),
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
        Unearth = 148 => effect_action_contract::contract(kind),
        PrepareObject = 149 => effect_action_contract::contract(kind),
        IncreaseSpeed = 150 => simple_action_contract(kind),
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
        SearchBasicLandToBattlefield = 165 => effect_action_contract::contract(kind),
        Ascend = 166 => ascend_action_contract::contract(),
        Populate = 167 => effect_action_contract::contract(kind),
        PhaseOutAttachedObjectUntilNextUntap = 168 => effect_action_contract::contract(kind),
        PositionAttachedObjectInLibrary = 169 => effect_action_contract::contract(kind),
        ProduceColoredMana = 170 => effect_action_contract::contract(kind),
        DeferSpellAbility = 171 => effect_action_contract::contract(kind),
        WarpExileSource = 172 => crate::warp_action::contract(),
        TurnSourceFaceUpWithPlusOneCounter = 173 => face_up_action_contract::contract(),
        BecomeSaddled = 174 => effect_action_contract::contract(kind),
        ManifestFromInspectedLibraryTop = 175 => effect_action_contract::contract(kind),
        Clash = 176 => crate::clash_action_contract::contract(),
        Discover = 177 => discover_contract::contract(),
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
        Bolster = 191 => crate::bolster_contract::contract(),
        PairObjects = 192 => crate::soulbond_action_contract::contract(),
        TokenCopyWithKeywordException = 193 => crate::token_copy_action_contract::contract(),
        LearnLesson = 194 => crate::learn_action_contract::contract(),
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
        TransferCounters = 222 => crate::counter_move_action_contract::contract(),
        Phasing = 223 => effect_action_contract::contract(kind),
        SolveCase = 224 => effect_action_contract::status_change(),
        AttackingTokenBatchWithDelayedSacrifice = 225 => crate::attacking_tokens_contract::contract(),
        Riot = 226 => entry_integer_decision_contract(),
        Champion = 227 => effect_action_contract::champion(),
        RequireAttackAtPlayer = 228 => effect_action_contract::contract(kind),
        InstantiateCopy = 229 => crate::copy_object_contract::contract(),
        ReversibleAuraForm = 230 => crate::licid_action_contract::contract(),
        Tribute = 231 => tribute_action_contract::contract(),
        ConductVote = 232 => crate::voting_action_contract::contract(),
        Haunt = 233 => effect_action_contract::haunt(),
        Recruit = 234 => recruit_contract::contract(),
        Amplify = 235 => crate::amplify_action_contract::contract(),
        // Tags 238-239 belonged to retired unpublished cloak drafts; do not reuse.
        Cloak = 240 => crate::cloak_action_contract::contract(),
        BindLibrarySelection = 291 => crate::object_selection_contract::library_search(),
        InspectObject = 292 => simple_action_contract(kind),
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
        GraveyardAttachmentChoice = 255 => decision_action_contract::contract(kind),
        ReanimateTargetOnSourceHost = 256 => action_contract::return_target_attached_contract(),
        AuraReturn = 257 => effect_action_contract::contract(kind),
        BindReanimatedAura = 263 => action_contract::bind_reanimated_aura_contract(),
        ExileTopForPlay = 264 => ordered_zone_contract(kind),
        BatchOptionalSacrificeOrDamage = 265 => decision_contract::batch_optional_sacrifice_or_damage(),
        ChooseInspectedLibraryTopPlacement = 266 => ordered_zone_contract(kind),
        TransferChosenCounters = 267 => super::counter_move_action_contract::chosen_contract(),
        DuplicateDepartedCounters = 268 => super::counter_move_action_contract::duplicate_departed_contract(),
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
        ApplySourcePowerDamageToTarget = 271 => each_power_damage_contract(&[ValueType::TargetSet, ValueType::Target]),
        ApplyObjectPowerDamageToSelf = 272 => each_power_damage_contract(&[ValueType::ObjectSet]),
        AdjustExistingCounters = 273 => super::counter_move_action_contract::adjust_existing_contract(),
        DistributeCountersAtResolution = 274 => super::counter_move_action_contract::distribution_contract(),
        SimultaneousSacrifice = 276 => crate::object_selection_contract::simultaneous_sacrifice(),
        RequireSourceAttackAtRandomOpponent = 277 => effect_action_contract::contract(kind),
        InspectedLibraryCardToHand = 278 => ordered_zone_contract(kind),
        ExchangeLifeTotals = 279 => effect_action_contract::contract(kind),
        SampleFixedCoinBatch = 280 => simple_action_contract(kind),
        SampleUncalledCoinsPerObject = 282 => ActionContract {
            inputs: &[ValueType::ObjectSet, ValueType::Bool],
            required_capabilities: &[Capability::StateQuery, Capability::ZoneMoveProposal],
            allowed_program_kinds: &[ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 0,
        },
        ConjureNamedCardToHand = 283 => ActionContract {
            inputs: &[ValueType::Player, ValueType::Ability],
            required_capabilities: &[],
            allowed_program_kinds: &[ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 1,
        },
        /// Start a linked series that requests a call before each flip and ends on loss.
        StartCalledCoinSeries = 284 => ActionContract {
            inputs: &[ValueType::Ability],
            required_capabilities: &[],
            allowed_program_kinds: &[ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 0,
        },
        PlaceRandomMissingCounter = 285 => effect_action_contract::contract(kind),
        PlaceTargetAtLibraryBottom = 286 => effect_action_contract::contract(kind),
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
        RegisterTopExilePlayGrant = 288 => ActionContract {
            inputs: &[ValueType::Player],
            required_capabilities: &[Capability::ZoneMoveProposal],
            allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 1,
        },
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

/// Land sets available to a validated mana production program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum LandManaScope {
    Opponent = 1,
    Controller = 2,
    ControllerBasic = 3,
}

impl LandManaScope {
    #[must_use]
    pub const fn from_operand(value: i64) -> Option<Self> {
        match value {
            1 => Some(Self::Opponent),
            2 => Some(Self::Controller),
            3 => Some(Self::ControllerBasic),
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

tagged_kinds! {
    tag = u8;
    /// Rule-level meanings emitted by declarative static-restriction programs.
    ///
    /// Restrictions are distinct from characteristic contributions: they constrain
    /// legal actions, turn processing, or event handling without changing an
    /// object's derived characteristics. Each kind owns its exact operand schema.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum RestrictionKind {
        AdditionalBlockCapacity = 1,
        CantAttackUnlessDefenderControlsBasicLand = 2,
        CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast = 49,
        AttacksEachCombatIfAble = 3,
        CantBeBlockedByWalls = 4,
        CantBlockAttackerPowerAtLeast = 5,
        DoesNotUntapSource = 6,
        DoesNotUntapAttachedObject = 7,
        DoesNotUntapCreaturePowerAtLeast = 8,
        UntapMaximum = 9,
        PlayersSkipUntapSteps = 10,
        OptionalSkipTurnWhileTapped = 11,
        OptionalSkipDrawDuringDrawStep = 12,
        MaximumHandSize = 13,
        DiscardMayTopdeck = 14,
        CantLoseForLifeTotal = 15,
        ReplaceLifeGainWithDraw = 16,
        BlockableOnlyByWalls = 17,
        MustBeBlockedByAllAble = 18,
        CanAttackAsThoughNoDefender = 19,
        CanAttackAsThoughHaste = 20,
        CanAttackAsThoughHasteUnlessEnteredThisTurn = 53,
        UnlimitedLandPlays = 21,
        ManaSpendAs = 22,
        SpellCostIncrease = 23,
        SpellCostReduction = 63,
        ActivatedAbilityCostIncrease = 24,
        CounterBackedSelfPrevention = 25,
        RedirectUnblockedCombatDamageToSource = 26,
        DoesNotUntapPermanentTypeAndColor = 27,
        DoesNotUntapPermanentTypeAndBasicLandType = 46,
        DoesNotUntapCreatureWithoutKeyword = 47,
        DamageInterception = 28,
        CantBeBlockedByPermanentTypes = 29,
        LandwalkSubtype = 30,
        SubtypeDamageInterception = 31,
        MayChooseNotToUntapSource = 32,
        AuraAttachment = 33,
        ControllerChangeToOtherPlayer = 34,
        ActivatedAbilityCostModification = 35,
        CantBeTargetedByPermanentTypes = 36,
        CantCastSpellsOrPlayLandsFromOriginalExpansion = 37,
        PlayWithHandRevealed = 38,
        ReplaceDrawWithRevealTopCreature = 39,
        PlayersPlayWithHandsRevealed = 40,
        ReplaceDrawWithRevealDeniableForLife = 41,
        DamageSourceColorOverride = 42,
        CantAttackUnlessControllerSacrificesLand = 43,
        SpellSacrificeSwampPerBlackManaSymbol = 44,
        ActivatedAbilitySacrificeSwampPerBlackManaSymbol = 45,
        ReplaceUntapWithCounterRemoval = 48,
        CantBlockAttackerPowerAtLeastUnlessPaid = 50,
        CantAttackUnlessOtherCreaturesAttack = 51,
        CantBlockUnlessOtherCreaturesBlock = 52,
        /// A selected creature may be declared as an attacker only by itself.
        AttacksAlone = 54,
        CantBeBlockedByColors = 55,
        CantBeBlockedByKeyword = 56,
        CantAttack = 57,
        DoesNotUntapPermanentTypeAndKeyword = 58,
        CardTypeDamageInterception = 59,
        LandManaProduction = 60,
        CantAttackIfAttackedDuringControllersLastTurn = 61,
        CantCastSpellsWithPermanentType = 62,
        OptionalSkipDrawStepGainLife = 64,
        DoesNotUntapIfAttackedDuringControllersLastTurn = 65,
        PlayersCantPlayLands = 66,
        LandsCantEnterBattlefield = 67,
        CantBeTargetedBySpellsUnlessAttackedOrBlocked = 68,
        CantAttackUnlessControllerPays = 69,
        CantAttackUnlessControllerSacrificesBasicLands = 70,
        CantBlockAttackerColorPowerAtLeast = 71,
        SpellColoredCostIncrease = 72,
        CantBeTargetedByColor = 73,
        BlockableOnlyByWallsOrFlying = 74,
        BlockableOnlyByPermanentTypesOrColor = 75,
        OpponentsPermanentTypesEnterTapped = 76,
        CantBeBlockedByBlockerPowerAtLeast = 77,
        SnowLandwalkSubtype = 78,
        CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand = 79,
        PermanentsEnterTapped = 80,
        PermanentTypesEnterTapped = 81,
        SpellCantBeCountered = 82,
        OpponentsCantCastSpellsDuringControllersTurn = 83,
        LegendaryLandwalk = 84,
        NonbasicLandwalk = 85,
        SnowLandwalk = 86,
        TargetedActivatedAbilityCostModification = 87,
        SpellCostReductionWhenTargetingSource = 88,
        CanBlockAnyNumber = 89,
        MustBeBlockedByAllFlying = 90,
        MorphCostIncrease = 91,
        AffinityForPermanentType = 92,
        AffinityForSubtype = 93,
        AffinityForTokens = 94,
        CantBeBlocked = 95,
        LookAtLibraryTop = 96,
        CastLibraryTopSubtype = 97,
        SelfSpellCostReductionIfControllerAttacked = 98,
        CanBlockOnlyFlying = 99,
        CantBeBlockedByBlockerPowerAtMost = 100,
        CantActivateAbilities = 101,
        SplitSecond = 102,
        ExileSourceInsteadOfGraveyard = 103,
        SelfSpellCostReductionIfOpponentCounters = 104,
        PlayersCantCastSpells = 105,
        SelfSpellCostReductionIfBargained = 106,
        CollectEvidenceAlternativeCost = 107,
        AdditionalLandPlays = 108,
        OpponentsCantCastSpellsWithManaValueAtMost = 109,
        BeginGameOnBattlefield = 110,
        Teamwork = 111,
        CantBeBlockedByMoreThanOne = 112,
        InstantSorcerySpellCostReduction = 113,
        ProtectionFromArtifacts = 114,
        SelfSpellCostReductionPerControlledColor = 115,
        Dredge = 116,
        PlayLibraryTopTypes = 117,
        RevealLibraryTop = 118,
        AllowControllerIgnoreAttachedRestrictions = 119,
        Companion = 120,
        ControllerHasHexproof = 121,
        CantBeBlockedByLowerPower = 122,
        SelfSpellCostReductionPerPartyCreature = 123,
        MustBeBlockedIfAble = 124,
        SelfSpellCostReductionIfTargetsTappedCreature = 125,
        MayAssignCombatDamageAsUnblocked = 126,
        FlashWithCleanupSacrifice = 127,
        PlayLandsFromGraveyard = 128,
        SelfSpellCostReductionPerGraveyardCreature = 129,
        IncreaseLifeGain = 130,
        CantBeBlockedExceptByThreeOrMore = 131,
        PlayersCantGainLife = 132,
        AuraSacrificeForIndestructible = 133,
        CantBlockUnlessControllerPays = 134,
        OpponentsMustChooseFlagbearer = 135,
        CantAttackSourceController = 136,
        CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent = 137,
        AssignCombatDamageUsingToughness = 138,
        AttacksAttachedControllerEachCombatIfAble = 139,
        EnchantedCreatureWouldDieReturnToHand = 140,
        ExileInstantOrSorceryCardsInsteadOfGraveyard = 141,
        ControllerCreatureSpellsCantBeCountered = 142,
        NonmanaActivationCostReduction = 143,
        ProtectionFromInstants = 144,
        OwnTurnLimitedGraveyardPermanentCast = 145,
        // Provisional until the next coordinated catalog/IR release.
        DoubleDamageFromControlledOddManaSources = 146,
        SpellCostReductionForChosenCardType = 147,
    }
}

impl RestrictionKind {
    #[must_use]
    pub const fn inputs(self) -> &'static [ValueType] {
        match self {
            Self::NonmanaActivationCostReduction
            | Self::IncreaseLifeGain
            | Self::Dredge
            | Self::AllowControllerIgnoreAttachedRestrictions
            | Self::OpponentsCantCastSpellsWithManaValueAtMost
            | Self::OwnTurnLimitedGraveyardPermanentCast
            | Self::AdditionalBlockCapacity
            | Self::AdditionalLandPlays
            | Self::CantAttackUnlessDefenderControlsBasicLand
            | Self::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast
            | Self::CantBlockAttackerPowerAtLeast
            | Self::CantAttackUnlessOtherCreaturesAttack
            | Self::CantBlockUnlessOtherCreaturesBlock
            | Self::DoesNotUntapCreaturePowerAtLeast
            | Self::CounterBackedSelfPrevention
            | Self::CantBeBlockedByPermanentTypes
            | Self::CantBeBlockedByColors
            | Self::CantBeBlockedByKeyword
            | Self::CantCastSpellsOrPlayLandsFromOriginalExpansion
            | Self::ReplaceDrawWithRevealDeniableForLife
            | Self::DamageSourceColorOverride
            | Self::ReplaceUntapWithCounterRemoval
            | Self::LandManaProduction
            | Self::CantCastSpellsWithPermanentType
            | Self::Teamwork
            | Self::CollectEvidenceAlternativeCost
            | Self::SpellCostReduction
            | Self::InstantSorcerySpellCostReduction
            | Self::SelfSpellCostReductionPerGraveyardCreature
            | Self::SelfSpellCostReductionPerPartyCreature
            | Self::SelfSpellCostReductionPerControlledColor
            | Self::SelfSpellCostReductionIfBargained
            | Self::SelfSpellCostReductionIfControllerAttacked
            | Self::SelfSpellCostReductionIfTargetsTappedCreature
            | Self::SpellCostReductionForChosenCardType
            | Self::SpellCostReductionWhenTargetingSource
            | Self::MorphCostIncrease
            | Self::AffinityForPermanentType
            | Self::OptionalSkipDrawStepGainLife
            | Self::DoesNotUntapIfAttackedDuringControllersLastTurn
            | Self::CantBlockUnlessControllerPays
            | Self::CantAttackUnlessControllerPays
            | Self::CantBeBlockedByBlockerPowerAtLeast
            | Self::CantBeBlockedByBlockerPowerAtMost
            | Self::OpponentsPermanentTypesEnterTapped
            | Self::PermanentTypesEnterTapped
            | Self::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand => &[ValueType::Int],
            Self::CantBlockAttackerPowerAtLeastUnlessPaid
            | Self::CantBlockAttackerColorPowerAtLeast
            | Self::MaximumHandSize
            | Self::ManaSpendAs
            | Self::SpellCostIncrease
            | Self::DoesNotUntapPermanentTypeAndColor
            | Self::DoesNotUntapPermanentTypeAndBasicLandType
            | Self::DoesNotUntapCreatureWithoutKeyword
            | Self::DoesNotUntapPermanentTypeAndKeyword
            | Self::CantBeTargetedByPermanentTypes
            | Self::CantBeTargetedByColor
            | Self::BlockableOnlyByPermanentTypesOrColor
            | Self::CantAttackUnlessControllerSacrificesBasicLands => {
                &[ValueType::Int, ValueType::Int]
            }
            Self::LandwalkSubtype
            | Self::SnowLandwalkSubtype
            | Self::AffinityForSubtype
            | Self::CastLibraryTopSubtype => &[ValueType::Subtype],
            Self::Companion | Self::PlayLibraryTopTypes => &[ValueType::Int, ValueType::Int],
            Self::AuraAttachment => &[ValueType::Bool, ValueType::Bool],
            Self::DamageInterception | Self::CardTypeDamageInterception => &[
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
            Self::SubtypeDamageInterception => &[
                ValueType::Int,
                ValueType::Subtype,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
            Self::ActivatedAbilityCostModification => &[
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
            Self::TargetedActivatedAbilityCostModification => &[
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
            Self::SelfSpellCostReductionIfOpponentCounters
            | Self::SpellColoredCostIncrease
            | Self::UntapMaximum
            | Self::ActivatedAbilityCostIncrease => {
                &[ValueType::Int, ValueType::Int, ValueType::Int]
            }
            Self::MayAssignCombatDamageAsUnblocked
            | Self::AttacksEachCombatIfAble
            | Self::AssignCombatDamageUsingToughness
            | Self::AttacksAttachedControllerEachCombatIfAble
            | Self::CantBeBlocked
            | Self::CantBeBlockedByLowerPower
            | Self::CantBeBlockedExceptByThreeOrMore
            | Self::CantBeBlockedByMoreThanOne
            | Self::CantBeBlockedByWalls
            | Self::DoesNotUntapSource
            | Self::DoesNotUntapAttachedObject
            | Self::PlayersSkipUntapSteps
            | Self::OptionalSkipTurnWhileTapped
            | Self::OptionalSkipDrawDuringDrawStep
            | Self::DiscardMayTopdeck
            | Self::ControllerHasHexproof
            | Self::CantLoseForLifeTotal
            | Self::PlayersCantGainLife
            | Self::OpponentsMustChooseFlagbearer
            | Self::CantAttackSourceController
            | Self::ReplaceLifeGainWithDraw
            | Self::BlockableOnlyByWalls
            | Self::MustBeBlockedIfAble
            | Self::MustBeBlockedByAllAble
            | Self::CanAttackAsThoughNoDefender
            | Self::CanAttackAsThoughHaste
            | Self::CanAttackAsThoughHasteUnlessEnteredThisTurn
            | Self::RedirectUnblockedCombatDamageToSource
            | Self::UnlimitedLandPlays
            | Self::PlayLandsFromGraveyard
            | Self::MayChooseNotToUntapSource
            | Self::RevealLibraryTop
            | Self::LookAtLibraryTop
            | Self::BeginGameOnBattlefield
            | Self::PlayWithHandRevealed
            | Self::ReplaceDrawWithRevealTopCreature
            | Self::PlayersPlayWithHandsRevealed
            | Self::CantAttackUnlessControllerSacrificesLand
            | Self::ControllerChangeToOtherPlayer
            | Self::SpellSacrificeSwampPerBlackManaSymbol
            | Self::ActivatedAbilitySacrificeSwampPerBlackManaSymbol
            | Self::AttacksAlone
            | Self::PermanentsEnterTapped
            | Self::CantAttack
            | Self::CantAttackIfAttackedDuringControllersLastTurn
            | Self::PlayersCantPlayLands
            | Self::LandsCantEnterBattlefield
            | Self::LegendaryLandwalk
            | Self::NonbasicLandwalk
            | Self::SnowLandwalk
            | Self::CanBlockAnyNumber
            | Self::MustBeBlockedByAllFlying
            | Self::SplitSecond
            | Self::ExileSourceInsteadOfGraveyard
            | Self::ExileInstantOrSorceryCardsInsteadOfGraveyard
            | Self::FlashWithCleanupSacrifice
            | Self::SpellCantBeCountered
            | Self::ControllerCreatureSpellsCantBeCountered
            | Self::DoubleDamageFromControlledOddManaSources
            | Self::PlayersCantCastSpells
            | Self::OpponentsCantCastSpellsDuringControllersTurn
            | Self::CantBeTargetedBySpellsUnlessAttackedOrBlocked
            | Self::BlockableOnlyByWallsOrFlying
            | Self::ProtectionFromArtifacts
            | Self::ProtectionFromInstants
            | Self::CanBlockOnlyFlying
            | Self::CantActivateAbilities
            | Self::AffinityForTokens
            | Self::AuraSacrificeForIndestructible
            | Self::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent
            | Self::EnchantedCreatureWouldDieReturnToHand => &[],
        }
    }

    #[must_use]
    pub const fn required_capability(self) -> Option<Capability> {
        self.required_capability_for()
    }

    #[must_use]
    pub const fn required_capability_for<A>(self) -> Option<CapabilityIr<A>> {
        match self {
            Self::SpellCostIncrease
            | Self::SpellColoredCostIncrease
            | Self::Teamwork
            | Self::CollectEvidenceAlternativeCost
            | Self::SpellCostReduction
            | Self::InstantSorcerySpellCostReduction
            | Self::AffinityForPermanentType
            | Self::AffinityForSubtype
            | Self::AffinityForTokens
            | Self::SelfSpellCostReductionPerGraveyardCreature
            | Self::SelfSpellCostReductionPerPartyCreature
            | Self::SelfSpellCostReductionPerControlledColor
            | Self::SelfSpellCostReductionIfBargained
            | Self::SelfSpellCostReductionIfControllerAttacked
            | Self::SelfSpellCostReductionIfTargetsTappedCreature
            | Self::SelfSpellCostReductionIfOpponentCounters
            | Self::SpellCostReductionForChosenCardType
            | Self::SpellCostReductionWhenTargetingSource
            | Self::ActivatedAbilityCostIncrease
            | Self::ActivatedAbilityCostModification
            | Self::NonmanaActivationCostReduction
            | Self::MorphCostIncrease
            | Self::SpellSacrificeSwampPerBlackManaSymbol
            | Self::ActivatedAbilitySacrificeSwampPerBlackManaSymbol => {
                Some(CapabilityIr::CostCalculation)
            }
            _ => None,
        }
    }
}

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
    CounterKind,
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
    ValidateTarget {
        target: Register,
        target_spec: u32,
    },
    CalculateCost {
        out: Register,
        base: Register,
        payer: Register,
    },
    PayCost {
        out: Register,
        cost: Register,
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
    EmitRestriction {
        kind: RestrictionKind,
        inputs: Vec<Register>,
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
    /// Evaluates a bounded block of homogeneous zone-move, damage or counter-change proposals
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
mod integrated_kind_tag_tests {
    use super::{ActionKind, ObjectRelationKind, RestrictionKind};

    #[test]
    fn merged_action_tags_preserve_target_meanings_and_operands() {
        use super::ValueType;
        super::reattach_trigger_action_contract_tests::attach_source_action_is_available_during_trigger_resolution();
        super::venture_action_contract::tests::venture_requires_public_player_selection_and_a_typed_continuation();

        for (kind, tag, inputs) in [
            (ActionKind::DamageControllerWhenSourceDestroyed, 128, 4),
            (ActionKind::ThisTurnDrawnCardsLifeSettlement, 129, 4),
            (ActionKind::TapTargetForManaValue, 130, 3),
            (ActionKind::DealSacrificedPowerDamageAndExile, 134, 3),
            (ActionKind::InstallObjectDamagePrevention, 135, 1),
            (
                ActionKind::InstallAttackingCreaturesWithoutFlyingDamagePrevention,
                136,
                1,
            ),
            (ActionKind::AttachSourceToTarget, 137, 1),
            (ActionKind::TurnSourceFaceUp, 138, 1),
            (ActionKind::Fight, 140, 2),
            (ActionKind::Proliferate, 141, 2),
            (ActionKind::Explore, 142, 2),
            (ActionKind::Amass, 143, 3),
            (ActionKind::MadnessChoice, 144, 0),
            (ActionKind::Connive, 145, 3),
            (ActionKind::SubsetPhaseOut, 146, 1),
            (ActionKind::PhaseOutControlledPermanents, 301, 1),
            (ActionKind::MergeMutatingSpell, 161, 3),
        ] {
            assert_eq!(kind.tag(), tag);
            assert_eq!(ActionKind::from_tag(tag), Some(kind));
            assert_eq!(kind.contract().inputs.len(), inputs);
        }
        assert_eq!(
            ActionKind::DealSacrificedPowerDamageAndExile
                .contract()
                .inputs,
            &[ValueType::Target, ValueType::ObjectSet, ValueType::Object]
        );
        for (kind, tag, inputs) in [
            (
                RestrictionKind::TargetedActivatedAbilityCostModification,
                87,
                8,
            ),
            (
                RestrictionKind::SpellCostReductionWhenTargetingSource,
                88,
                1,
            ),
            (RestrictionKind::CanBlockAnyNumber, 89, 0),
            (RestrictionKind::MustBeBlockedByAllFlying, 90, 0),
            (RestrictionKind::MorphCostIncrease, 91, 1),
            (RestrictionKind::CanBlockOnlyFlying, 99, 0),
            (RestrictionKind::OpponentsMustChooseFlagbearer, 135, 0),
            (RestrictionKind::CantAttackSourceController, 136, 0),
        ] {
            assert_eq!(kind.tag(), tag);
            assert_eq!(RestrictionKind::from_tag(tag), Some(kind));
            assert_eq!(kind.inputs().len(), inputs);
        }
    }

    #[test]
    fn drk_kind_tags_are_unique_and_round_trip() {
        for (kind, tag) in [
            (ObjectRelationKind::CombatOpponent, 1),
            (ObjectRelationKind::CombatBandmate, 2),
            (ObjectRelationKind::Attachment, 3),
            (ObjectRelationKind::SharesCreatureType, 4),
            (ObjectRelationKind::CurrentBlockers, 5),
        ] {
            assert_eq!(kind.runtime_tag(), tag);
            assert_eq!(ObjectRelationKind::from_runtime_tag(tag), Some(kind));
        }
        assert_eq!(ObjectRelationKind::from_runtime_tag(0), None);
        assert_eq!(ObjectRelationKind::from_runtime_tag(6), None);

        let mut action_tags = ActionKind::ALL
            .iter()
            .map(|kind| kind.tag())
            .collect::<Vec<_>>();
        action_tags.sort_unstable();
        action_tags.dedup();
        assert_eq!(action_tags.len(), ActionKind::ALL.len());
        assert!(
            ActionKind::ALL
                .iter()
                .all(|kind| ActionKind::from_tag(kind.tag()) == Some(*kind))
        );

        let mut restriction_tags = RestrictionKind::ALL
            .iter()
            .map(|kind| kind.tag())
            .collect::<Vec<_>>();
        restriction_tags.sort_unstable();
        restriction_tags.dedup();
        assert_eq!(restriction_tags.len(), RestrictionKind::ALL.len());
        assert!(
            RestrictionKind::ALL
                .iter()
                .all(|kind| RestrictionKind::from_tag(kind.tag()) == Some(*kind))
        );
    }
}
