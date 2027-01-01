//! Exhaustive optional-hand reconstruction vocabulary.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_rules::QueryKind;

#[rustfmt::skip]
pub(in crate::game) fn query(value: QueryKind) -> bool {
    match value {
        QueryKind::TargetLegal | QueryKind::Controller
        | QueryKind::PlayerHandSize | QueryKind::TargetController
        | QueryKind::ObjectInformation | QueryKind::ObjectSetSize
        | QueryKind::TargetMatchesCharacteristics | QueryKind::TargetObject
        => true,
        QueryKind::DistinctManaCosts | QueryKind::Permission | QueryKind::Restrictions
        | QueryKind::Cost | QueryKind::Characteristics
        | QueryKind::Visibility | QueryKind::Terminal
        | QueryKind::ProposalAffectedIsSource | QueryKind::ProposalDamageAmount
        | QueryKind::Owner | QueryKind::ObjectManaValue
        | QueryKind::ObjectToughness | QueryKind::ControlledBasicLandCount
        | QueryKind::ControlledSnowLandCount | QueryKind::PlayerDamageThisTurn
        | QueryKind::ObjectCounterCount | QueryKind::CreaturesDiedThisTurn
        | QueryKind::TargetPower | QueryKind::ObjectChosenBasicLandType
        | QueryKind::ObjectCharacteristicCount | QueryKind::ObjectStoredInteger
        | QueryKind::ObjectEntryLifePaid | QueryKind::ObjectOwner
        | QueryKind::PlayerLifeTotal | QueryKind::AbilityActivationsThisTurn
        | QueryKind::ObjectAttackedThisTurn | QueryKind::ObjectBlockedOrWasBlockedSinceLastUpkeep
        | QueryKind::ActivePlayer | QueryKind::ObjectContinuouslyControlledBySinceTurnStart
        | QueryKind::TargetSetSize | QueryKind::ObjectsAboveSourceByCardTypeCount
        | QueryKind::ObjectInRegion | QueryKind::TargetManaValue
        | QueryKind::TargetHasColors | QueryKind::PlayerDamageByPermanentTypeThisTurn
        | QueryKind::CurrentObject | QueryKind::CounterableCount
        | QueryKind::ObjectHasCardName | QueryKind::ObjectPower
        | QueryKind::ObjectOtherBattlefieldSubtypeCount | QueryKind::ObjectIsTapped
        | QueryKind::OpponentOfPlayer | QueryKind::ObjectIsSnow
        | QueryKind::PlayerControlsSnowSwamp | QueryKind::TargetToughness
        | QueryKind::ObjectDealtDamageToOpponentThisTurn | QueryKind::TargetHasKeyword
        | QueryKind::PlayersAreOpponents | QueryKind::TargetIsSnow
        | QueryKind::AnyPlayerLifeAtMost | QueryKind::SpellWasKicked
        | QueryKind::ControlledBasicLandTypeCount | QueryKind::PlayerAttackedThisTurn
        | QueryKind::PlayerSpeed | QueryKind::ControlledCreaturesWithCounterCount
        | QueryKind::SpellManaColorsSpent | QueryKind::ActivationManaColorsSpent
        | QueryKind::ActivationManaColorMask | QueryKind::ObjectSetColorMask
        | QueryKind::ControlledCreaturesPowerAtLeastCount
        | QueryKind::GiftWasPromised | QueryKind::GiftRecipient
        | QueryKind::ModeChooser | QueryKind::OpponentsDamageThisTurn
        | QueryKind::OpponentsCardsDrawnThisTurn | QueryKind::ControlledCreatureDistinctPowerCount
        | QueryKind::ObjectIsSuspected | QueryKind::SpellManaSpent
        | QueryKind::ControllerDevotion | QueryKind::ControlledPermanentCount
        | QueryKind::PlayerPermanentLeftBattlefieldThisTurn | QueryKind::MeldCandidates
        | QueryKind::SpellUsedTeamwork | QueryKind::SourceCanTransform
        | QueryKind::MatchingChosenColors
        | QueryKind::ObjectChosenColor | QueryKind::EmergeSacrificeToughness
        | QueryKind::ControlledPermanentColorCount | QueryKind::VoidCondition
        | QueryKind::PlayerControlsOwnCommander | QueryKind::PlayerGainedLifeThisTurn
        | QueryKind::LibraryTopSharesSourceCreatureType | QueryKind::PlayerOpponentsAttackedThisCombat
        | QueryKind::PlayerCelebration | QueryKind::ObjectOtherControlledSubtypeCount
        | QueryKind::SpellCastDuringOwnMainPhase | QueryKind::SpellProwlPaid
        | QueryKind::ObjectSetManaSymbols | QueryKind::ObjectIsSuspended
        | QueryKind::PlayerNonhandSpellsCastThisTurn | QueryKind::ObjectCastingManaColors
        | QueryKind::PlayerCardsDrawnThisTurn | QueryKind::OwnedCommandersOnBattlefieldOrCommand
        | QueryKind::ImmediateSuccessor | QueryKind::AttachedObject
        | QueryKind::AttachedObjects | QueryKind::SacrificeableObjects
        | QueryKind::ObjectReferenceCounterCount | QueryKind::ImmediateSuccessorInRegion
        | QueryKind::ResolvingSourceCounterCount | QueryKind::ObjectInSet
        | QueryKind::ObjectCouldAttackThisTurn | QueryKind::ObjectAcquiredByThisTurn
        | QueryKind::ObjectContinuouslyControlledSinceTimestamp | QueryKind::OpponentsAtLeast
        | QueryKind::ControlledPermanentThreshold | QueryKind::DepartedObjectHadCounters
        | QueryKind::PlayerHasCitysBlessing | QueryKind::RegionObjectCount
        | QueryKind::SamePlayer | QueryKind::OpponentCount
        | QueryKind::PlayerLifeGainedThisTurn | QueryKind::PlayerSpellsCastThisTurn
        | QueryKind::PlayerGraveyardCardTypeCount | QueryKind::PlayerPartySize
        | QueryKind::FilteredCreatureDeathsThisTurn | QueryKind::PlayerStartingLife
        | QueryKind::SpellCastTest | QueryKind::PlayerFact
        | QueryKind::TurnWindow | QueryKind::SpellTimesKicked
        | QueryKind::ConjureMark | QueryKind::ConjuredSince
        | QueryKind::IntensityAdded | QueryKind::SoleObject
        | QueryKind::CounterKindTag | QueryKind::DefendingPlayer
        | QueryKind::AttackedRecipient | QueryKind::PlayerAttacksPlayer
        | QueryKind::AttachedPlayer | QueryKind::ChosenPlayer
        | QueryKind::ChosenObject | QueryKind::PlayerAttackedPlayerThisTurn
        | QueryKind::PlayerAttackedPlayerLastTurn | QueryKind::PlayerExtreme
        | QueryKind::PlayerGroupExtreme | QueryKind::PlayerCounterExtreme
        | QueryKind::ChosenAnchorWord | QueryKind::AbilityActionUntaken
        | QueryKind::RememberedPlayer
        | QueryKind::ObjectDirectlyAboveSourceByCardTypeCount | QueryKind::AbilityResolutionsThisTurn
        | QueryKind::AnnouncedShare | QueryKind::PermanentCastingMana
        | QueryKind::PlayerSetSize | QueryKind::PlayerCopies
        | QueryKind::PlayerCount | QueryKind::DamageUntilLethal
        | QueryKind::SpellAnnouncedX | QueryKind::ObjectTimesKicked
        | QueryKind::SpellObjectTarget | QueryKind::DamageUntilLethalFromResolving
        | QueryKind::PlayerInSet | QueryKind::PlayerLifeMayBecome
        | QueryKind::StackCopiesOfCards | QueryKind::AttachableToHost
        | QueryKind::PlayerSeatedAfter | QueryKind::ObjectCastTest
        | QueryKind::GrantingObject | QueryKind::CreatorCounterCount
        | QueryKind::ProtectedByOpponent | QueryKind::ControlExchangePossible
        | QueryKind::ObjectColorMask | QueryKind::ObjectTimesMutated
        | QueryKind::ObjectAsTarget | QueryKind::ObjectExcessDamageThisTurn
        => false,
    }
}
