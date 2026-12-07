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
            | QueryKind::SourceCanTransform
            | QueryKind::Controller
            | QueryKind::MeldCandidates
            | QueryKind::Owner
            | QueryKind::ObjectManaValue
            | QueryKind::ObjectToughness
            | QueryKind::ObjectPower
            | QueryKind::ObjectIsTapped
            | QueryKind::ObjectIsSuspended
            | QueryKind::ObjectIsSuspected
            | QueryKind::SpellManaSpent
            | QueryKind::SpellManaColorsSpent
            | QueryKind::ObjectCastingManaColors
            | QueryKind::PlayerCardsDrawnThisTurn
            | QueryKind::GiftWasPromised
            | QueryKind::GiftRecipient
            | QueryKind::SpellUsedTeamwork
            | QueryKind::SpellCastDuringOwnMainPhase
            | QueryKind::SpellWasKicked
            | QueryKind::SpellProwlPaid
            | QueryKind::ObjectIsSnow
            | QueryKind::PlayerControlsSnowSwamp
            | QueryKind::ControlledPermanentColorCount
            | QueryKind::PlayerControlsOwnCommander
            | QueryKind::PlayerHandSize
            | QueryKind::ControlledBasicLandTypeCount
            | QueryKind::ControlledBasicLandCount
            | QueryKind::ControlledSnowLandCount
            | QueryKind::ControlledCreatureDistinctPowerCount
            | QueryKind::ControlledCreaturesPowerAtLeastCount
            | QueryKind::ObjectSetManaSymbols
            | QueryKind::ControllerDevotion
            | QueryKind::ControlledPermanentCount
            | QueryKind::ControlledPermanentThreshold
            | QueryKind::ControlledCreaturesWithCounterCount
            | QueryKind::OpponentsDamageThisTurn
            | QueryKind::PlayerDamageThisTurn
            | QueryKind::PlayerDamageByPermanentTypeThisTurn
            | QueryKind::ObjectCounterCount
            | QueryKind::ObjectReferenceCounterCount
            | QueryKind::DepartedObjectHadCounters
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
            | QueryKind::ObjectOwner
            | QueryKind::PlayerLifeTotal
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
            | QueryKind::RegionObjectCount
            | QueryKind::TargetMatchesCharacteristics
            | QueryKind::ObjectHasCardName
            | QueryKind::ObjectsAboveSourceByCardTypeCount
            | QueryKind::ObjectInRegion
            | QueryKind::ObjectInSet
            | QueryKind::TargetManaValue
            | QueryKind::TargetHasColors
            | QueryKind::CurrentObject
            | QueryKind::ImmediateSuccessor
            | QueryKind::AttachedObject
            | QueryKind::ImmediateSuccessorInRegion
            | QueryKind::TargetObject
            | QueryKind::OpponentOfPlayer
            | QueryKind::ObjectDealtDamageToOpponentThisTurn
            | QueryKind::TargetHasKeyword
            | QueryKind::PlayersAreOpponents
            | QueryKind::OpponentsAtLeast
            | QueryKind::TargetIsSnow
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
