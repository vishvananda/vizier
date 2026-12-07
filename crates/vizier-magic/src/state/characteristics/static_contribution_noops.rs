use vizier_content_magic::StaticOperation;

pub(super) fn is_non_characteristic(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::ProtectionFromColor { .. }
            | StaticOperation::ProtectionFromChosenColor { .. }
            | StaticOperation::ProtectionFromMulticolored { .. }
            | StaticOperation::CounterBackedSelfPrevention { .. }
            | StaticOperation::AuraAttachmentRestriction { .. }
            | StaticOperation::ControllerChangeToOtherPlayerRestriction
            | StaticOperation::CanBlockAnyNumber
            | StaticOperation::BlockableOnlyByWalls
            | StaticOperation::BlockableOnlyByPermanentTypesOrColor { .. }
            | StaticOperation::LandManaProduction(_)
            | StaticOperation::MustBeBlockedIfAble
            | StaticOperation::MustBeBlockedByAllAble
            | StaticOperation::MustBeBlockedByAllFlying
            | StaticOperation::OpponentsMustChooseFlagbearer
            | StaticOperation::CanAttackAsThoughNoDefender
            | StaticOperation::CanAttackAsThoughHaste
            | StaticOperation::CantAttackUnlessControllerSacrificesLand
            | StaticOperation::CantAttackUnlessControllerSacrificesBasicLands { .. }
            | StaticOperation::CantAttack
            | StaticOperation::AttacksEachCombatIfAble
            | StaticOperation::AssignCombatDamageUsingToughness
            | StaticOperation::AttacksAttachedControllerEachCombatIfAble
            | StaticOperation::CantBlock
            | StaticOperation::CantBeBlockedByMoreThanOne
            | StaticOperation::AllowControllerIgnoreAttachedRestrictions { .. }
            | StaticOperation::CantActivateAbilities
            | StaticOperation::AttacksAlone
            | StaticOperation::CantBeTargetedBySpellsUnlessAttackedOrBlocked
            | StaticOperation::CantBlockUnlessControllerPays { .. }
            | StaticOperation::CantAttackUnlessControllerPays { .. }
            | StaticOperation::CanAttackAsThoughHasteUnlessEnteredThisTurn
            | StaticOperation::CantAttackUnlessOtherCreaturesAttack { .. }
            | StaticOperation::CantBlockUnlessOtherCreaturesBlock { .. }
            | StaticOperation::CantBeBlockedByPermanentTypes { .. }
            | StaticOperation::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent
            | StaticOperation::CantBeBlockedByColors(_)
            | StaticOperation::CantBeBlockedByBlockerPowerAtLeast { .. }
            | StaticOperation::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand { .. }
            | StaticOperation::CantBeTargetedByPermanentTypes { .. }
            | StaticOperation::CantBeTargetedByColor { .. }
            | StaticOperation::CantAttackIfAttackedDuringControllersLastTurn
            | StaticOperation::CantCastSpellsWithPermanentType(_)
            | StaticOperation::SetControllerToSourceController
            | StaticOperation::SetControllerToMonarch
            | StaticOperation::CantAttackSourceController
            | StaticOperation::SetBasicLandType(_)
            | StaticOperation::SetNonbasicLandType(_)
            | StaticOperation::SetCapturedCreatureType { .. }
            | StaticOperation::ChangeCapturedCardTypes { .. }
            | StaticOperation::ChangeSelectedCardTypes { .. }
            | StaticOperation::SetColorSet(_)
            | StaticOperation::AddColorSet(_)
            | StaticOperation::SetCardName(_)
            | StaticOperation::SetToSourceChosenColor
            | StaticOperation::AddSourceChosenColor
            | StaticOperation::SetAttachedChosenBasicLandType
            | StaticOperation::AnimateBasicLand { .. }
            | StaticOperation::AnimateNoncreatureArtifactManaValue { .. }
            | StaticOperation::RemoveAllAbilities { .. }
            | StaticOperation::GrantSelectedKeyword(..)
            | StaticOperation::RemoveSelectedKeyword(..)
            | StaticOperation::GrantActivatedAbilitiesFromLandCardsInGraveyards
            | StaticOperation::GrantSelectedSupertype(..)
            | StaticOperation::RemoveSelectedSupertype(..)
            | StaticOperation::GrantAbility { .. }
            | StaticOperation::ModifyAttachedPowerToughnessHalfControllerBasicLands(_)
            | StaticOperation::ModifyAttachedPowerToughnessSnowLands
            | StaticOperation::SetConstantBasePowerToughness { .. }
            | StaticOperation::ModifyPowerToughnessByCount { .. }
            | StaticOperation::ModifyPowerToughnessByOtherControlledSubtype { .. }
            | StaticOperation::ModifyPowerToughness { .. }
            | StaticOperation::ModifyPowerToughnessBySourceCounters { .. }
            | StaticOperation::ModifyPowerToughnessByOpponentCounters { .. }
            | StaticOperation::DefinePowerToughness { .. }
            | StaticOperation::ReplaceManaProduction { .. }
            | StaticOperation::AddManaOnTap { .. }
            | StaticOperation::ReplaceBasicLandMana { .. }
    )
}

