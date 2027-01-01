use super::{
    BasicLandType, CardTypeChangeMode, CharacteristicExpression, CounterKind, GrantedKeyword,
    ManaColor, PermanentType, Supertype,
};

/// What a devour ability sacrifices: "devour N" names creatures, and
/// "devour artifact N", "devour land N" and "devour Food N" name another
/// quality (rule 702.82a).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevourQuality {
    Creature,
    Artifact,
    Land,
    Food,
    /// A creature or a planeswalker.
    CreatureOrPlaneswalker,
    Permanent,
    /// Untapped permanents with the subtype Forest.
    UntappedForest,
}

impl DevourQuality {
    /// The number that a replacement program holds for the quality.
    #[must_use]
    pub const fn code(self) -> i64 {
        match self {
            Self::Creature => 0,
            Self::Artifact => 1,
            Self::Land => 2,
            Self::Food => 3,
            Self::CreatureOrPlaneswalker => 4,
            Self::Permanent => 5,
            Self::UntappedForest => 6,
        }
    }

    /// The quality of a number. Creatures have their own action, so no
    /// program holds their number.
    #[must_use]
    pub const fn named_by(code: i64) -> Option<Self> {
        match code {
            1 => Some(Self::Artifact),
            2 => Some(Self::Land),
            3 => Some(Self::Food),
            4 => Some(Self::CreatureOrPlaneswalker),
            5 => Some(Self::Permanent),
            6 => Some(Self::UntappedForest),
            _ => None,
        }
    }
}

/// The cards that a permanent exiles from its controller's graveyard as it
/// enters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryExiledCards {
    Creature,
    InstantOrSorcery,
}

impl EntryExiledCards {
    #[must_use]
    pub const fn code(self) -> i64 {
        match self {
            Self::Creature => 0,
            Self::InstantOrSorcery => 1,
        }
    }

    #[must_use]
    pub const fn named_by(code: i64) -> Option<Self> {
        match code {
            0 => Some(Self::Creature),
            1 => Some(Self::InstantOrSorcery),
            _ => None,
        }
    }
}

/// Which attachments a protection does not remove.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum KeptAttachments {
    /// The Aura that gives the protection (rule 702.16n).
    GrantingAura,
    /// Every Aura (rule 702.16n).
    Auras,
    /// The Auras and Equipment of the source's controller that are attached
    /// already (rule 702.16p).
    ControllersAurasAndEquipment,
}

impl KeptAttachments {
    pub const ALL: [Self; 3] = [
        Self::GrantingAura,
        Self::Auras,
        Self::ControllersAurasAndEquipment,
    ];

    /// The number that the contribution program holds.
    #[must_use]
    pub const fn code(self) -> i64 {
        match self {
            Self::GrantingAura => 0,
            Self::Auras => 1,
            Self::ControllersAurasAndEquipment => 2,
        }
    }
}

/// What an instruction of an entry does before the permanent enters, and so
/// what a later instruction can read of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryProducer {
    /// Every counter is removed from every permanent. It gives their number.
    CountersRemovedFromAll,
    /// X dice of this many sides are rolled, X being the announced number of
    /// the spell. It gives their total.
    DiceTotal { sides: u32 },
    /// Any number of the controller's permanents of one kind are sacrificed.
    /// It gives those permanents.
    Sacrificed(DevourQuality),
    /// Cards of the controller's graveyard are exiled: at most the announced
    /// number, or else any number. It gives those cards.
    Exiled {
        cards: EntryExiledCards,
        up_to_announced: bool,
    },
}

/// How the permanent reads what the producer gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryReader {
    /// It enters with `each` +1/+1 counters for each unit of the number, or
    /// for each object.
    Counters { each: u32 },
    /// Its base power and toughness are the totals of those of the objects.
    TotalPowerToughness,
    /// It keeps how many permanents it took.
    Record,
}

