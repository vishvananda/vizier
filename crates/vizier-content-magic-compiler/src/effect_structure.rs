macro_rules! card_flow_leaf_effects {
    () => {
        EffectSpec::RevealHandSpellDiscard { .. }
            | EffectSpec::Recruit { .. }
            | EffectSpec::Learn
            | EffectSpec::Hideaway { .. }
            | EffectSpec::Gift { .. }
            | EffectSpec::DiscardUnlessWaterbend { .. }
            | EffectSpec::Primitive(
                crate::EffectPrimitive::CountedTopReveal { .. }
                    | crate::EffectPrimitive::Draw { .. }
                    | crate::EffectPrimitive::RegionCardSelection { .. }
                    | crate::EffectPrimitive::BoundDrawAndLifeLoss { .. }
                    | crate::EffectPrimitive::DrawThenDiscardChosen { .. }
                    | crate::EffectPrimitive::DiscardOneThenDraw { .. },
            )
            | EffectSpec::LibraryTopChoiceAfterDraw { .. }
            | EffectSpec::ThisTurnDrawnCardsLifeSettlement { .. }
            | EffectSpec::DrawRevealDiscardUnlessCardTypes { .. }
            | EffectSpec::RandomDiscard { .. }
            | EffectSpec::ResetHands { .. }
            | EffectSpec::AnteDiscardHandDrawSeven
            | EffectSpec::Cascade
            | EffectSpec::Discover { .. }
            | EffectSpec::Connive { .. }
            | EffectSpec::SubsetPhaseOut
            | EffectSpec::TriggerPlayerDraw { .. }
            | EffectSpec::PlayerMayDraw { .. }
            | EffectSpec::ForEachObjectSetManaAndLife { .. }
            | EffectSpec::ReorderRegionTop { .. }
    };
}
pub(crate) use card_flow_leaf_effects;

use crate::EffectSpec;

macro_rules! supplemental_effects {
    () => {
        EffectSpec::SelectedPlayersLoseLifeFraction { .. }
            | EffectSpec::SpellCostReduction { .. }
            | EffectSpec::SelfSpellCostReductionIfBargained { .. }
            | EffectSpec::OptionalDraw { .. }
            | EffectSpec::ManaProduction { .. }
            | EffectSpec::BasicLandManaReplacement { .. }
            | EffectSpec::PositionAttachedObjectInLibrary { .. }
            | EffectSpec::PhaseOutAttachedObjectUntilNextUntap
    };
}

