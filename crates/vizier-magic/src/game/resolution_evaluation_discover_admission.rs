//! Exhaustive public-prefix evidence extraction; new effects require review.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::evaluator::CoreActionEffect;
use crate::state::{EvaluatedProposal, ObjectLocation, TargetRef};
use vizier_core::PlayerId;
pub(super) fn counter_target(effect: &CoreActionEffect) -> Option<&TargetRef> {
    match effect {
        CoreActionEffect::CounterStackObject { target, .. } => Some(target),
        CoreActionEffect::Airbend { .. }
        | CoreActionEffect::Venture { .. }
        | CoreActionEffect::PerformBlight { .. }
        | CoreActionEffect::Populate { .. }
        | CoreActionEffect::PlaceTargetInLibrary { .. }
        | CoreActionEffect::PlaceTargetFromLibraryTop { .. }
        | CoreActionEffect::PositionAttachedObjectInLibrary { .. }
        | CoreActionEffect::Phasing { .. }
        | CoreActionEffect::PhaseOutAttachedObjectUntilNextUntap
        | CoreActionEffect::CloakTargetAndLibrary { .. }
        | CoreActionEffect::CloakDisguiseSubset { .. }
        | CoreActionEffect::CloakFromHand { .. }
        | CoreActionEffect::CloakFromInspectedLibraryTop { .. }
        | CoreActionEffect::ManifestFromInspectedLibraryTop { .. }
        | CoreActionEffect::BecomeSaddled { .. }
        | CoreActionEffect::TransformThroughExile { .. }
        | CoreActionEffect::ReturnCardTransformed { .. }
        | CoreActionEffect::AttachedEntry { .. }
        | CoreActionEffect::ConditionalEntry { .. }
        | CoreActionEffect::MoveResolvingSpell { .. }
        | CoreActionEffect::RelocateWithAttachmentChoice { .. }
        | CoreActionEffect::ReturnCraftedSource { .. }
        | CoreActionEffect::Clash { .. }
        | CoreActionEffect::BatchSacrifice { .. }
        | CoreActionEffect::AttachObjects { .. }
        | CoreActionEffect::ObjectSelection { .. }
        | CoreActionEffect::ConductVote { .. }
        | CoreActionEffect::WarpExileSource { .. }
        | CoreActionEffect::BecomeMonarch { .. }
        | CoreActionEffect::MakeDayOrNight { .. }
        | CoreActionEffect::OpenAttraction { .. }
        | CoreActionEffect::RecordGivenGift
        | CoreActionEffect::Planar { .. }
        | CoreActionEffect::TakeAbilityAction { .. }
        | CoreActionEffect::TakeInitiative { .. }
        | CoreActionEffect::Ascend { .. }
        | CoreActionEffect::IncreaseSpeed { .. }
        | CoreActionEffect::Incubate { .. }
        | CoreActionEffect::Proliferate { .. }
        | CoreActionEffect::ZoneMoveWithTapState { .. }
        | CoreActionEffect::Awaken { .. }
        | CoreActionEffect::Earthbend { .. }
        | CoreActionEffect::Bolster { .. }
        | CoreActionEffect::Amass { .. }
        | CoreActionEffect::ManifestCards { .. }
        | CoreActionEffect::MergeMutatingSpell { .. }
        | CoreActionEffect::FlipObject { .. }
        | CoreActionEffect::TransformObject { .. }
        | CoreActionEffect::TurnFaceDown { .. }
        | CoreActionEffect::Renown { .. }
        | CoreActionEffect::RemoveSuspectedObject { .. }
        | CoreActionEffect::ClearObjectStatus { .. }
        | CoreActionEffect::SuspectObject { .. }
        | CoreActionEffect::MeldObjects { .. }
        | CoreActionEffect::SolveCase { .. }
        | CoreActionEffect::Specialize { .. }
        | CoreActionEffect::Monstrosity { .. }
        | CoreActionEffect::ExertObject { .. }
        | CoreActionEffect::PrepareObject { .. }
        | CoreActionEffect::ReturnTargetAndOwnedAurasToOwnersHands { .. }
        | CoreActionEffect::ReturnTargetAndAllAttachedAurasToOwnersHands { .. }
        | CoreActionEffect::ReturnSourceAuraAttachedToObject { .. }
        | CoreActionEffect::ReturnWithCounters { .. }
        | CoreActionEffect::AddResource { .. }
        | CoreActionEffect::LandQualifiedResource { .. }
        | CoreActionEffect::TransferCounters { .. }
        | CoreActionEffect::DuplicateDepartedCounters { .. }
        | CoreActionEffect::RemoveAllCountersFromObject { .. }
        | CoreActionEffect::DistributeCounters { .. }
        | CoreActionEffect::DiscardRandom { .. }
        | CoreActionEffect::DiscardChosen { .. }
        | CoreActionEffect::ObjectSetZoneChange { .. }
        | CoreActionEffect::RevealHandAndDiscardRandomCreature { .. }
        | CoreActionEffect::RevealRandomHandCardForConditionalLife { .. }
        | CoreActionEffect::RandomHandOwnershipExchange { .. }
        | CoreActionEffect::DrawThenDiscardChosen { .. }
        | CoreActionEffect::Connive { .. }
        | CoreActionEffect::SubsetPhaseOut { .. }
        | CoreActionEffect::PhaseOutControlledPermanents { .. }
        | CoreActionEffect::PhaseOutObjects { .. }
        | CoreActionEffect::TurnExiledCardsFaceUp { .. }
        | CoreActionEffect::GainSuspend { .. }
        | CoreActionEffect::PlotExiledCards { .. }
        | CoreActionEffect::LibraryTopChoiceAfterDraw { .. }
        | CoreActionEffect::RegionCardSelection(_)
        | CoreActionEffect::BoundedPlayerDraws(_)
        | CoreActionEffect::MillAllThenReturnEvenCreature { .. }
        | CoreActionEffect::OfferCraftedCreatureAttacking { .. }
        | CoreActionEffect::MillUntilAndReanimate { .. }
        | CoreActionEffect::PublicLibraryPiles(_)
        | CoreActionEffect::AdjustExistingCounters(_)
        | CoreActionEffect::CounterDistribution(_)
        | CoreActionEffect::SimultaneousSacrifice(_)
        | CoreActionEffect::PlayersObjectSelection(_)
        | CoreActionEffect::ThisTurnDrawnCardsLifeSettlement { .. }
        | CoreActionEffect::TargetHandDiscardByChooser { .. }
        | CoreActionEffect::LoseLifeDiscardAndSacrificeFraction { .. }
        | CoreActionEffect::EachPlayerMayDiscardUpToThenDamage { .. }
        | CoreActionEffect::EachPlayerMayPutPermanentFromHand { .. }
        | CoreActionEffect::OptionalTopCardAnte { .. }
        | CoreActionEffect::DrainOpponentLife { .. }
        | CoreActionEffect::DiscardObject { .. }
        | CoreActionEffect::DiscardHands { .. }
        | CoreActionEffect::ChangeObjectOwner { .. }
        | CoreActionEffect::MoveHandsToLibraries { .. }
        | CoreActionEffect::TapTargetForManaValue { .. }
        | CoreActionEffect::RegenerateObject { .. }
        | CoreActionEffect::ArmDelayedTriggerAfterTargetDestruction { .. }
        | CoreActionEffect::BindReanimatedAura { .. }
        | CoreActionEffect::SetObjectTapped { .. }
        | CoreActionEffect::SetObjectsTapped { .. }
        | CoreActionEffect::AttachmentTapState { .. }
        | CoreActionEffect::CoordinatedLandSelection { .. }
        | CoreActionEffect::GrantExtraTurn { .. }
        | CoreActionEffect::InspectObject { .. }
        | CoreActionEffect::InspectHand { .. }
        | CoreActionEffect::PlotCard { .. }
        | CoreActionEffect::PlotLibraryTop { .. }
        | CoreActionEffect::InspectLibraryTop { .. }
        | CoreActionEffect::InspectLibraryObjects { .. }
        | CoreActionEffect::Explore { .. }
        | CoreActionEffect::LoseGame { .. }
        | CoreActionEffect::WinGame { .. }
        | CoreActionEffect::EndTheTurn
        | CoreActionEffect::ExchangeControl { .. }
        | CoreActionEffect::SkipTurnPart { .. }
        | CoreActionEffect::AddTurnPhases { .. }
        | CoreActionEffect::WinIfArtifactNameGroupAtLeast { .. }
        | CoreActionEffect::SearchBasicLandToBattlefield { .. }
        | CoreActionEffect::SearchRegion { .. }
        | CoreActionEffect::ShuffleLibrary(..)
        | CoreActionEffect::ReorderLibrary(..)
        | CoreActionEffect::Exploit { .. }
        | CoreActionEffect::SacrificeObject { .. }
        | CoreActionEffect::ChooseInspectedLibraryTopPlacement { .. }
        | CoreActionEffect::InspectedLibraryCardToHand { .. }
        | CoreActionEffect::ReorderRegionTop { .. }
        | CoreActionEffect::ExileTopForPlay { .. }
        | CoreActionEffect::RegisterTopExilePlayGrant { .. }
        | CoreActionEffect::RandomlyExileTopCards { .. }
        | CoreActionEffect::MayShuffleLibrary { .. }
        | CoreActionEffect::MoveTargetsToRegionInChosenOrder { .. }
        | CoreActionEffect::OrderRegionCardsIntoRegion { .. }
        | CoreActionEffect::RepeatedRegionCardChoiceWithOptionalManaPayment { .. }
        | CoreActionEffect::ExileObjectFaceDown { .. }
        | CoreActionEffect::ExileSetFaceDown { .. }
        | CoreActionEffect::ChooseOutsideCard(_)
        | CoreActionEffect::DiscardUnlessWaterbend(_)
        | CoreActionEffect::PairObjects { .. }
        | CoreActionEffect::AttackingTokenBatchWithDelayedSacrifice { .. }
        | CoreActionEffect::CreateCopiesForEachOpponent { .. }
        | CoreActionEffect::CreationBatchWithDelayedEffect { .. }
        | CoreActionEffect::TokenCopyWithKeywordException { .. }
        | CoreActionEffect::BecomeCopy { .. }
        | CoreActionEffect::CreateTokenWithAttachmentCounters { .. }
        | CoreActionEffect::TurnSourceFaceUp { .. }
        | CoreActionEffect::ConjureCards { .. }
        | CoreActionEffect::DoubleTeam
        | CoreActionEffect::ConjureDuplicate { .. }
        | CoreActionEffect::PerpetualChange { .. }
        | CoreActionEffect::EmblemCreation { .. }
        | CoreActionEffect::RingTemptation { .. }
        | CoreActionEffect::Hideaway { .. } => None,
    }
}
pub(super) fn return_target(
    proposal: &EvaluatedProposal,
) -> Option<(&TargetRef, ObjectLocation, PlayerId)> {
    match proposal {
        EvaluatedProposal::ZoneMove(movement) if !movement.enters_tapped => {
            Some((&movement.target, movement.destination, movement.controller))
        }
        EvaluatedProposal::ZoneMove(_)
        | EvaluatedProposal::CounterChange { .. }
        | EvaluatedProposal::CounterChangeBatch { .. }
        | EvaluatedProposal::Damage { .. }
        | EvaluatedProposal::DamageBatch { .. }
        | EvaluatedProposal::Draw { .. }
        | EvaluatedProposal::LifeChange { .. }
        | EvaluatedProposal::CreateToken(_)
        | EvaluatedProposal::LoseGame(_)
        | EvaluatedProposal::ZoneMoveBatch { .. } => None,
    }
}
