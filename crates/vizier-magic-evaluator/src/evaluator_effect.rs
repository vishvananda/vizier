//! Typed effects emitted by verified rule programs.

use vizier_content_magic::{AbilityDefId, CardNameId, ColorSet, TextWordDomain, TokenDefId};
use vizier_core::PlayerId;
use vizier_rules::DurationKind;

use crate::state::{ManaKind, ObjectLocation, ObjectReference, TargetRef};

pub use crate::state::ChosenSourceFilter;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectSetZoneChange {
    Discard,
    /// The cards in hands are discarded and the permanents sacrificed as one
    /// event.
    SacrificeAndDiscard,
    /// The ordered sets of cards bound for their owners' graveyards.
    IntoOwnersGraveyards,
    ExileAndDraw,
    BattlefieldArrivalsWithControlLoss {
        ability: AbilityDefId,
    },
    ExileAndReturnAtNextEndStep {
        ability: AbilityDefId,
    },
    /// One move to one end of each owner's library, in the order of the set.
    IntoOwnersLibraries {
        edge: crate::state::LibraryEdge,
    },
    /// One move to the bottom of each owner's library, in a random order.
    RandomBottomOfOwnersLibraries,
    /// One ordered set for each end, stored consecutively.
    BothEndsOfOwnersLibraries {
        top_count: usize,
    },
}

