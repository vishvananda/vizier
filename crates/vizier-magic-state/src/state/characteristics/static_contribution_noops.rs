use vizier_content_magic::StaticOperation;

/// The operations that the base characteristic pass leaves alone: another
/// layer, another pass or the place that asks the rule applies them. The list
/// holds power changes and granted keywords, so it does not say that an
/// operation changes no characteristic.
pub(super) fn is_non_characteristic(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::ProtectionFromColor { .. }
            | StaticOperation::ProtectionFromChosenColor { .. }
            | StaticOperation::ProtectionFromMulticolored { .. }
            | StaticOperation::ProtectionFromObjects { .. }
            | StaticOperation::ProtectionFromSharedColors { .. }
            | StaticOperation::ProtectionKeepsAttachments(..)
            | StaticOperation::CounterBackedSelfPrevention { .. }
            | StaticOperation::AuraAttachmentRestriction { .. }
            | StaticOperation::ControllerChangeToOtherPlayerRestriction
            | StaticOperation::AdditionalBlockCapacity { .. }
            | StaticOperation::CanBlockAnyNumber
            | StaticOperation::BlockableOnlyByWalls
            | StaticOperation::BlockableOnlyByPermanentTypesOrColor { .. }
            | StaticOperation::LandManaProduction(_)
            | StaticOperation::LandTapManaUnit(_)
            | StaticOperation::ManaMultiplier(_)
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
            | StaticOperation::Goaded
            | StaticOperation::BlocksEachCombatIfAble
            | StaticOperation::AssignCombatDamageUsingToughness
            | StaticOperation::AttacksAttachedControllerEachCombatIfAble
            | StaticOperation::LethalDamageUsesPower
            | StaticOperation::CantBlock
            | StaticOperation::CantBeBlockedByMoreThanOne
            | StaticOperation::CantBeBlockedExceptByThreeOrMore
            | StaticOperation::MayAssignCombatDamageAsUnblocked
            | StaticOperation::CantBeBlockedByGreaterPower
            | StaticOperation::AllowControllerIgnoreAttachedRestrictions { .. }
            | StaticOperation::CantActivateAbilities
            | StaticOperation::Prohibited(_)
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
            | StaticOperation::CantBeBlockedByDescribed { .. }
            | StaticOperation::CantBlockDescribed { .. }
            | StaticOperation::AttachOnlyTo { .. }
            | StaticOperation::RequiredBlockers { .. }
            | StaticOperation::DraggedAttackers { .. }
            | StaticOperation::RequiredCompanion { .. }
            | StaticOperation::ByPlayer { .. }
            | StaticOperation::CantBeBlockedByBlockerPowerAtLeast { .. }
            | StaticOperation::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand { .. }
            | StaticOperation::CantBeTargetedByPermanentTypes { .. }
            | StaticOperation::CantBeTargetedByColor { .. }
            | StaticOperation::CantBeTargetedBy { .. }
            | StaticOperation::CantAttackIfAttackedDuringControllersLastTurn
            | StaticOperation::CantCastSpellsWithPermanentType(_)
            | StaticOperation::SetControllerToSourceController
            | StaticOperation::SetControllerToMonarch
            | StaticOperation::CantAttackSourceController
            | StaticOperation::CantAttackSourceControllerOrPlaneswalkers
            | StaticOperation::CantAttackSourceControllerUnlessPaid { .. }
            | StaticOperation::CantBlockSourceControllerUnlessPaid { .. }
            | StaticOperation::SetBasicLandType(_)
            | StaticOperation::SetNonbasicLandType(_)
            | StaticOperation::SetCapturedCreatureType { .. }
            | StaticOperation::AddCapturedSubtype { .. }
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
            | StaticOperation::SetBasePowerToughnessToManaValue
            | StaticOperation::SetBasePowerToughnessToCounterCount { .. }
            | StaticOperation::SetBasePowerToughnessByValue { .. }
            | StaticOperation::SetBasePowerByValue { .. }
            | StaticOperation::SetBaseToughnessByValue { .. }
            | StaticOperation::SetConstantBasePower { .. }
            | StaticOperation::ChangeToSourceChosenSubtype { .. }
            | StaticOperation::SetConstantBaseToughness { .. }
            | StaticOperation::ModifyPowerToughnessByCount { .. }
            | StaticOperation::ModifyPowerToughnessByValue { .. }
            | StaticOperation::ModifyPowerToughnessByOtherControlledSubtype { .. }
            | StaticOperation::ModifyPowerToughness { .. }
            | StaticOperation::ModifyPowerToughnessBySourceCounters { .. }
            | StaticOperation::ModifyPowerToughnessByOpponentCounters { .. }
            | StaticOperation::ModifyPowerToughnessByOwnCounters { .. }
            | StaticOperation::DefinePowerToughness { .. }
            // Applied in layer 7a, before the effects of the other layers.
            | StaticOperation::DefinePowerToughnessByValue { .. }
            // Applied to the base characteristics of its own object.
            | StaticOperation::DefineCharacteristics { .. }
            | StaticOperation::ChooseLandTapColor { .. }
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
            | StaticOperation::EntersByProgram(_)
            | StaticOperation::EntersChooseCharacteristics
            | StaticOperation::EntersChooseStoredInteger { .. }
            | StaticOperation::EntersChooseCounters(_)
            | StaticOperation::EntersPayLifeAndStore { .. }
            | StaticOperation::Amplify { .. }
            | StaticOperation::Devour { .. }
            | StaticOperation::DevourPerDevoured
            | StaticOperation::EntersExilingCards { .. }
            | StaticOperation::EntersReading { .. }
            | StaticOperation::TurnedFaceUpCounters { .. }
            | StaticOperation::TurnedFaceUpAttach
            | StaticOperation::TurnedFaceUpCountersByCount { .. }
            | StaticOperation::EntersWithCounters { .. }
            | StaticOperation::EntersWithCountersByCount { .. }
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
            | StaticOperation::SwitchPowerToughness { .. }
            | StaticOperation::CantBeBlocked { .. }
            | StaticOperation::CantBeRegenerated { .. }
            | StaticOperation::CantBeBlockedByWallsForTarget { .. }
            | StaticOperation::TimedObjectRule { .. }
            | StaticOperation::TimedBlockRequirement { .. }
            | StaticOperation::CantBeBlockedByObjects { .. }
            | StaticOperation::RuleMatching { .. }
            | StaticOperation::PlayerRule { .. }
            | StaticOperation::SetCapturedBasicLandType { .. }
            | StaticOperation::SetCapturedColor { .. }
            | StaticOperation::SetSourceChosenColor { .. }
            | StaticOperation::SetCapturedColors { .. }
            | StaticOperation::GrantActivatedAbilitiesFromPermanent { .. }
            | StaticOperation::SetCapturedController { .. }
            | StaticOperation::SetCapturedCreatureType { .. }
            | StaticOperation::AddCapturedSubtype { .. }
            | StaticOperation::ChangeCapturedCardTypes { .. }
            | StaticOperation::SetCapturedBasePowerToughnessToManaValue { .. }
            | StaticOperation::CanAttackAsThoughNoDefenderForTarget { .. }
    )
}

#[cfg(test)]
mod lethal_damage_tests {
    use super::*;

    #[test]
    fn lethal_damage_rule_is_not_a_characteristic_mutation() {
        assert!(is_non_characteristic(
            &StaticOperation::LethalDamageUsesPower
        ));
    }
}
