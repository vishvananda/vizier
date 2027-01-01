//! Runtime query dispatch classification.
use super::QueryKind;

pub(super) const fn is_runtime_query(kind: QueryKind) -> bool {
    matches!(
        kind,
        QueryKind::PlayerNonhandSpellsCastThisTurn
            | QueryKind::OwnedCommandersOnBattlefieldOrCommand
            | QueryKind::LibraryTopSharesSourceCreatureType
            | QueryKind::EmergeSacrificeToughness
            | QueryKind::ObjectChosenColor
            | QueryKind::MatchingChosenColors
            | QueryKind::ObjectColorMask
            | QueryKind::ObjectSetColorMask
            | QueryKind::SourceCanTransform
            | QueryKind::Controller
            | QueryKind::MeldCandidates
            | QueryKind::Owner
            | QueryKind::ObjectManaValue
            | QueryKind::SpellAnnouncedX
            | QueryKind::ObjectTimesKicked
            | QueryKind::ObjectToughness
            | QueryKind::ObjectPower
            | QueryKind::ObjectIsTapped
            | QueryKind::ObjectIsSuspended
            | QueryKind::ObjectIsSuspected
            | QueryKind::SpellManaSpent
            | QueryKind::SpellManaColorsSpent
            | QueryKind::ActivationManaColorsSpent
            | QueryKind::ActivationManaColorMask
            | QueryKind::SpellTimesKicked
            | QueryKind::ConjureMark
            | QueryKind::ConjuredSince
            | QueryKind::IntensityAdded
            | QueryKind::RememberedPlayer
            | QueryKind::AbilityResolutionsThisTurn
            | QueryKind::AnnouncedShare
            | QueryKind::PermanentCastingMana
            | QueryKind::ObjectCastingManaColors
            | QueryKind::PlayerCardsDrawnThisTurn
            | QueryKind::PlayerLifeGainedThisTurn
            | QueryKind::PlayerGraveyardCardTypeCount
            | QueryKind::PlayerPartySize
            | QueryKind::PlayerExtreme
            | QueryKind::PlayerGroupExtreme
            | QueryKind::PlayerCounterExtreme
            | QueryKind::FilteredCreatureDeathsThisTurn
            | QueryKind::PlayerSpellsCastThisTurn
            | QueryKind::GiftWasPromised
            | QueryKind::GiftRecipient
            | QueryKind::ModeChooser
            | QueryKind::SpellUsedTeamwork
            | QueryKind::SpellCastDuringOwnMainPhase
            | QueryKind::SpellWasKicked
            | QueryKind::SpellProwlPaid
            | QueryKind::SpellCastTest
            | QueryKind::ObjectCastTest
            | QueryKind::ObjectIsSnow
            | QueryKind::PlayerControlsSnowSwamp
            | QueryKind::PlayerLifeMayBecome
            | QueryKind::ControlledPermanentColorCount
            | QueryKind::PlayerControlsOwnCommander
            | QueryKind::PlayerHandSize
            | QueryKind::ControlledBasicLandTypeCount
            | QueryKind::ControlledBasicLandCount
            | QueryKind::ControlledSnowLandCount
            | QueryKind::ControlledCreatureDistinctPowerCount
            | QueryKind::ControlledCreaturesPowerAtLeastCount
            | QueryKind::DistinctManaCosts
            | QueryKind::ObjectSetManaSymbols
            | QueryKind::ControllerDevotion
            | QueryKind::ControlledPermanentCount
            | QueryKind::ControlledPermanentThreshold
            | QueryKind::ControlledCreaturesWithCounterCount
            | QueryKind::OpponentsDamageThisTurn
            | QueryKind::OpponentsCardsDrawnThisTurn
            | QueryKind::PlayerDamageThisTurn
            | QueryKind::PlayerDamageByPermanentTypeThisTurn
            | QueryKind::ObjectCounterCount
            | QueryKind::DamageUntilLethal
            | QueryKind::DamageUntilLethalFromResolving
            | QueryKind::ObjectReferenceCounterCount
            | QueryKind::CreatorCounterCount
            | QueryKind::DepartedObjectHadCounters
            | QueryKind::AbilityActionUntaken
            | QueryKind::ResolvingSourceCounterCount
            | QueryKind::VoidCondition
            | QueryKind::PlayerGainedLifeThisTurn
            | QueryKind::PlayerHasCitysBlessing
            | QueryKind::PlayerCelebration
            | QueryKind::PlayerPermanentLeftBattlefieldThisTurn
            | QueryKind::CreaturesDiedThisTurn
            | QueryKind::TargetController
            | QueryKind::TargetPower
            | QueryKind::TargetToughness
            | QueryKind::ObjectChosenBasicLandType
            | QueryKind::ObjectCharacteristicCount
            | QueryKind::ObjectOtherBattlefieldSubtypeCount
            | QueryKind::ObjectOtherControlledSubtypeCount
            | QueryKind::ObjectStoredInteger
            | QueryKind::ObjectEntryLifePaid
            | QueryKind::ObjectTimesMutated
            | QueryKind::ObjectOwner
            | QueryKind::OpponentCount
            | QueryKind::PlayerLifeTotal
            | QueryKind::PlayerStartingLife
            | QueryKind::PlayerFact
            | QueryKind::TurnWindow
            | QueryKind::PlayerSpeed
            | QueryKind::AnyPlayerLifeAtMost
            | QueryKind::AbilityActivationsThisTurn
            | QueryKind::PlayerOpponentsAttackedThisCombat
            | QueryKind::PlayerAttackedThisTurn
            | QueryKind::ObjectAttackedThisTurn
            | QueryKind::ObjectCouldAttackThisTurn
            | QueryKind::ObjectAcquiredByThisTurn
            | QueryKind::ObjectBlockedOrWasBlockedSinceLastUpkeep
            | QueryKind::ActivePlayer
            | QueryKind::ObjectContinuouslyControlledBySinceTurnStart
            | QueryKind::ObjectContinuouslyControlledSinceTimestamp
            | QueryKind::TargetSetSize
            | QueryKind::ObjectSetSize
            | QueryKind::CounterKindTag
            | QueryKind::PlayerSetSize
            | QueryKind::PlayerInSet
            | QueryKind::PlayerCopies
            | QueryKind::PlayerCount
            | QueryKind::DefendingPlayer
            | QueryKind::AttackedRecipient
            | QueryKind::PlayerAttacksPlayer
            | QueryKind::AttachedPlayer
            | QueryKind::ChosenAnchorWord
            | QueryKind::ChosenPlayer
            | QueryKind::PlayerAttackedPlayerThisTurn
            | QueryKind::PlayerAttackedPlayerLastTurn
            | QueryKind::SoleObject
            | QueryKind::RegionObjectCount
            | QueryKind::TargetMatchesCharacteristics
            | QueryKind::ObjectHasCardName
            | QueryKind::ObjectsAboveSourceByCardTypeCount
            | QueryKind::ObjectDirectlyAboveSourceByCardTypeCount
            | QueryKind::ObjectInRegion
            | QueryKind::ObjectInSet
            | QueryKind::TargetManaValue
            | QueryKind::TargetHasColors
            | QueryKind::CurrentObject
            | QueryKind::ObjectInformation
            | QueryKind::ObjectAsTarget
            | QueryKind::CounterableCount
            | QueryKind::ImmediateSuccessor
            | QueryKind::AttachedObject
            | QueryKind::AttachedObjects
            | QueryKind::SacrificeableObjects
            | QueryKind::ChosenObject
            | QueryKind::ImmediateSuccessorInRegion
            | QueryKind::GrantingObject
            | QueryKind::TargetObject
            | QueryKind::OpponentOfPlayer
            | QueryKind::PlayerSeatedAfter
            | QueryKind::ObjectDealtDamageToOpponentThisTurn
            | QueryKind::ObjectExcessDamageThisTurn
            | QueryKind::ProtectedByOpponent
            | QueryKind::ControlExchangePossible
            | QueryKind::TargetHasKeyword
            | QueryKind::PlayersAreOpponents
            | QueryKind::SamePlayer
            | QueryKind::StackCopiesOfCards
            | QueryKind::AttachableToHost
            | QueryKind::SpellObjectTarget
            | QueryKind::OpponentsAtLeast
            | QueryKind::TargetIsSnow
    )
}