/// Filter vocabulary for a public hand-selection action. The legacy exclusion
/// mask and the positive spell-type operand are deliberately disjoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandDiscardFilter {
    ExcludedTypes(u8),
    SpellTypes(vizier_rules::RevealedHandSpellTypes),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreActionEffect {
    PerpetualChange {
        objects: Vec<ObjectReference>,
        change: crate::payloads::PerpetualRequest,
    },
    ConjureCards {
        player: PlayerId,
        count: u16,
        zone: vizier_rules::ConjureZone,
        /// Which definition of the ability.
        which: u8,
    },
    DoubleTeam,
    RecordSourceDirection(vizier_content_magic::SeatDirection),
    ConjureDuplicate {
        player: PlayerId,
        objects: Vec<ObjectReference>,
        count: u16,
        zone: vizier_rules::ConjureZone,
    },
    EmblemCreation {
        player: PlayerId,
        ability: AbilityDefId,
    },
    /// The Ring tempts `player`, who chose `bearer` (rule 701.54a).
    RingTemptation {
        player: PlayerId,
        bearer: Option<ObjectReference>,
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
    /// A choice of one card from outside the game (rule 400.11).
    ChooseOutsideCard(crate::state::OutsideCardInstruction),
    DiscardUnlessWaterbend(crate::state::ManaPaymentInstruction),
    AttackingTokenBatchWithDelayedSacrifice {
        definition: TokenDefId,
        controller: PlayerId,
        count: u16,
        ability: AbilityDefId,
        boundary: vizier_rules::ScheduleBoundaryKind,
    },
    CreateCopiesForEachOpponent {
        copied: ObjectReference,
        definition: TokenDefId,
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
    /// Each affected permanent becomes a copy of the copied object (707.2).
    BecomeCopy {
        affected: Vec<ObjectReference>,
        /// At most one object. With none, nothing happens.
        copied: Vec<ObjectReference>,
        duration: DurationKind,
        /// The copy keeps the ability that resolves (707.9a).
        retain_ability: bool,
        /// The listed copiable exceptions.
        definition: Option<TokenDefId>,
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
    /// The source took the once-each-turn action of this ability.
    TakeAbilityAction {
        ability: vizier_content_magic::AbilityDefId,
    },
    /// Rule 731.1: the game gains the day or the night designation.
    MakeDayOrNight {
        night: bool,
    },
    /// Rules 311.7 and 701.31: `player` planeswalks, or chaos ensues. Only the
    /// planar controller does either.
    /// Rule 701.51.
    OpenAttraction {
        player: PlayerId,
        count: u32,
    },
    Planar {
        player: PlayerId,
        act: crate::payloads::PlanarAct,
    },
    /// An instruction on cards of the planar deck of `player`.
    PlanarDeck {
        player: PlayerId,
        cards: Vec<ObjectReference>,
        act: crate::payloads::PlanarDeckAct,
    },
    /// The controller gave a promised gift (rule 702.174a).
    RecordGivenGift,
    Ascend {
        player: PlayerId,
    },
    TakeInitiative {
        player: PlayerId,
    },
    IncreaseSpeed {
        player: PlayerId,
    },
    ReduceSpeed {
        player: PlayerId,
        amount: i64,
        floor: i64,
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
    PlaceTargetFromLibraryTop {
        target: TargetRef,
        destination: ObjectLocation,
        controller: PlayerId,
        from_top: u32,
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
        /// The Army that an earlier selection instruction chose.
        chosen: Option<vizier_core::ObjectId>,
    },
    CreateTokensByChosenSubtype {
        object: ObjectReference,
        controller: PlayerId,
        count: u16,
        colors: ColorSet,
        size: Option<i64>,
    },
    CreateTokensWithEntryCounters {
        definition: TokenDefId,
        controller: PlayerId,
        count: u16,
        /// The object that each token is a copy of.
        copied: Option<ObjectReference>,
        /// The runtime tag of the kind of counter.
        counter: i64,
        /// How many counters each token enters with.
        amount: i64,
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
    ManifestPile {
        objects: Vec<ObjectReference>,
        player: PlayerId,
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
    CompleteManifestDread {
        players: Vec<PlayerId>,
        chosen: Vec<ObjectReference>,
    },
    ManifestCards {
        rule: crate::state::RuleTag,
        objects: Vec<ObjectReference>,
        controller: PlayerId,
        tapped: bool,
        /// Each card enters under the control of its owner.
        under_owner: bool,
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
        under_owner: bool,
    },
    /// Cards that enter the battlefield together. `counted` pairs a set of
    /// them with a counter kind and number.
    ConditionalEntry {
        objects: Vec<ObjectReference>,
        owners_control: bool,
        tapped: Vec<ObjectReference>,
        counted: Vec<(Vec<ObjectReference>, i64, i64)>,
    },
    /// Cards that enter the battlefield together, attached to `host`.
    AttachedEntry {
        objects: Vec<ObjectReference>,
        /// `None` is a host that the program could not name.
        host: Option<ObjectReference>,
        owners_control: bool,
        /// Each card takes one permanent of this set and not `host`.
        among: Option<Vec<ObjectReference>>,
    },
    /// The resolving spell moves itself to this zone now.
    MoveResolvingSpell {
        destination: vizier_rules::SpellExitZone,
    },
    ReturnCardTransformed {
        target: TargetRef,
        controller: PlayerId,
        tapped: bool,
        /// The object or player the card enters attached to.
        host: Option<TargetRef>,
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
    HarnessObject {
        target: TargetRef,
    },
    SolveCase {
        target: TargetRef,
    },
    Specialize {
        target: TargetRef,
        /// The index of the color, or -1 to unspecialize.
        color: i64,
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
    TurnFaceDown {
        target: TargetRef,
        profile: vizier_rules::FaceDownCreature,
    },
    ReturnTargetAndOwnedAurasToOwnersHands {
        target: TargetRef,
        player: PlayerId,
        colors: ColorSet,
    },
    ReturnSourceAuraAttachedToObject {
        host: ObjectReference,
    },
    /// Put these cards onto the battlefield at once, each with the entry
    /// counters, under its owner's control or the ability controller's.
    ReturnWithCounters {
        objects: Vec<ObjectReference>,
        owners_control: bool,
        tapped: bool,
        counter: i64,
        amount: i64,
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
        /// `None` moves every counter of every kind, without a count.
        counter: Option<crate::state::CounterKindId>,
        count: i64,
    },
    /// Rule 122.1: one more counter of each kind that the recipient has.
    GiveAnotherOfEachCounter {
        recipient: TargetRef,
    },
    DuplicateDepartedCounters {
        donor: ObjectReference,
        destination: TargetRef,
        maximum: u16,
    },
    AdjustExistingCounters(crate::state::CounterAdjustmentInstruction),
    CounterChoice(crate::state::CounterChoiceInstruction),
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
    PhaseOutObjects {
        objects: Vec<ObjectReference>,
    },
    PhaseInObjects {
        objects: Vec<ObjectReference>,
    },
    TurnExiledCardsFaceUp {
        objects: Vec<ObjectReference>,
    },
    GainSuspend {
        objects: Vec<ObjectReference>,
        only_if_lacking: bool,
    },
    PlotExiledCards {
        objects: Vec<ObjectReference>,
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
    /// Counter or exile each object of this set that is on the stack.
    SweepStackObjects {
        objects: Vec<ObjectReference>,
        counter: bool,
    },
    CounterStackObject {
        target: TargetRef,
        destination: Option<vizier_rules::CounterDestination>,
    },
    RememberPlayer {
        player: PlayerId,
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
    GrantExtraTurnAfterNext {
        player: PlayerId,
    },
    ControlPlayer {
        controller: PlayerId,
        player: PlayerId,
        span: crate::state::ControlSpan,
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
    InspectHandObjects {
        viewer: PlayerId,
        player: PlayerId,
        objects: Vec<ObjectReference>,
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
    AttachObjects {
        attachments: Vec<ObjectReference>,
        target: TargetRef,
    },
    UnattachObjects {
        attachments: Vec<ObjectReference>,
    },
    ObjectSelection {
        player: PlayerId,
        objects: Vec<ObjectReference>,
        count: i64,
        library_owner: Option<PlayerId>,
        policy: vizier_rules::LibrarySelectionPolicy,
        by_chance: bool,
        test: Option<crate::state::SelectionTest>,
        /// The selection searches its library (rule 701.23).
        search: bool,
    },
    ConductVote {
        player: PlayerId,
        objects: Vec<ObjectReference>,
        domain: vizier_rules::VoteDomain,
    },
    Clash {
        player: vizier_core::PlayerId,
        repeat_process: bool,
        /// The opponent of a clash that no one chooses.
        opponent: Option<vizier_core::PlayerId>,
    },
    Explore {
        explorer: TargetRef,
    },
    LoseGame {
        player: PlayerId,
    },
    WinGame {
        player: PlayerId,
    },
    /// CR 724.1.
    EndTheTurn,
    /// Rule 724.2.
    EndCombatPhase,
    /// Rule 702.26.
    PhaseInCreatures,
    /// The two permanents whose controllers change places (CR 701.12b).
    ExchangeControl {
        objects: Vec<ObjectReference>,
    },
    /// Each permanent goes to the player at the same place of `players`, all
    /// at the same time.
    PassControl {
        objects: Vec<ObjectReference>,
        players: Vec<PlayerId>,
    },
    SkipTurnPart {
        player: PlayerId,
        part: vizier_rules::TurnSkipPart,
        count: u16,
    },
    AddTurnPhases {
        phases: vizier_rules::AddedPhaseSet,
        count: u32,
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
    DistributeCopiedCounterKinds {
        chooser: PlayerId,
        holders: Vec<vizier_core::ObjectId>,
        recipients: Vec<vizier_core::ObjectId>,
    },
    CounterDistribution(crate::state::CounterDistributionInstruction),
    Bidding(Box<crate::state::BiddingInstruction>),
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
    PlayersObjectSelection(crate::state::PlayersObjectSelectionInstruction),
    SearchRegion {
        library_owner: PlayerId,
        decision_player: PlayerId,
        source: ObjectLocation,
        destination: ObjectLocation,
        count: u16,
    },
    ShuffleLibrary(crate::state::LibraryShuffle),
    ShuffleGraveyard(PlayerId),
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
    /// Exile these cards face down (rule 406.3). Only `viewer` may look at
    /// them.
    ExileSetFaceDown {
        objects: Vec<ObjectReference>,
        viewer: ExileViewer,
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

/// Who may look at cards that an instruction exiles face down (rule 406.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExileViewer {
    Nobody,
    /// This player may look at every one of them.
    Player(PlayerId),
    /// This player looked in the same resolution, and keeps what they know.
    Looker(PlayerId),
    /// The owner's foretell cost is the mana cost less two generic mana.
    ForetoldLessTwo(PlayerId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramCapture {
    pub tag: u16,
    pub value: ProgramCaptureValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramCaptureValue {
    Ability(AbilityDefId),
    Color(crate::state::Color),
    CardName(vizier_content_magic::CardNameId),
    CreatureType(vizier_content_magic::SubtypeId),
    BasicLandType(vizier_content_magic::BasicLandType),
    Int(i64),
    Object(ObjectReference),
    ObjectSet(Vec<ObjectReference>),
    Target(TargetRef),
}

/// Whom the tokens of one creation enter attacking (rule 508.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenAttack {
    Not,
    /// The controller chooses a defender for each.
    Chosen,
    /// The player that the effect states.
    Stated(PlayerId),
    /// That player or a planeswalker of that player, as the controller
    /// chooses.
    Side(PlayerId),
    /// The tokens enter blocking this attacking creature (rule 509.4).
    Blocking(vizier_core::ObjectId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramEffect {
    ResourcePayment(crate::state::ResourcePaymentInstruction),
    /// Let a player play the cards of a set until a duration ends.
    GrantPlay(Box<crate::payloads::PlayGrantRequested>),
    ManaPayment(crate::state::ManaPaymentInstruction),
    CopyCardCast {
        player: PlayerId,
        target: TargetRef,
        source: ObjectReference,
    },
    DrawCast {
        player: PlayerId,
        count: u16,
    },
    OfferPlays {
        player: PlayerId,
        cards: Vec<vizier_core::ObjectId>,
        plays: u16,
        offer: crate::state::OfferCast,
    },
    ExileTopAndPlay {
        player: PlayerId,
        count: u16,
    },
    Fight {
        first: TargetRef,
        second: TargetRef,
    },
    DamageFromEach(crate::payloads::PowerDamageSources),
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
        counter_source: Option<crate::state::CounterHolder>,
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
        /// `None` locks the chosen door if it is unlocked and unlocks it if
        /// it is locked.
        unlock: Option<bool>,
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
    /// Flip this many coins and capture the number of heads (rule 705).
    /// `caller` is the player who calls each flip, and wins it on heads. An
    /// uncalled flip has none (rule 705.2). `calls` holds the call of each
    /// flip, true for heads. With `until_loss` the caller is asked before
    /// each flip and the first loss ends the series.
    FlipCoins {
        count: u16,
        caller: Option<PlayerId>,
        calls: Vec<bool>,
        until_loss: bool,
    },
    /// Roll the planar die (rule 901.9).
    RollPlanarDie {
        player: PlayerId,
    },
    /// Roll one die and capture the result (rule 706).
    RollDie {
        player: PlayerId,
        sides: u32,
        /// How many dice the roll has before it keeps the highest.
        dice: u16,
    },
    /// Roll several dice at once and capture the numbers of the roll.
    RollDice {
        player: PlayerId,
        sides: u32,
        dice: u16,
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
        kind: vizier_rules::CombatMembershipKind,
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
        may_choose_new_targets: bool,
        /// The player who controls the copies, when that is not the
        /// controller of the effect (rule 707.10).
        controller: Option<PlayerId>,
        /// The definition that lists the exceptions of the copy (rule 707.9).
        exceptions: Option<vizier_content_magic::TokenDefId>,
        /// The exceptions apply only to a copy of a permanent spell.
        permanent_exceptions: bool,
    },
    /// One copy for each new target (rules 707.10d and 707.10e).
    CopyStackObjectForEach {
        source: ObjectReference,
        /// Who controls the copies. Absent, the controller of the effect.
        copier: Option<PlayerId>,
        /// The named recipients; absent, every legal one.
        named: Option<Vec<ObjectReference>>,
        exceptions: Option<vizier_content_magic::TokenDefId>,
    },
    /// The resolving spell copies itself; `copier` controls the copy and may
    /// choose new targets for it (rules 707.10 and 707.10c).
    CopyResolvingSpell {
        copier: PlayerId,
    },
    /// The controller copies the spell and an opponent of that player copies
    /// it too (rule 702.144a).
    DemonstrateCopy {
        source: ObjectReference,
    },
    CopyTargetSpell {
        target: TargetRef,
        replace_colors: bool,
        colors: ColorSet,
        may_choose_new_targets: bool,
        controller: Option<PlayerId>,
        exceptions: Option<vizier_content_magic::TokenDefId>,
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
        /// The counter kind and the number of counters that each object
        /// enters with.
        entry_counters: Option<(i64, i64)>,
        /// A face-down exile, with the player who may look at the cards.
        face_down: Option<ExileViewer>,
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
        until_end_of_turn: bool,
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
    /// Damage can't be prevented for the rest of the turn (rule 615.12).
    ForbidDamagePrevention {
        /// The rule is about the damage of the spell that makes it.
        own_damage: bool,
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
    ExileSetUntilSourceLeaves {
        objects: Vec<crate::state::ObjectReference>,
        /// The cards return when an opponent becomes the monarch, not when
        /// the source leaves the battlefield.
        until_monarch: bool,
        followup: Option<vizier_rules::LinkedExileSetFollowup>,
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
        /// The X of a token definition whose power or toughness is given
        /// when the token is created (111.3, 111.4).
        creation_x: Option<i64>,
        /// The toughness, where it is another number than `creation_x`.
        creation_toughness: Option<i64>,
        controller: PlayerId,
        count: u16,
        tapped: bool,
        attacking: TokenAttack,
    },
    Embalm {
        definition: TokenDefId,
        controller: PlayerId,
        copied: ObjectReference,
    },
    CopyObjectTokens {
        size: Option<(i64, i64)>,
        copied: ObjectReference,
        definition: vizier_content_magic::TokenDefId,
        controller: PlayerId,
        count: u16,
        tapped: bool,
        attacking: TokenAttack,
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
    /// Rules 611.2e and 614.12. A continuous effect on a moved object that
    /// begins with its arrival. The move itself is a separate proposal.
    EntryContinuousEffect {
        movement: crate::state::EvaluatedZoneMove,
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
    ReplaceNextGameLoss {
        ability: AbilityDefId,
        duration: DurationKind,
    },
    CreateReplacementEffect {
        ability: AbilityDefId,
        duration: DurationKind,
        captures: Vec<ProgramCapture>,
        /// The player whose draw is replaced, when it is not the controller.
        drawer: Option<PlayerId>,
        /// The announced target that the event body names.
        target: Option<TargetRef>,
    },
    RestrictObjectUntap {
        target: TargetRef,
        duration: DurationKind,
    },
    ScheduleProgram {
        ability: AbilityDefId,
        second: bool,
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
        ability: AbilityDefId,
        /// Whether the action names the second payload of `ability`.
        second: bool,
        subject: TargetRef,
        duration: DurationKind,
        captures: Vec<ProgramCapture>,
    },
    ChangeSpell(Box<crate::payloads::SpellChangeRequested>),
    CreateRuleEffect {
        rule: vizier_rules::CapturedRuleKind,
        subject: crate::payloads::RuleQuerySubject,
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
        batch: Option<crate::payloads::BatchOptionalPaymentSpec>,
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
    /// Each permanent is exiled instead if it would leave the battlefield.
    CreateDepartureExileReplacement {
        objects: Vec<ObjectReference>,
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
    CreateDamageEffect(crate::payloads::DamageEffectRequest),
    /// Choose a source of damage for the effect that the next operations
    /// create (rule 609.7a).
    ChooseDamageSource {
        filter: crate::state::ChosenSourceFilter,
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
    /// New targets for a spell or ability on the stack (rule 115.7).
    RetargetStackObject {
        target: ObjectReference,
        /// Who chooses. Absent, the controller of the effect.
        chooser: Option<PlayerId>,
        rule: vizier_content_magic::RetargetRule,
        /// The new target that the effect names (rule 115.7b).
        named: Option<ObjectReference>,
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
    pub const fn core_action(&self) -> Option<&CoreActionEffect> {
        match self {
            Self::CoreAction(action) => Some(action),
            _ => None,
        }
    }

    pub fn live_effect_count(&self) -> usize {
        match self {
            Self::CoreAction(CoreActionEffect::Awaken { .. }) => 3,
            Self::CoreAction(CoreActionEffect::Earthbend { .. }) => 4,
            // One effect for each permanent, when the copy effect can end.
            Self::CoreAction(CoreActionEffect::BecomeCopy {
                affected, duration, ..
            }) => {
                if matches!(duration, DurationKind::Permanent) {
                    0
                } else {
                    affected.len()
                }
            }
            Self::CoreAction(CoreActionEffect::ExchangeControl { .. })
            | Self::MarkLandWithCounterType { .. }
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
            // At most one row for each card.
            Self::CoreAction(
                CoreActionEffect::GainSuspend { objects, .. }
                | CoreActionEffect::PlotExiledCards { objects }
                | CoreActionEffect::PassControl { objects, .. },
            )
            | Self::CreateDepartureExileReplacement { objects } => objects.len(),
            Self::CoreAction(
                CoreActionEffect::Airbend { .. }
                | CoreActionEffect::RelocateWithAttachmentChoice { .. }
                | CoreActionEffect::PlotCard { .. }
                | CoreActionEffect::Bolster { .. }
                | CoreActionEffect::AttackingTokenBatchWithDelayedSacrifice { .. }
                | CoreActionEffect::CreationBatchWithDelayedEffect { .. }
                | CoreActionEffect::CreateCopiesForEachOpponent { .. }
                | CoreActionEffect::TokenCopyWithKeywordException { .. }
                | CoreActionEffect::Amass { .. }
                | CoreActionEffect::CreateTokenWithAttachmentCounters { .. }
                | CoreActionEffect::CreateTokensByChosenSubtype { .. }
                | CoreActionEffect::CreateTokensWithEntryCounters { .. }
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
            | Self::EntryContinuousEffect { .. }
            | Self::AttachmentContinuousEffect { .. }
            | Self::CreateReplacementEffect { .. }
            | Self::ReplaceNextGameLoss { .. }
            | Self::RestrictObjectUntap { .. }
            | Self::ScheduleProgram { .. }
            | Self::ProgramForObjectControllerSchedule { .. }
            | Self::ScheduleCancellableProgram { .. }
            | Self::CreateDelayedTriggeredAbility { .. }
            | Self::PhaseOutUntilSourceLeaves { .. }
            | Self::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps { .. }
            | Self::ExileSetUntilSourceLeaves { .. }
            | Self::ImprintExiledTarget { .. }
            | Self::Haunt { .. }
            | Self::Champion { .. }
            | Self::RetainExiledTargetForSource { .. }
            | Self::ChangeSpell(_)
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
            | Self::ForbidDamagePrevention { .. }
            | Self::EqualizeLandHandCreatureCounts { .. }
            | Self::PreventControllerDamageFromFlyingCreatures
            | Self::PreventPlayerDamageFromAttackingCreaturesWithoutFlying { .. } => 1,
            Self::CreatePreventionShield { amount, .. } => usize::from(*amount > 0),
            // A grant with a cost change or an effect of each use records
            // them beside the permission.
            Self::GrantPlay(requested) => {
                requested.cards.len()
                    * (1 + usize::from(requested.used.is_some())
                        + usize::from(requested.cost.is_some()))
            }
            Self::CreateDamageEffect(request) => request.effect_count(),
            Self::PreventionShieldWithCounterRider { amount, .. } => 2 * usize::from(*amount > 0),
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DestroySelection {
    Target(TargetRef),
    Objects(Vec<ObjectReference>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one independent change of the entry"
)]
pub struct RelocationEffects {
    /// The object enters tapped (rule 614.1c).
    pub tapped: bool,
    pub attacking: Option<crate::state::AttackingEntry>,
    /// The object enters tapped, and its controller chooses what it attacks
    /// when the controller is the attacking player (rule 508.4).
    pub chooses_attacked: bool,
    pub granted: Option<(vizier_content_magic::AbilityDefId, u32)>,
    pub exile_on_departure: bool,
    pub counter_change: Option<(i64, i64)>,
    pub unearth: Option<vizier_content_magic::AbilityDefId>,
    pub suspect: bool,
}