impl EntryProducer {
    /// The source code and the number of the source in a program.
    #[must_use]
    pub const fn code(self) -> (i64, i64) {
        match self {
            Self::CountersRemovedFromAll => (0, 0),
            Self::DiceTotal { sides } => (1, sides as i64),
            Self::Sacrificed(quality) => (2, quality.code()),
            Self::Exiled {
                cards,
                up_to_announced: true,
            } => (3, cards.code()),
            Self::Exiled {
                cards,
                up_to_announced: false,
            } => (4, cards.code()),
        }
    }

    #[must_use]
    pub fn named_by(code: i64, number: i64) -> Option<Self> {
        match code {
            0 if number == 0 => Some(Self::CountersRemovedFromAll),
            1 => u32::try_from(number)
                .ok()
                .filter(|sides| *sides > 0)
                .map(|sides| Self::DiceTotal { sides }),
            // The devour quality codes leave zero to creatures.
            2 if number == 0 => Some(Self::Sacrificed(DevourQuality::Creature)),
            2 => DevourQuality::named_by(number).map(Self::Sacrificed),
            3 | 4 => EntryExiledCards::named_by(number).map(|cards| Self::Exiled {
                cards,
                up_to_announced: code == 3,
            }),
            _ => None,
        }
    }

    /// Whether the producer gives objects, and so their characteristics.
    #[must_use]
    pub const fn gives_objects(self) -> bool {
        matches!(self, Self::Sacrificed(_) | Self::Exiled { .. })
    }

    /// Whether its controller chooses as the permanent enters.
    #[must_use]
    pub const fn asks(self) -> bool {
        self.gives_objects()
    }

    /// Whether `reader` can read what this producer gives.
    #[must_use]
    pub const fn supplies(self, reader: EntryReader) -> bool {
        match reader {
            EntryReader::Counters { each } => each > 0,
            EntryReader::TotalPowerToughness => self.gives_objects(),
            EntryReader::Record => matches!(self, Self::Sacrificed(_)),
        }
    }
}

impl EntryReader {
    /// The reader code and its number in a program.
    #[must_use]
    pub const fn code(self) -> (i64, i64) {
        match self {
            Self::Counters { each } => (0, each as i64),
            Self::TotalPowerToughness => (1, 0),
            Self::Record => (2, 0),
        }
    }

    #[must_use]
    pub fn named_by(code: i64, number: i64) -> Option<Self> {
        match (code, number) {
            (0, each) => u32::try_from(each).ok().map(|each| Self::Counters { each }),
            (1, 0) => Some(Self::TotalPowerToughness),
            (2, 0) => Some(Self::Record),
            _ => None,
        }
    }
}

/// Which abilities of the lenders a collection gives.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LentAbilities {
    Activated,
    /// Only the loyalty abilities (rule 606.1).
    Loyalty,
    ActivatedAndTriggered,
}

impl LentAbilities {
    /// The constant that the contribution program of the collection emits,
    /// where it is not the activated abilities alone.
    #[must_use]
    pub const fn program_constant(self) -> Option<i64> {
        match self {
            Self::Activated => None,
            Self::Loyalty => Some(1),
            Self::ActivatedAndTriggered => Some(2),
        }
    }