macro_rules! routed_by_owner_effects {
    () => {
        EffectSpec::ReversibleAuraForm { .. }
            | EffectSpec::Backup { .. }
            | EffectSpec::ExileNonlandForEnergyCastFromHand
            | EffectSpec::ExploitPayoff(_)
            | EffectSpec::Exploit
            | EffectSpec::Fabricate { .. }
            | EffectSpec::TokenCopyWithKeywordException { .. }
            | EffectSpec::HandCreatureCombatEntry { .. }
            | EffectSpec::Champion(_)
            | EffectSpec::Haunt
            | EffectSpec::Soulbond
            | EffectSpec::Primitive(
                crate::EffectPrimitive::Copy { .. }
                    | crate::EffectPrimitive::TokenCreationWithSourceAttachment { .. }
                    | crate::EffectPrimitive::SearchRegion { .. }
                    | crate::EffectPrimitive::TokenCreationAttached { .. }
                    | crate::EffectPrimitive::ResourcePayment { .. },
            )
            | EffectSpec::TurnSourceFaceUp { .. }
            | EffectSpec::TurnSourceFaceUpWithPlusOneCounter
            | EffectSpec::Ascend
            | EffectSpec::PerformBlight { .. }
            | EffectSpec::WarpExileSource
            | EffectSpec::PlotSource
            | EffectSpec::MoveChosenCounterBetweenTargets
            | EffectSpec::DuplicateDepartedCounters
            | EffectSpec::DistributeCountersAtResolution { .. }
            | EffectSpec::SimultaneousSacrifice { .. }
            | EffectSpec::ConjureNamedCard { .. }
            | EffectSpec::EmblemCreation { .. }
            | EffectSpec::AdjustExistingCounters
            | EffectSpec::PlaceCountersByObjectValue { .. }
            | EffectSpec::ScalarValueChoice(_)
            | EffectSpec::ReassignCombatBlocks { .. }
            | EffectSpec::GrantKeyword { .. }
            | EffectSpec::CantBeBlockedUntilEndOfTurn { .. }
            | EffectSpec::WallEvasionUntilEndOfTurn
            | EffectSpec::RelatedObjectsGainKeyword { .. }
            | EffectSpec::ModifyRelatedObjects { .. }
            | EffectSpec::AcquireControlOfRelatedObjects { .. }
            | EffectSpec::CantBeRegeneratedUntilEndOfTurn
            | EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn { selector: None }
            | EffectSpec::ChooseTappedState { .. }
            | EffectSpec::CopiedCardCastThenConvertSource
            | EffectSpec::ConvertThenCreateToken { .. }
            | EffectSpec::CreateToken { .. }
            | EffectSpec::CreateTokenWithAttachmentCounters { .. }
            | EffectSpec::AttackingTokenBatchWithDelayedSacrifice { .. }
            | EffectSpec::OfferAttackingCopiesForOtherOpponents { .. }
            | EffectSpec::JobSelect(_)
            | EffectSpec::Incubate { .. }
            | EffectSpec::Regenerate { .. }
            | EffectSpec::CounterTarget(_)
            | EffectSpec::CounterTargetUnlessControllerPays(_)
            | EffectSpec::SourceCounterDamage { .. }
            | EffectSpec::CombatTargetPayment { .. }
            | EffectSpec::LibraryTop(_)
            | EffectSpec::BoundedPlayerDraws(_)
            | EffectSpec::CountedObjects { .. }
            | EffectSpec::MillUntilAndReanimate
            | EffectSpec::MillAllThenReturnEvenCreature { .. }
            | EffectSpec::CreateLifePaidManaPermission(_)
            | EffectSpec::ForcedLandManaTransfer
            | EffectSpec::CounterOrDestroyTarget
            | EffectSpec::AuraAttachment
            | EffectSpec::OptionalUnblockedDamage { .. }
            | EffectSpec::Airbend { .. }
            | EffectSpec::Earthbend { .. }
            | EffectSpec::EarthbendReturn
            | EffectSpec::Explore
            | EffectSpec::VentureIntoDungeon
            | EffectSpec::Affinity { .. }
            | EffectSpec::ApplyCapturedRules(_)
    };
}

macro_rules! characteristic_effects {
    () => {
        EffectSpec::ChangeCardTypes { .. }
            | EffectSpec::ModifySupertype { .. }
            | EffectSpec::PumpPowerByTargetPower { .. }
            | EffectSpec::TargetToughnessConditionalPump { .. }
            | EffectSpec::TargetPumpThenOptionalEquipment { .. }
            | EffectSpec::Primitive(
                crate::EffectPrimitive::CharacteristicModifierChoice { .. }
                    | crate::EffectPrimitive::ModifyCharacteristicsOfSet { .. }
                    | crate::EffectPrimitive::SetBaseCharacteristics { .. },
            )
            | EffectSpec::AnimateObjectSet { .. }
            | EffectSpec::GiveAbility { .. }
    };
}

pub(crate) use characteristic_effects;

