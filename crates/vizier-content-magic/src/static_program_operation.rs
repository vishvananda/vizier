use super::{
    BasicLandType, CardTypeChangeMode, CharacteristicExpression, CounterKind, GrantedKeyword,
    ManaColor, PermanentType, Supertype,
};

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
    },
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
    EntersAsCopy {
        permanent_type: PermanentType,
        add_card_type: Option<PermanentType>,
        copy_colors: bool,
        retain_companion_ability: bool,
    },
    EntersChooseValues {
        choices: Vec<crate::EntryValueKind>,
    },
    EntersChooseCharacteristics,
    EntersChooseStoredInteger {
        slot: u16,
        minimum: i64,
        maximum: i64,
    },
    EntersPayLifeAndStore {
        slot: u16,
        maximum: crate::CharacteristicCount,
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
    },
    EntersWithCountersIfCreatureDiedThisTurn {
        counter: CounterKind,
        count: u32,
    },
    EntersWithGraveyardCardTypeCounters {
        counter: CounterKind,
        card_type: PermanentType,
    },
    EntersWithCounters {
        counter: CounterKind,
        count: u32,
    },
    EntersWithCountedCounters(crate::entry_counter_quantity::EntryCounterQuantity),
    EntersWithManaSpentCounters {
        counter: CounterKind,
        count: u32,
        color: Option<ManaColor>,
        minimum: u32,
    },
    Sunburst,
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
    LandManaProduction(crate::ManaKind),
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
    CantAttackSourceController,
    AssignCombatDamageUsingToughness,
    AttacksAttachedControllerEachCombatIfAble,
    CantBlock,
    CantBeBlockedByMoreThanOne,
    CantActivateAbilities,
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
    ModifyAttachedPowerToughnessHalfControllerBasicLands(BasicLandType),
    ModifyAttachedPowerToughnessSnowLands,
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
    SetToSourceChosenColor,
    GrantActivatedAbilitiesFromLandCardsInGraveyards,
    SetSourceChosenColor {
        target_capture: u16,
        color_capture: u16,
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
    SetCapturedController {
        target_capture: u16,
        controller_capture: u16,
    },
    SetCapturedCreatureType {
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
        /// Evaluate the absence condition when a targeted grant resolves.
        only_if_no_rampage: bool,
        independent: bool,
    },
    GrantActivatedAbilitiesFromAllGraveyards,
    GrantActivatedAbilitiesFromLinkedExile,
    GrantActivatedAbilitiesFromCraftedExile,
}
