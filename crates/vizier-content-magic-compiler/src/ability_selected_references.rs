//! Subtype references contributed by selected static effects.
pub(super) fn selected_effect_subtypes<'a>(
    selector: &'a crate::StaticPermanentSelector,
    effects: &'a [crate::StaticPermanentEffect],
) -> Vec<&'a str> {
    let mut subtypes = selector
        .subtypes
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    subtypes.extend(
        selector
            .predicate
            .iter()
            .flat_map(|predicate| predicate.subtypes()),
    );
    subtypes.extend(effects.iter().filter_map(|effect| match effect {
                    crate::StaticPermanentEffect::ChangeCardTypes {
                        subtype: Some(subtype),
                        ..
                    } => Some(subtype.as_str()),
                    crate::StaticPermanentEffect::ChangeCardTypes { subtype: None, .. }
                    | crate::StaticPermanentEffect::ControlByMonarch
                    | crate::StaticPermanentEffect::RequireAttackEachCombatIfAble
                    | crate::StaticPermanentEffect::RestrictAttackOfSourceController
                    | crate::StaticPermanentEffect::RestrictAttackOfSourceControllerOrPlaneswalkers
                    | crate::StaticPermanentEffect::RemoveAllAbilities
                    | crate::StaticPermanentEffect::SetCardName(_)
                    | crate::StaticPermanentEffect::SetColors(_)
                    | crate::StaticPermanentEffect::AddColor(_)
                    | crate::StaticPermanentEffect::ProtectionFromMulticolored { .. }
                    | crate::StaticPermanentEffect::CanBlockAnyNumber
                    | crate::StaticPermanentEffect::GrantActivatedAbilitiesFromLandCardsInGraveyards
                    | crate::StaticPermanentEffect::SetSourceChosenColor
                    | crate::StaticPermanentEffect::AddSourceChosenColorToAllObjects
                    | crate::StaticPermanentEffect::SetBasePowerToughness { .. }
                    | crate::StaticPermanentEffect::SetBasePower(_)
                    | crate::StaticPermanentEffect::SourceChosenSubtype { .. }
                    | crate::StaticPermanentEffect::SetBaseToughness(_)
                    | crate::StaticPermanentEffect::ModifyPowerToughness { .. }
                    | crate::StaticPermanentEffect::ModifyPowerToughnessSnowLands
                    | crate::StaticPermanentEffect::GrantKeyword(_)
                    | crate::StaticPermanentEffect::GrantSupertype(_)
                    | crate::StaticPermanentEffect::RemoveSupertype(_)
                    | crate::StaticPermanentEffect::RemoveKeyword(_)
                    | crate::StaticPermanentEffect::RestrictAuraAttachment { .. }
                    | crate::StaticPermanentEffect::RestrictControllerChangeToOtherPlayers
                    | crate::StaticPermanentEffect::RestrictBlockersByPermanentTypes(_)
                    | crate::StaticPermanentEffect::RestrictBlockersByPermanentTypesOrColor { .. }
                    | crate::StaticPermanentEffect::RestrictBlockersByPowerAtLeast { .. }
                    | crate::StaticPermanentEffect::RestrictBlockersByPowerAtLeastIfDefenderControlsSnowLand { .. }
                    | crate::StaticPermanentEffect::RestrictBlockersUnlessAttackingOwnerOrOwnersPermanent
                    | crate::StaticPermanentEffect::RestrictAttackUnlessControllerSacrificesLand
                    | crate::StaticPermanentEffect::RestrictAttackUnlessControllerSacrificesBasicLands { .. }
                    | crate::StaticPermanentEffect::RestrictBlockersByColor(_)
                    | crate::StaticPermanentEffect::RestrictTargetingByPermanentTypes { .. }
                    | crate::StaticPermanentEffect::RestrictTargetingUnlessAttackedOrBlocked
                    | crate::StaticPermanentEffect::RestrictBlockUnlessControllerPays { .. }
                    | crate::StaticPermanentEffect::RestrictAttackUnlessControllerPays { .. }
                    | crate::StaticPermanentEffect::RestrictAttackOfSourceControllerUnlessPaid { .. }
                    | crate::StaticPermanentEffect::RestrictTargetingByColor { .. }
                    | crate::StaticPermanentEffect::RestrictAttackersToAlone
                    | crate::StaticPermanentEffect::CombatParticipationRequirement { .. }
                    | crate::StaticPermanentEffect::BlockableOnlyByWalls
                    | crate::StaticPermanentEffect::ReplaceLandManaWith(_)
                    | crate::StaticPermanentEffect::RestrictBlocking
                    | crate::StaticPermanentEffect::RestrictToAtMostOneBlocker
        | crate::StaticPermanentEffect::AllowControllerIgnoreAttachedRestrictions { .. }
                    | crate::StaticPermanentEffect::RestrictActivatedAbilities
                     | crate::StaticPermanentEffect::AssignCombatDamageEqualToToughness
        | crate::StaticPermanentEffect::RestrictAttacking
                    | crate::StaticPermanentEffect::RequireAttackAttachedControllerEachCombatIfAble
                    | crate::StaticPermanentEffect::RestrictAttackIfAttackedDuringControllersLastTurn
                    | crate::StaticPermanentEffect::RestrictControllerSpellCastingByPermanentType(_)
                    | crate::StaticPermanentEffect::GrantChosenLandTypeLandwalk
                    | crate::StaticPermanentEffect::GrantChosenSnowLandTypeLandwalk => None,
                }));
    subtypes
}