/// Queries about the resolving spell or ability, its announcement or its
/// targets. `RulesQuery` has no answer for them.
pub const fn reads_resolution(kind: QueryKind) -> bool {
    matches!(
        kind,
        QueryKind::GiftRecipient
            | QueryKind::ModeChooser
            | QueryKind::GiftWasPromised
            | QueryKind::ObjectCastingManaColors
            | QueryKind::ResolvingSourceCounterCount
            | QueryKind::DamageUntilLethalFromResolving
            | QueryKind::SpellCastDuringOwnMainPhase
            | QueryKind::SpellCastTest
            | QueryKind::SpellManaColorsSpent
            | QueryKind::ActivationManaColorsSpent
            | QueryKind::ActivationManaColorMask
            | QueryKind::SpellTimesKicked
            | QueryKind::ConjureMark
            | QueryKind::ConjuredSince
            | QueryKind::IntensityAdded
            | QueryKind::RememberedPlayer
            | QueryKind::AbilityResolutionsThisTurn
            | QueryKind::AnnouncedShare
            | QueryKind::PermanentCastingMana
            | QueryKind::SpellManaSpent
            | QueryKind::SpellProwlPaid
            | QueryKind::SpellUsedTeamwork
            | QueryKind::SpellWasKicked
            | QueryKind::TargetHasKeyword
    )
}

pub(super) fn evaluate_void(
    queries: &dyn super::RuntimeQueries,
    out: vizier_rules::Register,
    registers: &mut super::RegisterFile,
) -> Result<(), super::EvaluationError> {
    let holds = queries
        .void_condition()
        .ok_or(super::EvaluationError::MissingStateQuery(
            QueryKind::VoidCondition,
        ))?;
    registers.insert(out.index, super::RuntimeValue::Bool(holds));
    Ok(())
}

pub(super) fn evaluate_block_history(
    queries: &dyn super::RuntimeQueries,
    out: vizier_rules::Register,
    object: vizier_rules::Register,
    player: vizier_rules::Register,
    registers: &mut super::RegisterFile,
) -> Result<(), super::EvaluationError> {
    let missing = super::EvaluationError::MissingStateQuery(
        QueryKind::ObjectBlockedOrWasBlockedSinceLastUpkeep,
    );
    let object = match super::target_value(registers, object.index)? {
        super::TargetRef::Object(object) => super::ObjectReference::Live(*object),
        super::TargetRef::Player(_) | super::TargetRef::Team(_) => return Err(missing),
    };
    let participated = queries
        .object_blocked_or_was_blocked_since_last_upkeep(
            &object,
            super::player_value(registers, player.index)?,
        )
        .ok_or(missing)?;
    registers.insert(out.index, super::RuntimeValue::Bool(participated));
    Ok(())
}