/// Every nested effect has one structural owner. Keep the leaf match exhaustive
/// so a new variant must declare whether it contains executable child effects.
#[rustfmt::skip]
#[expect(clippy::match_same_arms, reason = "each exhaustive leaf group intentionally has no child effects")]
pub(crate) fn visit_children<'a>(effect: &'a EffectSpec, visit: &mut impl FnMut(&'a EffectSpec)) {
    match effect {
        EffectSpec::Primitive(crate::EffectPrimitive::ConductVote(vote)) => { if let crate::compiler_voting::VotingOutcome::Branches { first, second } | crate::compiler_voting::VotingOutcome::PerVote { first, second } = &vote.outcome { first.iter().chain(second).for_each(visit); } }
        EffectSpec::CraftReturnTransformed | EffectSpec::ControlledColorsMana | EffectSpec::CraftColorsMana | EffectSpec::LandQualifiedMana(_) => {},
        EffectSpec::Radiance { effects: success } | EffectSpec::Kinship { effects: success } | EffectSpec::Clash { success, .. } => success.iter().for_each(visit),
        EffectSpec::BinaryBranch { success, failure, .. } => success.iter().chain(failure).for_each(visit),
        EffectSpec::ManaColorsSpent { effect } | EffectSpec::ForEachObjectSet { effect, .. }
        | EffectSpec::BindObjectResult { effect, .. } => visit(effect),
        EffectSpec::Conditional { effect, otherwise, .. } => visit_conditional(effect, otherwise.as_deref(), visit),
        EffectSpec::ScheduledSpellAbility { effect: aftermath, .. } | EffectSpec::PlaySubgame { aftermath, .. }
        | EffectSpec::ScheduleEffect { effect: crate::ScheduledPayload::Resolve(aftermath), .. } | EffectSpec::CreateDelayedZoneChangeTrigger { effect: aftermath, .. } => visit(aftermath),
        EffectSpec::Primitive(crate::EffectPrimitive::Optional { effects, .. }) => effects.iter().for_each(|effect| visit(effect)),
        EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement { followup: Some(crate::SourceMovementFollowup::Effects(effects)), .. }))
        | EffectSpec::SacrificeObjectSet { otherwise: effects, .. } => effects.iter().for_each(visit),
        EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
            followup: Some(crate::SourceMovementFollowup::AttachOrBecomeNonAura { .. }), ..
        })) => {},
        EffectSpec::WinIfArtifactNameGroupAtLeast { .. } => {},
        routed_by_owner_effects!() => {},
        card_flow_leaf_effects!() => {},
        characteristic_effects!() => {},
        EffectSpec::Bolster { .. }
        | EffectSpec::Amass { .. }
        | EffectSpec::RedirectTarget
        | EffectSpec::AttachTargetToTarget
        | EffectSpec::RequireAttackAtPlayer
        | EffectSpec::RequireSourceAttackAtRandomOpponent
        | EffectSpec::SampleMissingSourceCounter(_)
        | EffectSpec::AttachSourceToTarget { .. }
        | EffectSpec::AuraReturn(_)
        | EffectSpec::DetachAttachedObject
        | EffectSpec::RepeatCoinFlipDamageUntilBothHeads | EffectSpec::ChangeCombatMembership { .. }
        | EffectSpec::DealPowerDamageToTargetAndPreventCombatDamage | EffectSpec::Fight { .. } | EffectSpec::AttributedPowerDamage(_) | EffectSpec::LinkedObjectControlLossSacrifice
        | EffectSpec::MoveTargetGroupToRegionInChosenOrder { .. } | EffectSpec::OrderRegionCardsIntoRegion { .. }
        | EffectSpec::RepeatedRegionCardChoiceWithOptionalManaPayment { .. }
        | EffectSpec::MayShuffleTargetLibrary
        | EffectSpec::SelectedLibraryEffects { .. }
        | EffectSpec::PublicObjectChoice { .. }
        | EffectSpec::PartitionDefendersAndRestrictBlocks
        | EffectSpec::ReplaceBlockDeclarationWithRandomPiles
        | EffectSpec::ControlOpponentToPlayChosenHandCard
        | EffectSpec::EqualizeLandsHandsCreatures
        | EffectSpec::MayCastCreatureCardFaceDown
        | EffectSpec::ResolveMadness
        | EffectSpec::MiracleCastInstruction
        | EffectSpec::ReboundChoice
        | EffectSpec::CipherEncode
        | EffectSpec::CipherCastCopy
        | EffectSpec::Cloak(_)
        | EffectSpec::Manifest { .. }
        | EffectSpec::SacrificeBoundObject | EffectSpec::DestroyObject { .. }
        | EffectSpec::RelocateTokensCreatedBySource
        | EffectSpec::ForceSourceToBeSacrificed
        | EffectSpec::MayAttachObject { .. }
        | EffectSpec::ConditionalSourceGraveyardReturn | EffectSpec::Primitive(crate::EffectPrimitive::MassDamage { .. } | crate::EffectPrimitive::Mill { .. } | crate::EffectPrimitive::DrainOpponentLife { .. } | crate::EffectPrimitive::AssignExclusiveDesignation { .. } | crate::EffectPrimitive::DealDamage { .. } | crate::EffectPrimitive::AttachedObjectDamage { .. } | crate::EffectPrimitive::IncreaseLifeGain { .. } | crate::EffectPrimitive::LifeGain { .. } | crate::EffectPrimitive::ExchangeLifeTotals { .. } | crate::EffectPrimitive::PreventDamage { .. } | crate::EffectPrimitive::ReplaceDamage { .. } | crate::EffectPrimitive::ScaleCharacteristics { .. } | crate::EffectPrimitive::ScaleCharacteristicsByCounters { .. } | crate::EffectPrimitive::DefineCharacteristics { .. } | crate::EffectPrimitive::ApplyPlayerCounters { .. } | crate::EffectPrimitive::DistributeCounters { .. } | crate::EffectPrimitive::MoveObjectSet { .. } | crate::EffectPrimitive::MoveAttachedObject { .. } | crate::EffectPrimitive::DetachSource | crate::EffectPrimitive::Reveal | crate::EffectPrimitive::CopyObject { .. } | crate::EffectPrimitive::MoveSource(crate::SourceMovement { followup: None, .. }) | crate::EffectPrimitive::MoveResolutionObject { .. } | crate::EffectPrimitive::ShuffleRegion { .. } | crate::EffectPrimitive::ChooseStoredInteger { .. } | crate::EffectPrimitive::ChangeResolutionObjectOwner { .. } | crate::EffectPrimitive::ManageLinkedExile { .. } | crate::EffectPrimitive::MoveTarget(_) | crate::EffectPrimitive::AssignDesignation { .. } | crate::EffectPrimitive::RemoveDesignation { .. } | crate::EffectPrimitive::RevealHandAndChooseDiscard { .. } | crate::EffectPrimitive::ChangeObjectCounters { .. } | crate::EffectPrimitive::CountersOrToken { .. } | crate::EffectPrimitive::TransferCounters { .. } | crate::EffectPrimitive::PlaceCountersOnSet { .. } | crate::EffectPrimitive::ChosenDiscard { .. } | crate::EffectPrimitive::LookAtHandAndChooseDiscard { .. }) | EffectSpec::OpponentDamage { .. }
        | EffectSpec::RevealTargetHandAndDealDamageForWhiteCards
        | EffectSpec::ControlledBasicLandDamage { .. }
        | EffectSpec::CreateDyingCreatureExileReplacement { .. }
        | EffectSpec::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount
        | EffectSpec::GainLifeEqualToDamageDealt { .. }

        | EffectSpec::BasicLandTypeScaled { .. } | EffectSpec::DistinctLandTypePowerToughness { .. }
        | EffectSpec::ObjectSetZoneChange { .. } | EffectSpec::PaymentProtectedDestruction { .. }
        | EffectSpec::ReplacementEffect(_)

        | EffectSpec::LoseLife { .. }
        | EffectSpec::ObjectValueChange { .. }
        | EffectSpec::SetTapped { .. } | EffectSpec::FlipSource | EffectSpec::Transform { .. } | EffectSpec::Meld(_)
        | EffectSpec::Monstrosity { .. }
        | EffectSpec::Renown { .. }
        | EffectSpec::BecomeSaddled
        | EffectSpec::Enlist
        | EffectSpec::ExertObject
        | EffectSpec::PrepareObject { .. }
        | EffectSpec::Phasing { .. }
        | EffectSpec::PhaseOutUntilSourceLeaves { .. }
        | EffectSpec::ReturnTargetAndAttachedAurasToOwnersHands { .. }
        | EffectSpec::SetChosenObjectsTapped { .. }
        | EffectSpec::SetObjectTappedIfDamageDealtToTarget { .. }
        | EffectSpec::DestroyRelatedObjects { .. }
        | EffectSpec::ChooseAndDestroyOneObject { .. }
        | EffectSpec::DestroyAll { .. }
        | EffectSpec::ResolveLandDestructionPayment { .. }
        | EffectSpec::ReanimateAttachedGraveyardCreature { .. }
        | EffectSpec::CreateRuleEffect { .. }
        | EffectSpec::Inspect(_)
        | EffectSpec::ScheduleEffect { .. }
        | EffectSpec::DestroyObjectSet { .. }
        | EffectSpec::DelayedTrigger { .. }
        | EffectSpec::RemoveKeywordFromAttachedWhileSource { .. }
        | EffectSpec::RemoveKeyword { .. }
        | EffectSpec::TriggerPlayerChange { .. }
        | EffectSpec::TapUntappedBasicLandsAndDealDamage { .. }
        | EffectSpec::UpkeepAttachedControllerDamage { .. }
        | EffectSpec::UpkeepAttachedControllerDamagePreventedByPayment { .. }
        | EffectSpec::DamageEachPlayerUnlessPaid { .. }
        | EffectSpec::CreateDelayedDestroy
        | EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice
        | EffectSpec::GainLifeThenDamageControllerCreatureEqualToControllerDamageThisTurn
        | EffectSpec::GainLifeEqualToDamageByPermanentTypeThisTurn { .. }
        | EffectSpec::AnteEachPlayerTopCard { .. }
        | EffectSpec::AnteExchangeTargetWithLibraryTop
        | EffectSpec::ForceBlockAllAttackers
        | EffectSpec::EvenlyDividedDamage { .. }
        | EffectSpec::DividedDamage { .. }
        | EffectSpec::PutCounterSetBasicLandType { .. }
        | EffectSpec::SetBasicLandTypeUntilSourceLeaves { .. }
        | EffectSpec::ArmCounterCleanup { .. }
        | EffectSpec::SourceOwnerLosesHalfLifeRoundedUp
        | EffectSpec::PlayerLosesGame { .. }
        | EffectSpec::ControllerSacrificesNontokenPermanentsOrLoses
        | EffectSpec::ResourceSequence(_)
        | EffectSpec::RandomHandProcedure { .. }
        | EffectSpec::AddControllerManaFromObjectManaValue { .. }
        | EffectSpec::StaticPowerToughness { .. }
        | EffectSpec::StaticGrantAbility { .. }
        | EffectSpec::StaticAttachedPowerToughnessHalfControllerBasicLands { .. }
        | EffectSpec::StaticAnimateNoncreatureArtifactManaValue { .. }
        | EffectSpec::StaticRemoveAllAbilities { .. }
        | EffectSpec::StaticSelectedPermanentEffects { .. }
        | EffectSpec::StaticControl { .. }
        | EffectSpec::StaticBasicLandType { .. }
        | EffectSpec::StaticAttachedChosenBasicLandType { .. }
        | EffectSpec::StaticAnimateBasicLand { .. }
        | EffectSpec::StaticBlockPowerRestriction(_)
        | EffectSpec::AttackIfDefenderControlsUntappedCreaturePowerAtLeast(_)
        | EffectSpec::StaticAdditionalBlockCapacity(_)
        | EffectSpec::CanBlockAnyNumber
        | EffectSpec::StaticAttackUnlessDefenderControlsBasicLand(_)
        | EffectSpec::StaticAttacksEachCombatIfAble | EffectSpec::StaticCantBeBlockedByWalls(_)
        | EffectSpec::StaticUntapRestriction(_)
        | EffectSpec::StaticOptionalSourceUntap
        | EffectSpec::StaticUntapMaximum { .. }
        | EffectSpec::StaticPlayersSkipUntapSteps
        | EffectSpec::StaticOriginalExpansionActionRestriction { .. }
        | EffectSpec::ForbidLandPlaying
        | EffectSpec::ForbidLandBattlefieldEntry
        | EffectSpec::AnyPlayerMaySacrificePermanentsOrTakeDamage { .. } | EffectSpec::BatchOptionalSacrificeOrDamage { .. }
        | EffectSpec::StaticOptionalSkipTurnWhileTapped
        | EffectSpec::OmitDrawStep { .. }
        | EffectSpec::StaticMaximumHandSize { .. }
        | EffectSpec::StaticEffectDiscardMayTopdeck(_)
        | EffectSpec::StaticCantLoseForLifeTotal
        | EffectSpec::StaticReplaceLifeGainWithDraw
        | EffectSpec::RevealedDrawDeniableForLife { .. }
        | EffectSpec::StaticDamageInterception { .. }
        | EffectSpec::StaticCantBeBlockedByPermanentTypes { .. }
        | EffectSpec::StaticLandwalkSubtype { .. }
        | EffectSpec::LandwalkLandQuality(_)
        | EffectSpec::SnowLandwalkSubtype { .. }
        | EffectSpec::LandwalkDoesNotApply
        | EffectSpec::LandPlayAllowance { .. }
        | EffectSpec::StaticUnlimitedLandPlays
        | EffectSpec::StaticManaSpendAs { .. }
        | EffectSpec::StaticSpellCostIncrease { .. }
        | EffectSpec::ChosenCardTypeSpellCostReduction { .. }
        | EffectSpec::InstantSorcerySpellCostReduction { .. }
        | EffectSpec::ActivatedAbilitiesFromCards(_)
        | EffectSpec::AdditionalSacrificeSwampPerBlackManaSymbol { .. }
        | EffectSpec::MorphCostIncrease { .. }
        | EffectSpec::StaticActivatedAbilityCostModification { .. }
        | EffectSpec::Bloodthirst(_) | EffectSpec::Toxic(_)
        | EffectSpec::StaticProtectionFromColor(_)
        | EffectSpec::StaticAttachedProtectionFromColor { .. }
        | EffectSpec::StaticAttachedBlockableOnlyByWalls { .. }
        | EffectSpec::StaticAttachedMustBeBlockedByAllAble { .. }
        | EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn { selector: Some(_), .. }
        | EffectSpec::StaticAttachedCanAttackAsThoughHaste { .. }
        | EffectSpec::StaticRedirectUnblockedCombatDamageToSelf
        | EffectSpec::EntersTapped { .. }
        | EffectSpec::EntersLoseControllerLifeTotal
        | EffectSpec::EntersAsCopy { .. }
        | EffectSpec::EntersChooseValues { .. }
        | EffectSpec::LifePaymentOnEntry { .. }
        | EffectSpec::AdvanceClassLevel { .. }
        | EffectSpec::RoomDoorChange { .. }
        | EffectSpec::Sunburst
        | EffectSpec::EntersWithCounters { .. }
        | EffectSpec::EntersWithVariableCounters { .. }
        | EffectSpec::StaticCounterBackedSelfPrevention { .. }
        | EffectSpec::ChangeSourceCounters { .. }
        | EffectSpec::SetChangeBySourceCounters { .. }
        | EffectSpec::Populate { .. }
        | EffectSpec::TimeTravel { .. }
        | EffectSpec::Proliferate { .. }
        | EffectSpec::PutSourceCountersUpToActivationX { .. }
        | EffectSpec::AddSourceCountersForCreaturesDiedThisTurn { .. }
        | EffectSpec::AddSourceCountersEqualToCapturedDamage { .. }
        | EffectSpec::TapLandsControlledByTargetPlayer { .. }
        | EffectSpec::EmptyTargetPlayerManaPool | crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources { .. })
        | EffectSpec::CopyTargetSpell(_)
        | EffectSpec::BecomeCopyTargetCreature
        | EffectSpec::ExileTargetGainLifeEqualPower
        | EffectSpec::SetColor(_)
        | EffectSpec::SetControllerToUniqueGreatestLifePlayer { .. }
        | EffectSpec::SetController { .. }
        | EffectSpec::ControlTargetForgoingCombatDamage
        | EffectSpec::ChangeTextWords(_)
        | EffectSpec::GrantExtraTurn | EffectSpec::Pump { .. }
        | EffectSpec::SacrificedCreaturesPowerDamageAndExile { .. }
        | EffectSpec::RampageGrant { .. }
        | EffectSpec::CombatCountPowerToughness { .. }
        => {},
        supplemental_effects!() => {},
    }
}

fn visit_conditional<'a>(
    effect: &'a EffectSpec,
    otherwise: Option<&'a EffectSpec>,
    visit: &mut impl FnMut(&'a EffectSpec),
) {
    visit(effect);
    if let Some(otherwise) = otherwise {
        visit(otherwise);
    }
}

pub(crate) fn walk_effects<'a>(effect: &'a EffectSpec, visit: &mut impl FnMut(&'a EffectSpec)) {
    visit(effect);
    visit_children(effect, &mut |child| walk_effects(child, visit));
}

#[cfg(test)]
#[path = "effect_structure_tests.rs"]
mod tests;
