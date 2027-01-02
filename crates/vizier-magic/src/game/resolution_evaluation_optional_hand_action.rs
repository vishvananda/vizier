//! Exhaustive optional-hand reconstruction vocabulary.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_rules::ActionKind;

#[rustfmt::skip]
pub(in crate::game) fn action(value: ActionKind) -> bool {
    match value {
        ActionKind::ObjectSelection => true,
        ActionKind::AddResource | ActionKind::DiscardRandom | ActionKind::DiscardChosen
        | ActionKind::SetObjectTapped | ActionKind::CounterStackObject | ActionKind::DestroyObject
        | ActionKind::RememberPlayer
        | ActionKind::DestroyObjects | ActionKind::RegenerateObject | ActionKind::CreateContinuousEffect
        | ActionKind::EntryContinuousEffect | ActionKind::CreateReplacementEffect
        | ActionKind::ReplaceNextGameLoss
        | ActionKind::ScheduleProgram | ActionKind::ScheduleCancellableProgram | ActionKind::GrantExtraTurn
        | ActionKind::GrantExtraTurns | ActionKind::ControlPlayerNextTurn
        | ActionKind::GrantExtraTurnAfterNext | ActionKind::ControlPlayerNextCombat | ActionKind::InspectHand
        | ActionKind::RelocateObject | ActionKind::LoseGame | ActionKind::SearchRegion
        | ActionKind::RandomlyExileTopCards | ActionKind::ShuffleLibrary | ActionKind::SacrificeObject
        | ActionKind::ShuffleGraveyard
        | ActionKind::ReorderRegionTop | ActionKind::MayShuffleLibrary | ActionKind::MayDrawCards
        | ActionKind::ColorChoice | ActionKind::OptionalLifeGain | ActionKind::OrderRegionCardsIntoRegion
        | ActionKind::RepeatedRegionCardChoiceWithOptionalManaPayment | ActionKind::DiscardHands
        | ActionKind::MoveHandsToLibraries | ActionKind::PutEntryCounters | ActionKind::CreatePreventionShield
        | ActionKind::PreventionShieldWithCounterRider | ActionKind::CreateCombatDamagePrevention
        | ActionKind::CreateObjectCombatDamagePrevention | ActionKind::CreateDamageRedirectionToPlayer
        | ActionKind::CreateChosenSourceDamagePrevention | ActionKind::CreateChosenSourceDamageRedirection
        | ActionKind::CreateChosenSourceDamageReflection | ActionKind::CreateUnblockedCombatDamagePrevention
        | ActionKind::ChooseTextWordSubstitution | ActionKind::ChooseTappedState
        | ActionKind::ChooseEntryValue | ActionKind::ChooseEntryCopy | ActionKind::CopyTargetSpell
        | ActionKind::MayBecomeCopyOfTarget | ActionKind::CounterTargetUnlessControllerPays
        | ActionKind::DealTargetDamageUnpreventableIfCreature | ActionKind::DamageEachPlayerUnlessPlayerPays
        | ActionKind::TapLandsControlledByTargetPlayer | ActionKind::EmptyTargetPlayerManaPool
        | ActionKind::ReassignCombatBlocks | ActionKind::ForceTargetBlocksAllAttackers
        | ActionKind::ReassignSpellTarget | ActionKind::AttachTargetToTarget
        | ActionKind::CombatTargetPaymentChoice | ActionKind::CreateLifePaidManaPermission
        | ActionKind::CreateRuleEffect | ActionKind::DiscardHand | ActionKind::ChangeObjectOwner
        | ActionKind::MayRemoveSourceCountersGainLife | ActionKind::MayMoveObject
        | ActionKind::CreateDyingCreatureExileReplacement
        | ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient | ActionKind::ChooseAndDestroyOneObject
        | ActionKind::MoveAttachedObject | ActionKind::RelocateAttachedObjectWithTapState
        | ActionKind::MayAttachObject | ActionKind::MayCastCreatureCardFaceDown
        | ActionKind::EqualizeLandHandCreatureCounts | ActionKind::ForceLandManaAbilitiesAndTransferPool
        | ActionKind::MarkLandWithCounteredBasicLandType | ActionKind::CreateMarkedLandCounterCleanup
        | ActionKind::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount
        | ActionKind::PartitionDefendersAndRestrictBlocks
        | ActionKind::CreateRandomPileBlockDeclarationReplacement
        | ActionKind::ControlPlayerToPlayChosenHandCard | ActionKind::SetObjectTappedIfDamageDealtToTarget
        | ActionKind::ResolveRandomBinaryOutcome | ActionKind::ResolveCoinFlipLifeStakes
        | ActionKind::ChangeCombatMembership | ActionKind::DefineEntryCharacteristicsOption
        | ActionKind::ChooseEntryCharacteristics | ActionKind::ChooseEntryObjectInteger
        | ActionKind::ChooseObjectInteger | ActionKind::DrawThenDiscardChosen
        | ActionKind::LibraryTopChoiceAfterDraw | ActionKind::TargetHandDiscardByChooser
        | ActionKind::LoseLifeDiscardAndSacrificeFraction | ActionKind::DrawRevealDiscardUnlessCardTypes
        | ActionKind::CreateDelayedTriggeredAbility | ActionKind::PhaseOutUntilSourceLeaves
        | ActionKind::MoveTargetsToRegionInChosenOrder
        | ActionKind::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps
        | ActionKind::ConsultLibraryForNamedCard | ActionKind::ReturnTargetAndOwnedAurasToOwnersHands
        | ActionKind::DistributeCounters | ActionKind::MayCreateObjectCombatDamagePrevention
        | ActionKind::PayOrTakeDamageForDestroyedObjects | ActionKind::ManageLinkedExile
        | ActionKind::ManageLinkedExileSet | ActionKind::ManageMonarchExile | ActionKind::RandomHandProcedure
        | ActionKind::AddValidatedResource | ActionKind::SpecialDamagePrevention
        | ActionKind::RepeatCoinFlipDamage | ActionKind::DestructionPayment | ActionKind::ObjectSetZoneChange
        | ActionKind::AnyPlayerMaySacrificePermanentsOrTakeDamage | ActionKind::InspectLibraryTop
        | ActionKind::EachPlayerResourceSequence | ActionKind::CoinFlipTargetSacrifice
        | ActionKind::RestrictObjectUntap | ActionKind::CounteredObjectRelocation
        | ActionKind::DamageControllerWhenSourceDestroyed | ActionKind::ThisTurnDrawnCardsLifeSettlement
        | ActionKind::TapTargetForManaValue | ActionKind::ProgramForObjectControllerSchedule
        | ActionKind::ArmDelayedTriggerAfterTargetDestruction | ActionKind::DealSacrificedPowerDamageAndExile
        | ActionKind::InstallObjectDamagePrevention
        | ActionKind::InstallAttackingCreaturesWithoutFlyingDamagePrevention
        | ActionKind::AttachSourceToTarget | ActionKind::TurnSourceFaceUp | ActionKind::TransformObject
        | ActionKind::Fight | ActionKind::Proliferate | ActionKind::Explore | ActionKind::Amass
        | ActionKind::MadnessChoice | ActionKind::Connive | ActionKind::SubsetPhaseOut
        | ActionKind::ManifestCards | ActionKind::CompleteManifestDread | ActionKind::Unearth | ActionKind::PrepareObject
        | ActionKind::IncreaseSpeed | ActionKind::ReduceSpeed | ActionKind::Cascade | ActionKind::PlotCard | ActionKind::PlotLibraryTop
        | ActionKind::AdvanceClassLevel | ActionKind::Monstrosity | ActionKind::TokenCreationAttached
        | ActionKind::ExertObject | ActionKind::Earthbend | ActionKind::ZoneMoveWithTapState
        | ActionKind::PutTappedAttacking | ActionKind::MergeMutatingSpell | ActionKind::Incubate
        | ActionKind::ReboundChoice | ActionKind::CopyStackObject | ActionKind::CopyStackObjectForEach
        | ActionKind::CopyResolvingSpell | ActionKind::DemonstrateCopy
        | ActionKind::SearchBasicLandToBattlefield | ActionKind::Ascend | ActionKind::Populate
        | ActionKind::PhaseOutAttachedObjectUntilNextUntap | ActionKind::PositionAttachedObjectInLibrary
        | ActionKind::ProduceColoredMana | ActionKind::WarpExileSource
        | ActionKind::TurnSourceFaceUpWithPlusOneCounter | ActionKind::BecomeSaddled
        | ActionKind::ManifestFromInspectedLibraryTop | ActionKind::Clash | ActionKind::Discover
        | ActionKind::DiscoverWithResult
        | ActionKind::WaterbendOrDiscard | ActionKind::PerformBlight | ActionKind::ProducePhaseMana
        | ActionKind::Backup | ActionKind::VentureIntoDungeon | ActionKind::PayResourceOrLoseLife
        | ActionKind::RevealedDraw | ActionKind::Exploit | ActionKind::FlipObject
        | ActionKind::OfferAttackingCopiesForOtherOpponents | ActionKind::RegionCardSelection
        | ActionKind::ReturnCraftedSource | ActionKind::ReturnCardTransformed | ActionKind::Bolster
        | ActionKind::PairObjects | ActionKind::TokenCopyWithKeywordException | ActionKind::Devour
        | ActionKind::Copy | ActionKind::Renown | ActionKind::JobSelect
        | ActionKind::TokenCreationWithSourceAttachment | ActionKind::BecomeMonarch
        | ActionKind::SuspectObject | ActionKind::ReanimateSuspectedObject | ActionKind::RemoveSuspectedObject
        | ActionKind::ClearObjectStatus | ActionKind::MeldObjects | ActionKind::DrainOpponentLife
        | ActionKind::DetachSource | ActionKind::MiracleChoice | ActionKind::RevealHandDiscardByChooser
        | ActionKind::RevealHandSpellDiscardByChooser | ActionKind::RoomDoorChange
        | ActionKind::GrantEntryKeyword | ActionKind::GrantEntryAbility | ActionKind::CardCopyCast
        | ActionKind::Awaken | ActionKind::EnergyCast | ActionKind::CipherEncode | ActionKind::CipherCastCopy
        | ActionKind::Embalm | ActionKind::Hideaway | ActionKind::TakeExclusiveDesignation
        | ActionKind::VentureIntoUndercity | ActionKind::RevealCreatureWithCountersAndHexproof
        | ActionKind::Airbend | ActionKind::TransferCounters | ActionKind::Phasing | ActionKind::SolveCase
        | ActionKind::HarnessObject
        | ActionKind::AttackingTokenBatchWithDelayedSacrifice | ActionKind::Riot | ActionKind::Champion
        | ActionKind::RequireAttackAtPlayer | ActionKind::InstantiateCopy | ActionKind::ReversibleAuraForm
        | ActionKind::Tribute | ActionKind::ConductBidding | ActionKind::ConductVote | ActionKind::Haunt | ActionKind::Recruit
        | ActionKind::Amplify | ActionKind::Cloak | ActionKind::BindLibrarySelection
        | ActionKind::InspectObject | ActionKind::PhaseOutObjects | ActionKind::TurnExiledCardsFaceUp
        | ActionKind::PhaseInObjects
        | ActionKind::GainSuspend | ActionKind::PlotExiledCards | ActionKind::PhaseOutControlledPermanents
        | ActionKind::BatchSacrifice | ActionKind::InitializeDayAsEnters
        | ActionKind::ReflexiveAttachedCreation | ActionKind::CasualtyLoyaltyCopy
        | ActionKind::CreationBatchWithDelayedEffect | ActionKind::ShieldObjectFromChosenSource
        | ActionKind::PreventChosenSourceDamageToTarget | ActionKind::RedirectAttachedDamageToTarget
        | ActionKind::RemoveAllCountersFromObject | ActionKind::AttachmentContinuousEffect
        | ActionKind::AttachmentTapState | ActionKind::WinIfArtifactNameGroupAtLeast
        | ActionKind::DetachAttachedObject | ActionKind::TargetHandOptionalNonlandDiscardByChooser
        | ActionKind::CreateTokensByChosenSubtype
        | ActionKind::CreateTokenWithAttachmentCounters | ActionKind::CreateTokensWithEntryCounters
        | ActionKind::GraveyardAttachmentChoice | ActionKind::ReanimateTargetOnSourceHost
        | ActionKind::AuraReturn | ActionKind::BindReanimatedAura | ActionKind::ExileTopForPlay
        | ActionKind::BatchOptionalSacrificeOrDamage | ActionKind::ChooseInspectedLibraryTopPlacement
        | ActionKind::TransferChosenCounters | ActionKind::DuplicateDepartedCounters
        | ActionKind::GiveAnotherOfEachCounter | ActionKind::PublicLibraryPileChoice
        | ActionKind::BoundedPlayerDraws | ActionKind::EmblemCreation
        | ActionKind::RecordSourceDirection
        | ActionKind::ForbidDamagePreventionThisTurn | ActionKind::ForbidOwnDamagePrevention
        | ActionKind::ApplySourcePowerDamageToTarget | ActionKind::ApplyObjectPowerDamageToSelf
        | ActionKind::ApplySourceAmountDamageToTarget | ActionKind::ApplySourceAmountDamageToController
        | ActionKind::AdjustExistingCounters
        | ActionKind::DistributeCopiedCounterKinds
        | ActionKind::DistributeCountersAtResolution | ActionKind::RemoveChosenCounters
        | ActionKind::RemoveChosenCountersOfKind
        | ActionKind::DistributeMovedCounters
        | ActionKind::MoveChosenCounters | ActionKind::MoveChosenCountersOfKind | ActionKind::SimultaneousSacrifice
        | ActionKind::RequireSourceAttackAtRandomOpponent | ActionKind::InspectedLibraryCardToHand
        | ActionKind::ExchangeLifeTotals | ActionKind::SampleUncalledCoinsPerObject
        | ActionKind::PerpetualPowerToughness | ActionKind::PerpetualKeyword | ActionKind::PerpetualCost
        | ActionKind::PerpetualCharacteristic | ActionKind::ConjureCards | ActionKind::DoubleTeam
        | ActionKind::DevourPerDevoured | ActionKind::TurnFaceDown | ActionKind::DevourNamed
        | ActionKind::EntryExileCards | ActionKind::EntryResult | ActionKind::PutTurnedFaceUpCounters
        | ActionKind::AttachAsTurnedFaceUp | ActionKind::PlanarDeckCards | ActionKind::ConjureDuplicate
        | ActionKind::PerpetualAnyMana | ActionKind::PerpetualSubtype | ActionKind::PerpetualAbility
        | ActionKind::PlaceRandomMissingCounter | ActionKind::RepeatProcess | ActionKind::RepeatProcessCapped
        | ActionKind::ProcessStart | ActionKind::PlaceTargetAtLibraryBottom
        | ActionKind::PlaceTargetInLibraryFromTop | ActionKind::MillUntilAndReanimate
        | ActionKind::ReorderLibraryObjects | ActionKind::MillAllThenReturnEvenCreature
        | ActionKind::OfferCraftedCreatureAttacking | ActionKind::WinGame | ActionKind::ExchangeControl
        | ActionKind::PassControl | ActionKind::SkipTurnPart | ActionKind::AddTurnPhases | ActionKind::EndTheTurn
        | ActionKind::EndCombatPhase | ActionKind::PhaseInCreatures
        | ActionKind::RegisterTopExilePlayGrant | ActionKind::ExileResolvingSpell
        | ActionKind::PutResolvingSpellOnLibraryBottom | ActionKind::ShuffleResolvingSpellIntoLibrary
        | ActionKind::ExileResolvingSpellWithCounters | ActionKind::ElectEntryCost
        | ActionKind::ElectEntryObjects | ActionKind::PlayersObjectSelection | ActionKind::RingTemptation
        | ActionKind::BecomeCopy | ActionKind::RollDie | ActionKind::RollDice | ActionKind::RollKeepHighest
        | ActionKind::FlipCoins | ActionKind::FlipCalledCoins | ActionKind::FlipUntilLoss
        | ActionKind::MakeDayOrNight | ActionKind::PlanarAction | ActionKind::RecordGivenGift
        | ActionKind::AttachObjects | ActionKind::UnattachObjects | ActionKind::CounterStackObjectTo
        | ActionKind::SweepStackObjects | ActionKind::CreateDamageEffect
        | ActionKind::CreateDepartureExileReplacement | ActionKind::OfferPlays | ActionKind::TakeAbilityAction
        | ActionKind::CreateTokensSeparately | ActionKind::PutAttackingWithChoice
        | ActionKind::PutAttackingPlayer | ActionKind::RetargetStackObject
        | ActionKind::CreateCopiesForEachOpponent | ActionKind::ChooseEntryCounters
        | ActionKind::ChooseDamageSource | ActionKind::AttachedEntry | ActionKind::AttachedEntryAmongSet
        | ActionKind::MoveResolvingSpell | ActionKind::ConditionalEntry | ActionKind::Specialize
        | ActionKind::OpenAttraction
        => false,
    }
}