pub(super) fn is_captured_or_entry(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::Riot
            | StaticOperation::Tribute { .. }
            | StaticOperation::Bloodthirst { .. }
            | StaticOperation::EntersTapped
            | StaticOperation::EntersAsCopy { .. }
            | StaticOperation::EntersChooseValues { .. }
            | StaticOperation::EntersChooseCharacteristics
            | StaticOperation::EntersChooseStoredInteger { .. }
            | StaticOperation::EntersPayLifeAndStore { .. }
            | StaticOperation::Amplify { .. }
            | StaticOperation::Devour { .. }
            | StaticOperation::EntersWithCounters { .. }
            | StaticOperation::EntersWithCountedCounters(_)
            | StaticOperation::EntersWithGraveyardCardTypeCounters { .. }
            | StaticOperation::EntersWithVariableCounters { .. }
            | StaticOperation::EntersExilesCreatureCardsWithVariableCounters { .. }
            | StaticOperation::ModifyCapturedPowerToughness { .. }
            | StaticOperation::SetCapturedBasePowerToughness { .. }
            | StaticOperation::SetCapturedBaseToughness { .. }
            | StaticOperation::ModifyConstantPowerToughness { .. }
            | StaticOperation::GrantCapturedKeyword { .. }
            | StaticOperation::GrantCapturedSupertype { .. }
            | StaticOperation::RemoveCapturedSupertype { .. }
            | StaticOperation::GrantCapturedLandTypeLandwalk { .. }
            | StaticOperation::GrantCapturedSnowLandTypeLandwalk { .. }
            | StaticOperation::GrantKeyword { .. }
            | StaticOperation::GrantSupertype { .. }
            | StaticOperation::RemoveCapturedKeywordFromSourceAttachment { .. }
            | StaticOperation::RemoveCapturedKeywordFromTarget { .. }
            | StaticOperation::CantBeBlocked { .. }
            | StaticOperation::CantBeRegenerated { .. }
            | StaticOperation::CantBeBlockedByWallsForTarget { .. }
            | StaticOperation::SetCapturedBasicLandType { .. }
            | StaticOperation::SetCapturedColor { .. }
            | StaticOperation::SetSourceChosenColor { .. }
            | StaticOperation::SetCapturedColors { .. }
            | StaticOperation::SetCapturedController { .. }
            | StaticOperation::SetCapturedCreatureType { .. }
            | StaticOperation::ChangeCapturedCardTypes { .. }
            | StaticOperation::SetCapturedBasePowerToughnessToManaValue { .. }
            | StaticOperation::CanAttackAsThoughNoDefenderForTarget { .. }
    )
}
