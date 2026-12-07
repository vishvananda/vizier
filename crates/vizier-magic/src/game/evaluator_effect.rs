//! Typed effects emitted by verified rule programs.

use vizier_content_magic::{AbilityDefId, CardNameId, ColorSet, TextWordDomain, TokenDefId};
use vizier_core::PlayerId;
use vizier_rules::DurationKind;

use crate::state::{ManaKind, ObjectLocation, ObjectReference, TargetRef};

pub(in crate::game) use crate::state::ChosenSourceFilter;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::game) enum ObjectSetZoneChange {
    Discard,
    ExileAndDraw,
    BattlefieldArrivalsWithControlLoss { ability: AbilityDefId },
    ExileAndReturnAtNextEndStep { ability: AbilityDefId },
}

/// Filter vocabulary for a public hand-selection action. The legacy exclusion
/// mask and the positive spell-type operand are deliberately disjoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::game) enum HandDiscardFilter {
    ExcludedTypes(u8),
    SpellTypes(vizier_rules::RevealedHandSpellTypes),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) enum CoreActionEffect {
    ConjureNamedCardToHand {
        player: PlayerId,
        ability: AbilityDefId,
    },
    EmblemCreation {
        player: PlayerId,
        ability: AbilityDefId,
    },
    RelocateWithAttachmentChoice {
        source: ObjectReference,
        chosen: Vec<ObjectReference>,
        player: PlayerId,
        ordinal: u32,
        target: TargetRef,
        destination: ObjectLocation,
        controller: PlayerId,
        ability: AbilityDefId,
    },
    ReturnCraftedSource {
        source: ObjectReference,
    },
    LearnLesson {
        player: PlayerId,
    },
    DiscardUnlessWaterbend(crate::state::WaterbendInstruction),
    AttackingTokenBatchWithDelayedSacrifice {
        definition: TokenDefId,
        controller: PlayerId,
        count: u16,
        ability: AbilityDefId,
        boundary: vizier_rules::ScheduleBoundaryKind,
    },
    CreationBatchWithDelayedEffect {
        definition: TokenDefId,
        controller: PlayerId,
        count: u16,
        ability: AbilityDefId,
        boundary: vizier_rules::ScheduleBoundaryKind,
    },
    TokenCopyWithKeywordException {
        source: ObjectReference,
        definition: vizier_content_magic::TokenDefId,
        controller: PlayerId,
        keyword: vizier_content_magic::GrantedKeyword,
        loses_soulbond: bool,
        ability: vizier_content_magic::AbilityDefId,
        boundary: vizier_rules::ScheduleBoundaryKind,
    },
    PairObjects {
        source: TargetRef,
        partner: TargetRef,
        controller: PlayerId,
    },
    BecomeMonarch {
        player: PlayerId,
    },
    Ascend {
        player: PlayerId,
    },
    TakeInitiative {
        player: PlayerId,
    },
    IncreaseSpeed {
        player: PlayerId,
    },
    Incubate {
        definition: TokenDefId,
        controller: PlayerId,
        amount: i64,
    },
    Populate {
        controller: PlayerId,
        times: i64,
    },
    PerformBlight {
        controller: PlayerId,
        amount: u16,
    },
    Venture {
        player: PlayerId,
        entrance: crate::state::dungeon::DungeonEntrance,
    },
    Proliferate {
        controller: PlayerId,
        times: i64,
    },
    ZoneMoveWithTapState {
        target: TargetRef,
        destination: ObjectLocation,
        controller: PlayerId,
        tapped: bool,
    },
    PlaceTargetInLibrary {
        target: TargetRef,
        destination: ObjectLocation,
        controller: PlayerId,
        edge: crate::state::LibraryEdge,
    },
    PositionAttachedObjectInLibrary {
        from_top: u32,
    },
    PhaseOutAttachedObjectUntilNextUntap,
    Awaken {
        target: TargetRef,
        amount: u16,
    },
    Phasing {
        target: TargetRef,
    },
    Earthbend {
        target: TargetRef,
        amount: u16,
        return_ability: AbilityDefId,
        return_ordinal: u32,
    },
    Bolster {
        controller: PlayerId,
        amount: u16,
    },
    Amass {
        controller: PlayerId,
        amount: u16,
        subtype: String,
    },
    CreateTokenWithAttachmentCounters {
        definition: TokenDefId,
        controller: PlayerId,
        attached_to: ObjectReference,
        excluded: ObjectReference,
    },
    CloakTargetAndLibrary {
        target: TargetRef,
        player: PlayerId,
        count: u16,
        tapped: bool,
    },
    CloakDisguiseSubset {
        player: PlayerId,
    },
    CloakFromHand {
        player: PlayerId,
    },
    CloakFromInspectedLibraryTop {
        player: PlayerId,
        look: u16,
        take: u16,
    },
    ManifestFromInspectedLibraryTop {
        player: PlayerId,
    },
    Hideaway {
        player: PlayerId,
        kind: vizier_rules::HideawayProcedureKind,
        count: u16,
    },
    ManifestCards {
        rule: crate::state::RuleTag,
        objects: Vec<ObjectReference>,
        controller: PlayerId,
    },
    MergeMutatingSpell {
        source: ObjectReference,
        target: TargetRef,
        over: bool,
    },
    FlipObject {
        target: TargetRef,
    },
    MeldObjects {
        source: TargetRef,
        partner: TargetRef,
        ability: AbilityDefId,
        controller: PlayerId,
        attacking: bool,
    },
    TransformObject {
        target: TargetRef,
    },
    BecomeSaddled {
        target: TargetRef,
    },
    TransformThroughExile {
        target: TargetRef,
    },
    Renown {
        target: TargetRef,
        amount: i64,
    },
    RemoveSuspectedObject {
        target: TargetRef,
    },
    ClearObjectStatus {
        target: TargetRef,
        status: vizier_rules::ObjectStatusRemoval,
    },
    SuspectObject {
        target: TargetRef,
    },
    SolveCase {
        target: TargetRef,
    },
    Monstrosity {
        target: TargetRef,
        amount: i64,
    },
    ExertObject {
        target: TargetRef,
        player: PlayerId,
    },
    PrepareObject {
        target: TargetRef,
    },
    ReturnTargetAndOwnedAurasToOwnersHands {
        target: TargetRef,
        player: PlayerId,
        colors: ColorSet,
    },
    ReturnSourceAuraAttachedToObject {
        host: ObjectReference,
    },
    ReturnTargetAndAllAttachedAurasToOwnersHands {
        target: TargetRef,
    },
    AddResource {
        player: PlayerId,
        kind: ManaKind,
        amount: u32,
        expires: crate::state::ManaExpiry,
    },
    LandQualifiedResource {
        player: PlayerId,
        kind: ManaKind,
        amount: u32,
        scope: vizier_rules::LandManaScope,
    },
    TransferCounters {
        source: TargetRef,
        destination: ObjectReference,
        counter: crate::state::CounterKindId,
        count: i64,
    },
    DuplicateDepartedCounters {
        donor: ObjectReference,
        destination: TargetRef,
        maximum: u16,
    },
    AdjustExistingCounters(crate::state::CounterAdjustmentInstruction),
    RemoveAllCountersFromObject {
        target: TargetRef,
    },
    DistributeCounters {
        targets: Vec<TargetRef>,
        counter_kind: i64,
        total: i64,
        target_group: u32,
    },
    DiscardRandom {
        player: PlayerId,
        count: i64,
    },
    DiscardChosen {
        player: PlayerId,
        chooser: PlayerId,
    },
    ObjectSetZoneChange {
        objects: Vec<ObjectReference>,
        procedure: ObjectSetZoneChange,
    },
    RevealHandAndDiscardRandomCreature {
        player: PlayerId,
    },
    RevealRandomHandCardForConditionalLife {
        player: PlayerId,
    },
    RandomHandOwnershipExchange {
        player: PlayerId,
    },
    DrawThenDiscardChosen {
        player: PlayerId,
        draw_count: i64,
        discard_count: i64,
        only_if_drawn: bool,
    },
    Connive {
        creature: TargetRef,
        player: PlayerId,
        count: i64,
    },
    SubsetPhaseOut {
        targets: Vec<TargetRef>,
    },
    PhaseOutControlledPermanents {
        player: PlayerId,
        maximum: u16,
    },
    /// The player draws, then chooses that many cards from their hand and puts
    /// them on top of their library in the order they chose.
    LibraryTopChoiceAfterDraw {
        player: PlayerId,
        draw_count: i64,
        put_count: i64,
    },
    /// The player draws cards, chooses drawn cards, and pays life for each
    /// chosen card or puts it on top of their library.
    ThisTurnDrawnCardsLifeSettlement {
        player: PlayerId,
        draw_count: i64,
        choose_count: i64,
        life_cost: i64,
    },
    /// `chooser` looks at `player`'s hand and picks the cards `player` discards.
    TargetHandDiscardByChooser {
        player: PlayerId,
        chooser: PlayerId,
        count: i64,
        look: bool,
        reveal: bool,
        filter: HandDiscardFilter,
        optional: bool,
    },
    /// Every listed player loses, discards and sacrifices a rounded-up
    /// `1/divisor` fraction, completing each step before the next one starts.
    LoseLifeDiscardAndSacrificeFraction {
        players: Vec<PlayerId>,
        divisor: i64,
    },
    EachPlayerMayDiscardUpToThenDamage {
        players: Vec<PlayerId>,
        maximum: i64,
        controller: PlayerId,
    },
    EachPlayerMayPutPermanentFromHand {
        players: Vec<PlayerId>,
        controller: PlayerId,
    },
    OptionalTopCardAnte {
        players: Vec<PlayerId>,
        life_total: i64,
    },
    DrainOpponentLife {
        players: Vec<PlayerId>,
        controller: PlayerId,
        amount: i64,
    },
    DiscardObject {
        object: ObjectReference,
    },
    DiscardHands {
        players: Vec<PlayerId>,
        restock_bonus: Option<u16>,
    },
    ChangeObjectOwner {
        target: TargetRef,
        owner: PlayerId,
    },
    MoveHandsToLibraries {
        players: Vec<PlayerId>,
        mode: vizier_rules::HandLibraryTransfer,
        maximum: u16,
    },
    TapTargetForManaValue {
        target: TargetRef,
        player: PlayerId,
        kind: ManaKind,
    },
    CounterStackObject {
        target: TargetRef,
    },
    RegenerateObject {
        target: TargetRef,
    },
    ArmDelayedTriggerAfterTargetDestruction {
        target: TargetRef,
        combatant: ObjectReference,
        ability: AbilityDefId,
        regeneration_allowed: bool,
        duration: DurationKind,
    },
    BindReanimatedAura {
        ability: AbilityDefId,
        controller: PlayerId,
        tapped: bool,
    },
    SetObjectTapped {
        target: TargetRef,
        tapped: bool,
    },
    SetObjectsTapped {
        objects: Vec<ObjectReference>,
        tapped: bool,
    },
    AttachmentTapState {
        tapped: bool,
    },
    CoordinatedLandSelection {
        players: Vec<PlayerId>,
        controller: PlayerId,
    },
    GrantExtraTurn {
        player: PlayerId,
    },
    InspectObject {
        viewer: PlayerId,
        target: TargetRef,
    },
    InspectHand {
        viewer: PlayerId,
        player: PlayerId,
        random_card: bool,
    },
    PlotCard {
        target: TargetRef,
        player: PlayerId,
    },
    PlotLibraryTop {
        player: PlayerId,
        count: u16,
    },
    InspectLibraryTop {
        viewer: PlayerId,
        player: PlayerId,
        count: u16,
    },
    InspectLibraryObjects {
        viewer: PlayerId,
        player: PlayerId,
        objects: Vec<ObjectReference>,
    },
    BatchSacrifice {
        objects: Vec<ObjectReference>,
    },
    ObjectSelection {
        player: PlayerId,
        objects: Vec<ObjectReference>,
        count: i64,
        library_owner: Option<PlayerId>,
        policy: vizier_rules::LibrarySelectionPolicy,
    },
    ConductVote {
        player: PlayerId,
        objects: Vec<ObjectReference>,
        domain: vizier_rules::VoteDomain,
    },
    Clash {
        player: vizier_core::PlayerId,
        repeat_process: bool,
    },
    Explore {
        explorer: TargetRef,
    },
    LoseGame {
        player: PlayerId,
    },
    WinIfArtifactNameGroupAtLeast {
        player: PlayerId,
        minimum: u32,
    },
    SearchBasicLandToBattlefield {
        player: PlayerId,
        tapped: bool,
    },
    RegionCardSelection(crate::state::RegionCardMoveInstruction),
    PublicLibraryPiles(crate::state::PublicLibraryPileRequest),
    CounterDistribution(crate::state::CounterDistributionInstruction),
    BoundedPlayerDraws(crate::state::BoundedDrawBatch),
    OfferCraftedCreatureAttacking {
        player: PlayerId,
    },
    MillAllThenReturnEvenCreature {
        player: PlayerId,
        count: u16,
    },
    MillUntilAndReanimate {
        player: PlayerId,
        maximum_arrivals: i64,
    },
    SimultaneousSacrifice(crate::state::SimultaneousSacrificeInstruction),
    SearchRegion {
        library_owner: PlayerId,
        decision_player: PlayerId,
        source: ObjectLocation,
        destination: ObjectLocation,
        count: u16,
    },
    ShuffleLibrary(crate::state::LibraryShuffle),
    ReorderLibrary(crate::state::LibraryReorder),
    Exploit {
        target: TargetRef,
    },
    SacrificeObject {
        target: TargetRef,
    },
    InspectedLibraryCardToHand {
        player: PlayerId,
        count: u16,
        remainder: vizier_content_magic::inspected_library_hand::Remainder<ObjectLocation>,
    },
    ChooseInspectedLibraryTopPlacement {
        player: PlayerId,
        card_type: vizier_content_magic::PermanentType,
        tapped: bool,
        fallback: vizier_content_magic::inspected_top_placement::Fallback,
    },
    ReorderRegionTop {
        player: PlayerId,
        region: ObjectLocation,
        count: u16,
        destination: Option<ObjectLocation>,
    },
    Airbend {
        target: TargetRef,
    },
    WarpExileSource {
        target: TargetRef,
    },
    ExileTopForPlay {
        count: i64,
        maximum: u16,
        duration: vizier_rules::DurationKind,
        player: PlayerId,
    },
    RegisterTopExilePlayGrant {
        player: PlayerId,
    },
    RandomlyExileTopCards {
        player: PlayerId,
        source: ObjectLocation,
        destination: ObjectLocation,
        look: u16,
        count: u16,
    },
    MayShuffleLibrary {
        player: PlayerId,
        library_owner: PlayerId,
    },
    MoveTargetsToRegionInChosenOrder {
        player: PlayerId,
        targets: Vec<TargetRef>,
        destination: ObjectLocation,
    },
    OrderRegionCardsIntoRegion {
        player: PlayerId,
        source: ObjectLocation,
        destination: ObjectLocation,
        count: u16,
    },
    RepeatedRegionCardChoiceWithOptionalManaPayment {
        chooser: PlayerId,
        recipient: PlayerId,
        source: ObjectLocation,
        destination: ObjectLocation,
        mana_kind: crate::state::ManaKind,
        mana_amount: u32,
    },
    ExileObjectFaceDown {
        target: TargetRef,
        destination: ObjectLocation,
        controller: PlayerId,
    },
    TurnSourceFaceUp {
        target: TargetRef,
        plus_one_counter: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) struct ProgramCapture {
    pub tag: u16,
    pub value: ProgramCaptureValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) enum ProgramCaptureValue {
    Ability(AbilityDefId),
    Color(crate::state::Color),
    CreatureType(vizier_content_magic::SubtypeId),
    BasicLandType(vizier_content_magic::BasicLandType),
    Int(i64),
    Object(ObjectReference),
    Target(TargetRef),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) enum ProgramEffect {
    ResourcePayment(crate::state::ResourcePaymentInstruction),
    CopyCardCast {
        player: PlayerId,
        target: TargetRef,
        source: ObjectReference,
    },
    DrawCast {
        player: PlayerId,
        count: u16,
    },
    ExileTopAndPlay {
        player: PlayerId,
        count: u16,
    },
    Fight {
        first: TargetRef,
        second: TargetRef,
    },
    DamageFromEach(crate::game::damage::PowerDamageSources),
    RevealObjects {
        objects: Vec<ObjectReference>,
        viewers: Vec<PlayerId>,
    },
    RecordChosenValue {
        target: TargetRef,
        value: crate::state::DecisionValue,
    },
    ValueChoice {
        player: PlayerId,
        domain: vizier_rules::ScalarChoiceKind,
        result: u16,
        counter_source: Option<vizier_core::ObjectId>,
    },
    ConsultLibraryForNamedCard {
        player: PlayerId,
        name: CardNameId,
        initial_exile: u64,
    },

    Proposal(crate::state::EvaluatedProposal),
    CoreAction(CoreActionEffect),
    Damage {
        target: TargetRef,
        amount: i64,
    },
    DamageCannotBePreventedOrRedirectedIfCreature {
        target: TargetRef,
        amount: i64,
    },
    DamageEachPlayerUnlessPays {
        players: Vec<PlayerId>,
        amount: i64,
        colored_kind: ManaKind,
        generic_amount: i64,
    },
    DamageWithResult {
        target: TargetRef,
        amount: i64,
        result: u16,
    },
    GainLifeEqualToDamageDealtBoundedByRecipient {
        player: PlayerId,
        result: u16,
        target: TargetRef,
    },
    /// The resolved form, which the source's own ability may bound further by
    /// the mana of one kind spent on its variable cost.
    GainLifeFromResolvedDamageBoundedByRecipient {
        player: PlayerId,
        result: crate::state::DamageOutcome,
    },
    SetObjectTappedIfDamageDealtToTarget {
        object: ObjectReference,
        result: u16,
        target: TargetRef,
        tapped: bool,
    },
    CounterChange {
        target: TargetRef,
        counter_kind: i64,
        amount: i64,
    },
    RoomDoorChange {
        target: TargetRef,
        selection: vizier_content_magic::RoomUnlock,
        unlock: bool,
        player: vizier_core::PlayerId,
    },
    AdvanceClassLevel {
        target: TargetRef,
        level: u32,
    },
    SetStoredInteger {
        target: TargetRef,
        slot: u16,
        value: i64,
    },
    MarkLandWithCounterType {
        target: TargetRef,
        counter_kind: vizier_content_magic::CounterKind,
        land_type: vizier_content_magic::BasicLandType,
    },
    ArmCounterCleanup {
        counter_kind: vizier_content_magic::CounterKind,
    },
    LifeChange {
        player: PlayerId,
        amount: i64,
    },
    ExchangeLifeTotals {
        players: [PlayerId; 2],
        maximum_difference: Option<u64>,
    },
    DrawRevealDiscardUnlessCardTypes {
        player: PlayerId,
        allowed_type_mask: u8,
    },
    ResolveRandomBinaryOutcome {
        ability: AbilityDefId,
        repeating_life_stakes: bool,
    },
    SampleFixedCoinBatch {
        ability: AbilityDefId,
        count: u16,
    },
    StartCalledCoinSeries {
        ability: AbilityDefId,
    },
    SampleUncalledCoinsPerObject {
        objects: Vec<ObjectReference>,
        regeneration_allowed: bool,
    },
    RequireSourceAttackAtRandomOpponent {
        maximum_players: u16,
    },
    PlaceRandomMissingCounter {
        recipient: ObjectReference,
        kinds: vizier_rules::RandomMissingCounterKinds,
    },
    CoinFlipTargetSacrifice {
        target: TargetRef,
    },
    RepeatCoinFlipDamage {
        controller: PlayerId,
        opponent: TargetRef,
    },
    ChangeCombatMembership {
        kind: super::super::combat_effect::MembershipChange,
        objects: Vec<ObjectReference>,
    },
    CounterTargetUnlessControllerPays {
        target: TargetRef,
        amount: i64,
        tap_mana_lands_if_unpaid: bool,
        empty_mana_pool_if_unpaid: bool,
    },
    CounterTargetUnlessControllerPaysAlternatives {
        target: TargetRef,
        colored: crate::state::Color,
        generic_amount: i64,
        tap_mana_lands_if_unpaid: bool,
        empty_mana_pool_if_unpaid: bool,
    },
    AttachedObjectDestructionPayment {
        target: ObjectReference,
        mana_amount: i64,
        life_amount: i64,
    },
    CopyStackObject {
        loyalty_x: bool,
        source: ObjectReference,
        count: u16,
    },
    CopyTargetSpell {
        target: TargetRef,
        replace_colors: bool,
        colors: ColorSet,
        may_choose_new_targets: bool,
    },
    BecomeCopyOfTarget {
        target: TargetRef,
        copy_colors: bool,
        retain_source_ability: bool,
    },
    Destroy {
        selection: DestroySelection,
        regeneration_allowed: bool,
    },
    DestroyWithResult {
        objects: Vec<ObjectReference>,
        regeneration_allowed: bool,
        result: u16,
    },
    MoveObjectsWithResult {
        objects: Vec<ObjectReference>,
        destination: crate::state::ObjectLocation,
        controller: Option<PlayerId>,
        enters_tapped: bool,
    },
    ZoneMoveThen {
        movement: crate::state::EvaluatedZoneMove,
        effects: Vec<crate::state::EvaluatedProposal>,
    },
    RelocateObject {
        target: TargetRef,
        destination: ObjectLocation,
        controller: PlayerId,
        followups: RelocationEffects,
    },
    MoveAttachedObject {
        source: TargetRef,
        destination: ObjectLocation,
        controller: PlayerId,
        tapped: bool,
    },
    GraveyardAttachmentChoice {
        player: PlayerId,
        source: ObjectReference,
        candidates: Vec<ObjectReference>,
        optional: bool,
    },
    MayAttachObject {
        player: PlayerId,
        source: ObjectReference,
        candidates: Vec<ObjectReference>,
    },
    ChangeTextWords {
        target: TargetRef,
        domain: TextWordDomain,
    },
    TapLandsControlledByTargetPlayer {
        target: TargetRef,
        mana_ability_only: bool,
    },
    EmptyTargetPlayerManaPool {
        target: TargetRef,
    },
    ForcedLandManaTransfer {
        target: TargetRef,
        maximum: u16,
    },
    PartitionDefendersAndRestrictBlocks,
    ReplaceBlockDeclarationWithRandomPiles {
        controller: PlayerId,
    },
    ControlPlayerToPlayChosenHandCard {
        player: PlayerId,
    },
    EqualizeLandHandCreatureCounts {
        players: Vec<PlayerId>,
        maximum: u16,
    },
    MayCastCreatureCardFaceDown {
        player: PlayerId,
        maximum: u16,
    },
    ResolveCascade,
    ResolveDiscover {
        player: PlayerId,
        limit: i64,
    },
    ResolveMadness,
    MiracleCastInstruction,
    ResolveRebound,
    CipherEncode,
    CipherCastCopy,
    ChooseTappedState {
        target: TargetRef,
    },
    PhaseOutUntilSourceLeaves {
        target: TargetRef,
        phase_in_tapped: bool,
    },
    ExileGroupUntilNextEndStep {
        target: TargetRef,
    },
    ReturnDelayedExileGroup {
        target: TargetRef,
    },
    ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps {
        target: TargetRef,
        include_attached_auras_and_untap_release: bool,
        require_live_source: bool,
    },
    ImprintExiledTarget {
        target: TargetRef,
    },
    Haunt {
        card: crate::state::ObjectReference,
        target: TargetRef,
    },
    Champion {
        source: crate::state::TargetRef,
        chosen: Vec<crate::state::ObjectReference>,
    },
    ReturnChampion {
        target: crate::state::TargetRef,
    },
    RetainExiledTargetForSource {
        target: TargetRef,
    },
    SacrificeSourceAndReturnLinkedExiles {
        target: TargetRef,
    },
    JobSelect {
        definition: vizier_content_magic::TokenDefId,
        controller: vizier_core::PlayerId,
    },
    TokenCreationWithSourceAttachment {
        definition: TokenDefId,
        controller: PlayerId,
    },
    TokenCreationAttached {
        definition: TokenDefId,
        controller: PlayerId,
        target: TargetRef,
    },
    CreateToken {
        definition: TokenDefId,
        creation_colors: Option<vizier_content_magic::ColorSet>,
        controller: PlayerId,
        count: u16,
        tapped: bool,
        attacking: bool,
    },
    Embalm {
        definition: TokenDefId,
        controller: PlayerId,
        copied: ObjectReference,
    },
    CopyObjectTokens {
        copied: ObjectReference,
        definition: vizier_content_magic::TokenDefId,
        controller: PlayerId,
        count: u16,
    },
    CopyObjectWithBaseStats {
        token_characteristics: bool,
        definition: TokenDefId,
        controller: PlayerId,
        copied: ObjectReference,
        power: i64,
        toughness: i64,
    },
    CreateCopyToken {
        definition: TokenDefId,
        controller: PlayerId,
        target: TargetRef,
    },
    AttackingCopies {
        source: ObjectReference,
        definition: TokenDefId,
        ability: AbilityDefId,
        defending_player: PlayerId,
    },
    CreateContinuousEffect {
        resolution: Option<vizier_content_magic::ProgramId>,
        ability: AbilityDefId,
        duration: DurationKind,
        captures: Vec<ProgramCapture>,
    },
    AttachmentContinuousEffect {
        resolution: Option<vizier_content_magic::ProgramId>,
        ability: AbilityDefId,
        duration: DurationKind,
        captures: Vec<ProgramCapture>,
    },
    CreateReplacementEffect {
        ability: AbilityDefId,
        duration: DurationKind,
        captures: Vec<ProgramCapture>,
    },
    RestrictObjectUntap {
        target: TargetRef,
        duration: DurationKind,
    },
    ScheduleProgram {
        ability: AbilityDefId,
        boundary: vizier_rules::ScheduleBoundaryKind,
        captures: Vec<ProgramCapture>,
    },
    ProgramForObjectControllerSchedule {
        ability: AbilityDefId,
        boundary: vizier_rules::ScheduleBoundaryKind,
        object: ObjectReference,
        captures: Vec<ProgramCapture>,
    },
    ScheduleCancellableProgram {
        ability: AbilityDefId,
        boundary: vizier_rules::ScheduleBoundaryKind,
        payer: PlayerId,
        cost: u32,
        captures: Vec<ProgramCapture>,
    },
    CreateDelayedTriggeredAbility {
        next_spell: bool,
        ability: AbilityDefId,
        subject: TargetRef,
        duration: DurationKind,
        captures: Vec<ProgramCapture>,
    },
    CreateRuleEffect {
        rule: vizier_rules::CapturedRuleKind,
        subject: crate::game::rule_query_effect::Subject,
        duration: DurationKind,
    },
    CreatePreventionShield {
        target: TargetRef,
        amount: i64,
    },
    PreventionShieldWithCounterRider {
        target: TargetRef,
        amount: i64,
        counter_kind: i64,
        ability: AbilityDefId,
    },
    PreventControllerDamageFromFlyingCreatures,
    CreatePreventionPaymentPermission {
        target: TargetRef,
        cost: u32,
        color: Option<ManaKind>,
        colored_cost: u32,
        source_only: bool,
        amount: i64,
    },
    CreateLifePaidManaPermission {
        player: PlayerId,
        life_cost: u32,
        mana_kind: ManaKind,
        mana_amount: u32,
        duration: DurationKind,
    },
    AnyPlayerMaySacrificePermanentsOrTakeDamage {
        source: ObjectReference,
        candidates: Vec<ObjectReference>,
        count: u16,
        damage: i64,
        batch: Option<crate::game::batch_optional_payments::Spec>,
    },
    ChooseAndDestroyOneObject {
        player: PlayerId,
        candidates: Vec<ObjectReference>,
        regeneration_allowed: bool,
        optional: bool,
    },
    CreateDyingCreatureExileReplacement {
        target: TargetRef,
        duration: DurationKind,
    },
    DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount {
        targets: Vec<TargetRef>,
        maximum: u16,
    },
    DestroyObjectsThenDamageControllersUnlessPaid {
        objects: Vec<ObjectReference>,
        regeneration_allowed: bool,
        damage: i64,
        payment: i64,
    },
    LifePaymentProtectedObjectSet {
        objects: Vec<ObjectReference>,
        regeneration_allowed: bool,
        life: i64,
    },
    CombatTargetPayment {
        ability: AbilityDefId,
        full_payment: i64,
        partial_payment: i64,
        targets: Vec<TargetRef>,
        unpaid_blockers_gain_first_strike: bool,
        color: Option<crate::state::Color>,
    },
    CreateChosenSourcePreventionShield {
        filter: ChosenSourceFilter,
    },
    CreateChosenSourceObjectPreventionShield {
        target: TargetRef,
    },
    ChosenSourceDamageHalfPrevention,
    CreateSourceDamagePreventionShield,
    CreateChosenSourceDamageRedirection {
        target: TargetRef,
    },
    PreventChosenSourceDamageToTarget {
        target: TargetRef,
    },
    CreateChosenSourceDamageReflection,
    CreateDamageRedirectionToPlayer {
        target: TargetRef,
        player: PlayerId,
        amount: i64,
    },
    RedirectAttachedDamageToTarget {
        target: TargetRef,
    },
    CreateChosenUnblockedCombatPreventionShield {
        unprevented: i64,
    },
    CreateChosenSourcePreventionAndLifeShield,
    CombatShield,
    CreateObjectCombatDamagePrevention {
        target: TargetRef,
    },
    CreateSourceCombatDamagePrevention {
        target: TargetRef,
    },
    CreateObjectDamagePrevention {
        target: TargetRef,
    },
    DealSacrificedCreaturesPowerDamageAndExile {
        target: TargetRef,
        creatures: Vec<ObjectReference>,
        source: ObjectReference,
    },
    PreventPlayerDamageFromAttackingCreaturesWithoutFlying {
        player: PlayerId,
    },
    ReassignDefendingBlocker {
        target: TargetRef,
    },
    ReassignSpellTarget {
        target: TargetRef,
    },
    ReanimateTargetOnSourceHost {
        attachment: TargetRef,
        source: ObjectReference,
    },
    AttachTargetToTarget {
        attachment: TargetRef,
        target: TargetRef,
    },
    DetachSource,
    DetachAttachedObject,
    ReversibleAuraForm {
        target: TargetRef,
    },
    AttachSourceToTarget {
        target: TargetRef,
    },
    ReassignBlocksBetweenAttackers {
        first: TargetRef,
        second: TargetRef,
    },
    ForceBlockAllAttackers {
        target: TargetRef,
    },
    DestroySourceThenDamageControllerIfDestroyed {
        target: TargetRef,
        controller: PlayerId,
        regeneration_allowed: bool,
        damage: i64,
    },
}

impl ProgramEffect {
    pub(in crate::game) const fn core_action(&self) -> Option<&CoreActionEffect> {
        match self {
            Self::CoreAction(action) => Some(action),
            _ => None,
        }
    }

    pub(in crate::game) fn live_effect_count(&self) -> usize {
        match self {
            Self::CoreAction(CoreActionEffect::Awaken { .. }) => 3,
            Self::CoreAction(CoreActionEffect::Earthbend { .. }) => 4,
            Self::MarkLandWithCounterType { .. }
            | Self::ExileGroupUntilNextEndStep { .. }
            | Self::ForceBlockAllAttackers { .. }
            | Self::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::RememberLinkedExilePayment,
                ..
            }
            | Self::CreatePreventionPaymentPermission {
                source_only: true, ..
            } => 2,
            Self::RelocateObject { followups, .. } => {
                usize::from(followups.granted.is_some())
                    + usize::from(followups.exile_on_departure)
                    + usize::from(followups.counter_change.is_some())
                    + 2 * usize::from(followups.unearth.is_some())
            }
            Self::CoreAction(
                CoreActionEffect::Airbend { .. }
                | CoreActionEffect::RelocateWithAttachmentChoice { .. }
                | CoreActionEffect::PlotCard { .. }
                | CoreActionEffect::Bolster { .. }
                | CoreActionEffect::AttackingTokenBatchWithDelayedSacrifice { .. }
                | CoreActionEffect::CreationBatchWithDelayedEffect { .. }
                | CoreActionEffect::TokenCopyWithKeywordException { .. }
                | CoreActionEffect::Amass { .. }
                | CoreActionEffect::CreateTokenWithAttachmentCounters { .. }
                | CoreActionEffect::RegenerateObject { .. }
                | CoreActionEffect::ArmDelayedTriggerAfterTargetDestruction { .. }
                | CoreActionEffect::BindReanimatedAura { .. }
                | CoreActionEffect::ObjectSetZoneChange {
                    procedure:
                        ObjectSetZoneChange::BattlefieldArrivalsWithControlLoss { .. }
                        | ObjectSetZoneChange::ExileAndReturnAtNextEndStep { .. },
                    ..
                }
                | CoreActionEffect::LibraryTopChoiceAfterDraw { .. }
                | CoreActionEffect::ThisTurnDrawnCardsLifeSettlement { .. }
                | CoreActionEffect::TargetHandDiscardByChooser { .. }
                | CoreActionEffect::LoseLifeDiscardAndSacrificeFraction { .. }
                | CoreActionEffect::EachPlayerMayDiscardUpToThenDamage { .. }
                | CoreActionEffect::CoordinatedLandSelection { .. },
            )
            | Self::ArmCounterCleanup { .. }
            | Self::CreateContinuousEffect { .. }
            | Self::AttachmentContinuousEffect { .. }
            | Self::CreateReplacementEffect { .. }
            | Self::RestrictObjectUntap { .. }
            | Self::ScheduleProgram { .. }
            | Self::ProgramForObjectControllerSchedule { .. }
            | Self::ScheduleCancellableProgram { .. }
            | Self::CreateDelayedTriggeredAbility { .. }
            | Self::PhaseOutUntilSourceLeaves { .. }
            | Self::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps { .. }
            | Self::ImprintExiledTarget { .. }
            | Self::Haunt { .. }
            | Self::Champion { .. }
            | Self::RetainExiledTargetForSource { .. }
            | Self::CreateRuleEffect { .. }
            | Self::ChangeTextWords { .. }
            | Self::CreatePreventionPaymentPermission { .. }
            | Self::CreateLifePaidManaPermission { .. }
            | Self::CreateDyingCreatureExileReplacement { .. }
            | Self::CreateChosenSourcePreventionShield { .. }
            | Self::CreateChosenSourceObjectPreventionShield { .. }
            | Self::ChosenSourceDamageHalfPrevention
            | Self::CreateSourceDamagePreventionShield
            | Self::CreateChosenSourceDamageRedirection { .. }
            | Self::PreventChosenSourceDamageToTarget { .. }
            | Self::RedirectAttachedDamageToTarget { .. }
            | Self::CreateChosenSourceDamageReflection
            | Self::CreateDamageRedirectionToPlayer { .. }
            | Self::CreateChosenUnblockedCombatPreventionShield { .. }
            | Self::CreateChosenSourcePreventionAndLifeShield
            | Self::CombatShield
            | Self::CreateObjectCombatDamagePrevention { .. }
            | Self::CreateSourceCombatDamagePrevention { .. }
            | Self::CreateObjectDamagePrevention { .. }
            | Self::PartitionDefendersAndRestrictBlocks
            | Self::ReplaceBlockDeclarationWithRandomPiles { .. }
            | Self::ControlPlayerToPlayChosenHandCard { .. }
            | Self::EqualizeLandHandCreatureCounts { .. }
            | Self::PreventControllerDamageFromFlyingCreatures
            | Self::PreventPlayerDamageFromAttackingCreaturesWithoutFlying { .. } => 1,
            Self::CreatePreventionShield { amount, .. } => usize::from(*amount > 0),
            Self::PreventionShieldWithCounterRider { amount, .. } => 2 * usize::from(*amount > 0),
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) enum DestroySelection {
    Target(TargetRef),
    Objects(Vec<ObjectReference>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) struct RelocationEffects {
    pub attacking: Option<crate::game::ninjutsu::AttackingEntry>,
    pub granted: Option<(vizier_content_magic::AbilityDefId, u32)>,
    pub exile_on_departure: bool,
    pub counter_change: Option<(i64, i64)>,
    pub unearth: Option<vizier_content_magic::AbilityDefId>,
    pub suspect: bool,
}