    /// What comes through two collections, one of which reads the other.
    #[must_use]
    pub const fn through(self, other: Self) -> Self {
        match (self, other) {
            (Self::Loyalty, _) | (_, Self::Loyalty) => Self::Loyalty,
            (Self::ActivatedAndTriggered, Self::ActivatedAndTriggered) => {
                Self::ActivatedAndTriggered
            }
            (Self::Activated, Self::Activated | Self::ActivatedAndTriggered)
            | (Self::ActivatedAndTriggered, Self::Activated) => Self::Activated,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaticOperation {
    Riot,
    Tribute {
        amount: u32,
    },
    Bloodthirst {
        amount: Option<u32>,
    },
    PlayersCantCastSpells,
    OpponentsMustChooseFlagbearer,
    Amplify {
        multiplier: u32,
    },
    Devour {
        multiplier: u32,
        quality: DevourQuality,
    },
    DevourPerDevoured,
    /// As it enters, its controller exiles cards from their graveyard and the
    /// permanent keeps them as the cards exiled with it (CR 607.2a, 614.1c).
    EntersExilingCards {
        cards: EntryExiledCards,
        /// One card, or else any number.
        one: bool,
    },
    /// As it enters, an instruction runs, and the permanent reads what it
    /// gives (rule 614.1c).
    EntersReading {
        producer: EntryProducer,
        reader: EntryReader,
    },
    /// Counters that go on the permanent as it is turned face up.
    TurnedFaceUpCounters {
        counter: crate::CounterKind,
        count: u32,
    },
    /// The same counters where the replacement program counts them as the
    /// permanent turns face up.
    TurnedFaceUpCountersByCount {
        counter: crate::CounterKind,
        register: u16,
    },
    /// "As this Aura is turned face up, you may attach it to a creature."
    TurnedFaceUpAttach,
    EntersPrepared,
    InitializeDayAsEnters,
    EntersTapped,
    EntersTappedUnlessAnyPlayerLifeAtMost {
        threshold: i64,
    },
    EntersTappedUnlessOpponentsAtLeast {
        minimum: u16,
    },
    EntersTappedUnlessControlledPermanentThreshold(crate::EntryPermanentThreshold),
    /// "You may have this enter as a copy of" one object of the pool. The
    /// ability's token definition holds the listed exceptions (707.9).
    EntersAsCopy {
        pool: crate::EntryCopyPool,
        /// False when the copy keeps the entering object's colors.
        copy_colors: bool,
        retain_companion_ability: bool,
        /// What the entry does besides the copy.
        changes: crate::EntryCopyChanges,
    },
    EntersChooseValues {
        choices: Vec<crate::EntryValueKind>,
    },
    /// Questions asked before the permanent enters and the changes of its
    /// entry that read the answers.
    EntersByProgram(crate::EntryProgram),
    EntersChooseCharacteristics,
    /// As it enters, its controller chooses which counters it has.
    EntersChooseCounters(crate::entry_counter_choice::EntryCounterChoice),
    EntersChooseStoredInteger {
        slot: u16,
        minimum: i64,
        maximum: i64,
    },
    EntersPayLifeAndStore {
        slot: u16,
        /// `None` is the controller's life total alone.
        maximum: Option<crate::CharacteristicCount>,
    },
    EntersWithCountersIfControllerCreaturePowerAtLeast {
        counter: CounterKind,
        count: u32,
        threshold: i64,
    },
    EntersWithCountersIfControllerPermanentLeftThisTurn {
        counter: crate::CounterKind,
        count: u32,
    },
    EntersWithCountersIfKicked {
        counter: CounterKind,
        count: u32,
        keyword: Option<GrantedKeyword>,
        /// The ability of the card, by ordinal, that the entry also gives.
        ability: Option<u32>,
    },
    EntersWithCountersIfCreatureDiedThisTurn {
        counter: CounterKind,
        count: u32,
    },
    EntersWithCounters {
        counter: CounterKind,
        count: u32,
    },
    /// The replacement program counts the counters and leaves the number in
    /// `register`.
    EntersWithCountersByCount {
        counter: CounterKind,
        register: u16,
    },
    EntersWithManaSpentCounters {
        counter: CounterKind,
        count: u32,
        color: Option<ManaColor>,
        minimum: u32,
    },
    Sunburst,
    /// Life paid for a Phyrexian symbol takes loyalty away (rule 702.150a).
    Compleated,
    EntersWithManaColorsCounters {
        counter: CounterKind,
    },
    EntersWithVariableCounters {
        counter: CounterKind,
    },
    EntersExilesCreatureCardsWithVariableCounters {
        counters: Vec<CounterKind>,
    },
    SetCardName(vizier_core::Hash256),
    SetControllerToSourceController,
    SetControllerToMonarch,
    SetBasicLandType(BasicLandType),
    SetNonbasicLandType(BasicLandType),
    SetAttachedChosenBasicLandType,
    ReplaceBasicLandMana {
        from: BasicLandType,
        to: ManaColor,
    },
    AnimateBasicLand {
        power: i64,
        toughness: i64,
        color: Option<ManaColor>,
    },
    AnimateNoncreatureArtifactManaValue {
        continues_until_end_of_turn_after_source_leaves: bool,
    },
    RemoveAllAbilities {
        continues_until_end_of_turn_after_source_leaves: bool,
    },
    Toxic {
        amount: u32,
    },
    ProtectionFromCapturedColors {
        target_capture: u16,
        colors_capture: u16,
    },
    ProtectionFromColor {
        color: ManaColor,
        source_attachment_exempt: bool,
    },
    ProtectionFromChosenColor {
        source_attachment_exempt: bool,
    },
    ProtectionFromMulticolored {
        source_attachment_exempt: bool,
    },
    /// Protection from each color of the recipient, or from each color among
    /// the permanents of the source's controller, as each read finds them
    /// (rules 105.2 and 702.16a).
    ProtectionFromSharedColors {
        among_controlled: bool,
    },
    /// The attachments that the protection of the same source leaves on the
    /// permanent. It gives no protection itself.
    ProtectionKeepsAttachments(KeptAttachments),
    /// Protection from each source that satisfies `quality` (rule 702.16a).
    /// `operands` holds the subtype words and optional bearer source that the
    /// quality's inputs name, by position.
    ProtectionFromObjects {
        quality: vizier_rules::ObjectPredicate,
        operands: Vec<crate::RuleOperand>,
    },
    LandManaProduction(crate::ManaKind),
    /// A single unit replaces all the mana from the tap, even a mixed output.
    LandTapManaUnit(crate::ManaKind),
    /// The permanent produces this many times as much mana.
    ManaMultiplier(u8),
    BlockableOnlyByWalls,
    CanBlockAnyNumber,
    MustBeBlockedIfAble,
    MustBeBlockedByAllAble,
    MustBeBlockedByAllFlying,
    /// Selected creatures attack only after their controller sacrifices a land for each.
    CantAttackUnlessControllerSacrificesLand,
    CantAttackUnlessControllerSacrificesBasicLands {
        count: u16,
        basic_land_type: BasicLandType,
    },
    CantAttack,
    AttacksEachCombatIfAble,
    /// The selected object is goaded by the source's controller (rule
    /// 701.15).
    Goaded,
    /// The selected object blocks each combat if able (rule 509.1c).
    BlocksEachCombatIfAble,
    CantAttackSourceController,
    AssignCombatDamageUsingToughness,
    /// Lethal damage to the selected creature is measured against its power.
    LethalDamageUsesPower,
    AttacksAttachedControllerEachCombatIfAble,
    CantBlock,
    CantBeBlockedByMoreThanOne,
    CantBeBlockedExceptByThreeOrMore,
    MayAssignCombatDamageAsUnblocked,
    /// Creatures with greater power than the selected object can't block it
    /// (rule 509.1b).
    CantBeBlockedByGreaterPower,
    CantActivateAbilities,
    /// The selected object is under a described prohibition whose act binds
    /// no player set (rule 101.2).
    Prohibited(vizier_rules::ProhibitedAct),
    /// Each selected creature can block this many more (rule 509.1b).
    AdditionalBlockCapacity {
        additional: u16,
    },
    AllowControllerIgnoreAttachedRestrictions {
        sacrifice: bool,
    },
    CantBeTargetedBySpellsUnlessAttackedOrBlocked,
    CantBlockUnlessControllerPays {
        generic_cost: u32,
    },
    CantAttackUnlessControllerPays {
        generic_cost: u32,
    },
    AttacksAlone,
    CantAttackUnlessOtherCreaturesAttack {
        minimum: u16,
    },
    CantBlockUnlessOtherCreaturesBlock {
        minimum: u16,
    },
    CanAttackAsThoughNoDefender,
    CanAttackAsThoughNoDefenderForTarget {
        target_capture: u16,
    },
    CantBeBlockedByWallsForTarget {
        target_capture: u16,
    },
    /// A restriction of a static ability, put on the captured object for a
    /// duration. `decode_timed_object_rule` reads the restriction.
    TimedObjectRule {
        target_capture: u16,
    },
    /// "Creatures that match block this creature if able", for a duration
    /// (rule 509.1c). `decode_timed_block_requirement` reads the rule.
    TimedBlockRequirement {
        target_capture: u16,
    },
    /// A static ability: no creature that satisfies `blockers` can block the
    /// selected object (rule 509.1b). `operands` holds what the inputs of
    /// the predicate name, by position.
    CantBeBlockedByDescribed {
        blockers: vizier_rules::ObjectPredicate,
        operands: Vec<crate::RuleOperand>,
    },
    /// A static ability: the selected creature can't block an attacker that
    /// satisfies `attackers` (rule 509.1b). `operands` as above.
    CantBlockDescribed {
        attackers: vizier_rules::ObjectPredicate,
        operands: Vec<crate::RuleOperand>,
    },
    /// "It can't attack (or block) unless one of those creatures also does"
    /// (rules 508.1c and 509.1b). `act` is `AttackNeedsCompanion` or
    /// `BlockNeedsCompanion`.
    RequiredCompanion {
        act: vizier_rules::ProhibitedAct,
        companions: vizier_rules::ObjectPredicate,
        operands: Vec<crate::RuleOperand>,
    },
    /// "If it attacks, those creatures attack if able" (rule 508.1d).
    DraggedAttackers {
        followers: vizier_rules::ObjectPredicate,
        operands: Vec<crate::RuleOperand>,
    },
    /// A static ability: creatures that satisfy `blockers` must block the
    /// selected object if able, each of them when `each`, and else one of
    /// them (rule 509.1c). `operands` as above.
    RequiredBlockers {
        each: bool,
        blockers: vizier_rules::ObjectPredicate,
        operands: Vec<crate::RuleOperand>,
    },
    /// A static ability: the selected object can be attached only to a
    /// permanent matching `hosts` (rules 301.5 and 704.5n).
    AttachOnlyTo {
        hosts: vizier_rules::ObjectPredicate,
        operands: Vec<crate::RuleOperand>,
    },
    /// Spells and abilities with such a source can't target the object.
    CantBeTargetedBy {
        by: vizier_rules::TargetedBy,
        predicate: Option<vizier_rules::ObjectPredicate>,
        operands: Vec<crate::RuleOperand>,
    },
    /// A static ability: a combat rule about what a player controls or is.
    /// `operands` are subtype words.
    ByPlayer {
        rule: vizier_rules::PlayerCombatRule,
        predicate: Option<vizier_rules::ObjectPredicate>,
        operands: Vec<crate::RuleOperand>,
    },
    /// The captured creature can't be blocked by a creature that satisfies
    /// `blockers` (rule 509.1b). `words` holds the subtypes that its inputs
    /// name, by position.
    CantBeBlockedByObjects {
        target_capture: u16,
        blockers: vizier_rules::ObjectPredicate,
        words: Vec<String>,
    },
    /// A rule about players whom the effect fixes as it is created (rule
    /// 611.2c). `decode_player_rule_contribution` reads the rule itself.
    PlayerRule {
        creation_capture: u16,
    },
    /// A rule on each permanent that satisfies `members` while it lasts (rule
    /// 611.2c): no creature that matches can block (rule 509.1b), or a live
    /// rule of `act`. `value_captures` holds the players, objects and numbers
    /// that the operands name; the first is the controller of the effect, and
    /// its tag is `creation_capture`.
    RuleMatching {
        creation_capture: u16,
        value_captures: Vec<u16>,
        act: vizier_rules::ProhibitedAct,
        members: vizier_rules::ObjectPredicate,
        operands: Vec<crate::MatchingOperand>,
        /// The blockers of [`vizier_rules::LiveRule::CantBeBlockedByDescribed`],
        /// whose members are the attackers. `None` for every other rule.
        blockers: Option<crate::MatchingBlockers>,
    },
    CanAttackAsThoughHaste,
    CanAttackAsThoughHasteUnlessEnteredThisTurn,
    CantBeBlockedByPermanentTypes {
        permanent_types: Vec<PermanentType>,
    },
    CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent,
    BlockableOnlyByPermanentTypesOrColor {
        permanent_types: Vec<PermanentType>,
        color: ManaColor,
    },
    CantBeBlockedByColors(Vec<ManaColor>),
    CantBeBlockedByBlockerPowerAtLeast {
        minimum_power: i64,
    },
    CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand {
        minimum_power: i64,
    },
    CantBeTargetedByPermanentTypes {
        origin: crate::StaticTargetingOrigin,
        permanent_types: Vec<PermanentType>,
    },
    CantBeTargetedByColor {
        origin: crate::StaticTargetingOrigin,
        color: ManaColor,
    },
    CantAttackIfAttackedDuringControllersLastTurn,
    CantCastSpellsWithPermanentType(PermanentType),
    DefinePowerToughness {
        power: Option<CharacteristicExpression>,
        toughness: Option<CharacteristicExpression>,
    },
    /// The source's value program, named by the static contribution,
    /// defines the object's power, toughness or both (rule 604.3). Each
    /// defined axis is its factor times the value plus its constant.
    /// Colors and subtypes that a characteristic-defining ability states
    /// about its own object in every zone (rules 604.3 and 613.3).
    DefineCharacteristics {
        /// The color mask that the colors become, or zero.
        colors: u8,
        /// A choice made as the object entered, which the values repeat.
        choice: Option<crate::DefinedChoice>,
        subtypes: [Option<&'static str>; 4],
    },
    DefinePowerToughnessByValue {
        power: Option<(i64, i64)>,
        toughness: Option<(i64, i64)>,
    },
    ModifyAttachedPowerToughnessHalfControllerBasicLands(BasicLandType),
    ModifyAttachedPowerToughnessSnowLands,
    /// The source's count program, named by the static contribution,
    /// multiplies both factors (rule 613.4c). Each fixed part is added to
    /// its axis.
    /// Base power and toughness that the value of the contribution's
    /// program sets (rule 613.4b).
    /// The base power is the contribution's value times `factor` plus `fixed`.
    SetBasePowerByValue {
        factor: i64,
        fixed: i64,
    },
    SetBaseToughnessByValue {
        factor: i64,
        fixed: i64,
    },
    SetBasePowerToughnessByValue {
        power: i64,
        toughness: i64,
        fixed_power: i64,
        fixed_toughness: i64,
    },
    /// The base power and toughness of each affected object are its mana
    /// value (rule 613.4b).
    SetBasePowerToughnessToManaValue,
    /// Base power and toughness equal to the object's own counters of one
    /// kind (rule 613.4b).
    SetBasePowerToughnessToCounterCount {
        counter: CounterKind,
    },
    ModifyPowerToughnessByValue {
        power: i64,
        toughness: i64,
        fixed_power: i64,
        fixed_toughness: i64,
    },
    ModifyPowerToughnessByCount {
        subject_count: bool,
        count: crate::CharacteristicCount,
        power: i64,
        toughness: i64,
    },
    ModifyPowerToughnessByOtherControlledSubtype {
        subtype: String,
        power: i64,
        toughness: i64,
    },
    CounterBackedSelfPrevention {
        counter: CounterKind,
    },
    ModifyPowerToughness {
        power: i64,
        toughness: i64,
        keyword: Option<GrantedKeyword>,
    },
    ModifyPowerToughnessBySourceCounters {
        counter: CounterKind,
        power: i64,
        toughness: i64,
    },
    /// "+X/+Y for each counter on it", of each affected object (rule 613.4c).
    ModifyPowerToughnessByOwnCounters {
        counter: CounterKind,
        power: i64,
        toughness: i64,
    },
    ModifyPowerToughnessByOpponentCounters {
        counter: CounterKind,
        power: i64,
        toughness: i64,
    },
    ModifyConstantPowerToughness {
        target_capture: u16,
        power: i64,
        toughness: i64,
    },
    ModifyCapturedPowerToughness {
        target_capture: u16,
        power_capture: u16,
        toughness_capture: u16,
    },
    SetConstantBasePowerToughness {
        power: i64,
        toughness: i64,
    },
    SetConstantBasePower {
        power: i64,
    },
    SetConstantBaseToughness {
        toughness: i64,
    },
    SetCapturedBasePowerToughness {
        target_capture: u16,
        power_capture: u16,
        toughness_capture: Option<u16>,
    },
    SetCapturedBaseToughness {
        target_capture: u16,
        toughness_capture: u16,
    },
    GrantCapturedKeyword {
        target_capture: u16,
        keyword_capture: u16,
    },
    GrantCapturedSupertype {
        target_capture: u16,
        supertype_capture: u16,
    },
    RemoveSelectedKeyword(GrantedKeyword),
    RemoveCapturedSupertype {
        target_capture: u16,
        supertype_capture: u16,
    },
    GrantCapturedLandTypeLandwalk {
        target_capture: u16,
        land_type_capture: u16,
    },
    GrantCapturedSnowLandTypeLandwalk {
        target_capture: u16,
        land_type_capture: u16,
    },
    GrantKeyword {
        target_capture: u16,
        keyword: GrantedKeyword,
    },
    GrantSupertype {
        target_capture: u16,
        supertype: Supertype,
    },
    RemoveCapturedKeywordFromSourceAttachment {
        keyword_capture: u16,
    },
    RemoveCapturedKeywordFromTarget {
        target_capture: u16,
        keyword_capture: u16,
    },
    SwitchPowerToughness {
        target_capture: u16,
    },
    CantBeBlocked {
        target_capture: u16,
    },
    CantBeRegenerated {
        target_capture: u16,
    },
    SetCapturedBasicLandType {
        target_capture: u16,
        land_type_capture: u16,
        /// Whether the change ends at the untap step of the affected land's
        /// controller rather than at the deadline the resolution program
        /// carries. `DurationKind` cannot name that player, so the emitted
        /// contribution states it and this operation reports it.
        until_controller_untap: bool,
    },
    SetCapturedColor {
        target_capture: u16,
        color_capture: u16,
    },
    SetCapturedColors {
        target_capture: u16,
        color_captures: [u16; 5],
    },
    SetColorSet(u8),
    AddColorSet(u8),
    AddSourceChosenColor,
    /// The type chosen for the source, as a creature type or, with `land`, a
    /// basic land type (rules 205.3 and 613.1d).
    ChangeToSourceChosenSubtype {
        land: bool,
        type_change: crate::CardTypeChangeMode,
    },
    SetToSourceChosenColor,
    GrantActivatedAbilitiesFromLandCardsInGraveyards,
    SetSourceChosenColor {
        target_capture: u16,
        color_capture: u16,
    },
    /// Replace the controller's entire land-tap production by a single
    /// unit of a color that player chooses at production time.
    ChooseLandTapColor {
        marker_capture: u16,
    },
    ReplaceManaProduction {
        /// A basic-land subtype filter, or every land controlled by the
        /// effect's controller when absent.
        land_type: Option<BasicLandType>,
        output: ManaColor,
        marker_capture: u16,
    },
    AddManaOnTap {
        land_type: BasicLandType,
        output: ManaColor,
        amount: u32,
        marker_capture: u16,
    },
    /// The donor and the affected permanent are distinct inputs. The
    /// optional color applies only to the resulting activation instances.
    GrantActivatedAbilitiesFromPermanent {
        target_capture: u16,
        donor_capture: u16,
        spend_color: Option<u8>,
    },
    SetCapturedController {
        target_capture: u16,
        controller_capture: u16,
    },
    SetCapturedCreatureType {
        target_capture: u16,
        subtype_capture: u16,
    },
    /// The recipient gains the captured creature type or basic land type and
    /// keeps its other types (rule 205.1b).
    AddCapturedSubtype {
        target_capture: u16,
        subtype_capture: u16,
    },
    ChangeCapturedCardTypes {
        target_capture: u16,
        card_types: [Option<PermanentType>; 4],
        subtype: Option<&'static str>,
        type_change: CardTypeChangeMode,
    },
    ChangeSelectedCardTypes {
        card_types: [Option<PermanentType>; 4],
        subtype: Option<&'static str>,
        type_change: CardTypeChangeMode,
    },
    SetCapturedBasePowerToughnessToManaValue {
        target_capture: u16,
    },
    GrantSelectedKeyword(GrantedKeyword),
    GrantSelectedSupertype(Supertype),
    RemoveSelectedSupertype(Supertype),
    AuraAttachmentRestriction {
        source_attachment_exempt: bool,
        preserve_existing: bool,
    },
    ControllerChangeToOtherPlayerRestriction,
    GrantAbility {
        ordinal: u32,
        /// On a targeted grant, guard Rampage when `independent` is false,
        /// or the specific comparable counter-payment trigger when true.
        only_if_no_rampage: bool,
        independent: bool,
    },
    GrantActivatedAbilitiesFromAllGraveyards,
    GrantActivatedAbilitiesFromLinkedExile,
    GrantActivatedAbilitiesFromCraftedExile,
    /// The affected object has the activated abilities of each object that
    /// the contribution's set program selects.
    GrantActivatedAbilitiesFromSet {
        lent: LentAbilities,
        except_mana: bool,
        /// Each of the abilities can be activated once each turn.
        once_each_turn: bool,
    },
    /// A bit for each keyword family, as `keyword_family` numbers them.
    GrantKeywordsFromSet {
        families: i64,
    },
    /// The selected object's creature types are those of the cards that the
    /// contribution's set program selects, or it has them too (rule 205.1a).
    SetCreatureTypesFromSet {
        add: bool,
    },
    /// The selected object attacks neither the source's controller nor a
    /// planeswalker that player controls (rule 508.1c).
    CantAttackSourceControllerOrPlaneswalkers,
    /// The selected object attacks the source's controller, or a planeswalker
    /// that player controls, only if its controller pays `generic_cost` for it
    /// (rules 508.1h-j). The two flags say which of those attacks are charged.
    CantAttackSourceControllerUnlessPaid {
        generic_cost: u32,
        player: bool,
        planeswalkers: bool,
    },
    /// The selected object blocks a creature that the source's controller
    /// controls only if its controller pays this for it (rules 509.1d-f).
    CantBlockSourceControllerUnlessPaid {
        amount: u32,
        unit: vizier_rules::CombatCostUnit,
    },
}

impl StaticOperation {
    /// The values the permanent chooses as it enters, in printed order.
    #[must_use]
    pub fn entry_value_choices(&self) -> Vec<crate::EntryValueKind> {
        if let Self::EntersChooseValues { choices } = self {
            choices.clone()
        } else if let Self::EntersByProgram(program) = self {
            program.value_choices()
        } else {
            Vec::new()
        }
    }
}
