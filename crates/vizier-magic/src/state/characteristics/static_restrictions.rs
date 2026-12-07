use vizier_content_magic::{
    DefinitionCatalog, ManaColor, PermanentType, StaticOperation, StaticTargetingOrigin,
};
use vizier_core::{ObjectId, PlayerId};

use super::{
    CharacteristicError, CharacteristicRules, derive_characteristics_shared, derive_without_static,
    matching_static_contributions,
};
use crate::state::MagicState;

pub(crate) fn cant_be_blocked_by_permanent_types(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<Vec<PermanentType>>, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .filter_map(|contribution| match contribution.operation {
                StaticOperation::CantBeBlockedByPermanentTypes { permanent_types } => {
                    Some(permanent_types)
                }
                _ => None,
            })
            .collect(),
    )
}

/// One component of a cost paid while declaring an attacker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AttackLandSacrificeRequirement {
    pub(crate) count: u16,
    pub(crate) basic_land_type: Option<vizier_content_magic::BasicLandType>,
}

/// Every land-sacrifice requirement this object carries while attacking.
/// Separate contributions remain distinct so a subtype-restricted cost cannot
/// be paid with an arbitrary land selected for another contribution.
pub(crate) fn attack_land_sacrifice_requirements(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<AttackLandSacrificeRequirement>, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .filter_map(|contribution| match contribution.operation {
                StaticOperation::CantAttackUnlessControllerSacrificesLand => {
                    Some(AttackLandSacrificeRequirement {
                        count: 1,
                        basic_land_type: None,
                    })
                }
                StaticOperation::CantAttackUnlessControllerSacrificesBasicLands {
                    count,
                    basic_land_type,
                } => Some(AttackLandSacrificeRequirement {
                    count,
                    basic_land_type: Some(basic_land_type),
                }),
                _ => None,
            })
            .collect(),
    )
}

pub(crate) fn attack_controller_mana_cost(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<u32, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    matching_static_contributions(state, catalog, rules, object, &current)?
        .into_iter()
        .filter_map(|contribution| match contribution.operation {
            StaticOperation::CantAttackUnlessControllerPays { generic_cost } => Some(generic_cost),
            _ => None,
        })
        .try_fold(0_u32, |total, cost| {
            total
                .checked_add(cost)
                .ok_or(CharacteristicError::NumericOverflow)
        })
}

pub(crate) fn block_controller_mana_cost(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<u32, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    matching_static_contributions(state, catalog, rules, object, &current)?
        .into_iter()
        .filter_map(|contribution| match contribution.operation {
            StaticOperation::CantBlockUnlessControllerPays { generic_cost } => Some(generic_cost),
            _ => None,
        })
        .try_fold(0_u32, |total, cost| {
            total
                .checked_add(cost)
                .ok_or(CharacteristicError::NumericOverflow)
        })
}

pub(crate) fn attacks_alone(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .any(|contribution| contribution.operation == StaticOperation::AttacksAlone),
    )
}

pub(crate) fn combat_participation_restrictions(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<vizier_content_magic::StaticRestriction>, CharacteristicError> {
    let player = derive_without_static(state, catalog, rules, object)?.controller;
    combat_participation_restrictions_for_player(state, catalog, rules, object, player)
}

pub(crate) fn combat_participation_restrictions_for_player(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    restriction_player: Option<PlayerId>,
) -> Result<Vec<vizier_content_magic::StaticRestriction>, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    let mut restrictions = Vec::new();
    let mut query = super::CharacteristicQuery::reference(state, catalog, rules);
    for contribution in matching_static_contributions(state, catalog, rules, object, &current)? {
        if crate::state::ignored_restrictions::ignored(
            state,
            contribution.source,
            contribution.source_ability,
            restriction_player,
        ) {
            continue;
        }
        // Selected blocker limits are live and must be checked on declaration.
        if matches!(
            &contribution.operation,
            StaticOperation::CantBeBlockedByMoreThanOne
        ) {
            if contribution.condition_holds(&mut query)? {
                restrictions
                    .push(vizier_content_magic::StaticRestriction::CantBeBlockedByMoreThanOne);
            }
            continue;
        }
        let restriction = match contribution.operation {
            StaticOperation::AttacksEachCombatIfAble => {
                Some(vizier_content_magic::StaticRestriction::AttacksEachCombatIfAble)
            }
            StaticOperation::AssignCombatDamageUsingToughness => Some(vizier_content_magic::StaticRestriction::AssignCombatDamageUsingToughness),
            StaticOperation::CantAttack => Some(vizier_content_magic::StaticRestriction::CantAttack),
            StaticOperation::CantBlock => Some(vizier_content_magic::StaticRestriction::CantBlock),
            StaticOperation::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent => Some(
                vizier_content_magic::StaticRestriction::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent,
            ),
            StaticOperation::CantActivateAbilities => Some(vizier_content_magic::StaticRestriction::CantActivateAbilities),
            StaticOperation::CantAttackUnlessOtherCreaturesAttack { minimum } => Some(
                vizier_content_magic::StaticRestriction::CantAttackUnlessOtherCreaturesAttack {
                    minimum,
                },
            ),
            StaticOperation::CantBlockUnlessOtherCreaturesBlock { minimum } => Some(
                vizier_content_magic::StaticRestriction::CantBlockUnlessOtherCreaturesBlock {
                    minimum,
                },
            ),
            StaticOperation::CantBeBlockedByBlockerPowerAtLeast { minimum_power } => Some(
                vizier_content_magic::StaticRestriction::CantBeBlockedByBlockerPowerAtLeast { minimum_power },
            ),
            StaticOperation::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand {
                minimum_power,
            } => Some(
                vizier_content_magic::StaticRestriction::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand {
                    minimum_power,
                },
            ),
            _ => None,
        };
        restrictions.extend(restriction);
    }
    if super::suspect::blocking_restriction(&mut query, object, &current)? {
        restrictions.push(vizier_content_magic::StaticRestriction::CantBlock);
    }
    Ok(restrictions)
}

pub(crate) fn cant_attack_source_controller(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    defending_player: PlayerId,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .any(|contribution| {
                contribution.operation == StaticOperation::CantAttackSourceController
                    && contribution.source_controller == defending_player
            }),
    )
}

pub(crate) fn cant_be_blocked_by_colors(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<ManaColor>, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .filter_map(|contribution| match contribution.operation {
                StaticOperation::CantBeBlockedByColors(colors) => Some(colors),
                _ => None,
            })
            .flatten()
            .collect(),
    )
}

pub(crate) fn targeting_restrictions(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<(StaticTargetingOrigin, TargetingRestriction)>, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .filter_map(|contribution| match contribution.operation {
                StaticOperation::CantBeTargetedByPermanentTypes {
                    origin,
                    permanent_types,
                } => Some((
                    origin,
                    TargetingRestriction::PermanentTypes(permanent_types),
                )),
                StaticOperation::CantBeTargetedByColor { origin, color } => {
                    Some((origin, TargetingRestriction::SourceColor(color)))
                }
                _ => None,
            })
            .collect(),
    )
}

pub(crate) fn targeting_requires_combat_history(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .any(|contribution| {
                contribution.operation
                    == StaticOperation::CantBeTargetedBySpellsUnlessAttackedOrBlocked
            }),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TargetingRestriction {
    PermanentTypes(Vec<PermanentType>),
    SourceColor(ManaColor),
}

pub(crate) fn aura_attachment_prohibited(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    aura: ObjectId,
    existing_attachment: bool,
) -> Result<bool, CharacteristicError> {
    let current = derive_characteristics_shared(state, catalog, rules, object)?;
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .any(|contribution| {
                let StaticOperation::AuraAttachmentRestriction {
                    source_attachment_exempt,
                    preserve_existing,
                } = contribution.operation
                else {
                    return false;
                };
                !(existing_attachment && preserve_existing
                    || source_attachment_exempt && contribution.source == aura)
            }),
    )
}

pub(crate) fn controller_change_to_other_player_prohibited(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    new_controller: PlayerId,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .any(|contribution| {
                contribution.source_controller != new_controller
                    && contribution.operation
                        == StaticOperation::ControllerChangeToOtherPlayerRestriction
            }),
    )
}

pub(crate) fn cant_attack_if_attacked_during_controllers_last_turn(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    previous_controller_turn: Option<crate::state::TurnId>,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    let Some(last_declared_turn) = state.objects().get(object).and_then(|target| {
        let crate::state::ObjectRole::Permanent(permanent) = &target.role else {
            return None;
        };
        permanent.last_declared_attacker_turn
    }) else {
        return Ok(false);
    };
    Ok(Some(last_declared_turn) == previous_controller_turn
        && matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .any(|contribution| {
                contribution.operation
                    == StaticOperation::CantAttackIfAttackedDuringControllersLastTurn
            }))
}

pub(crate) fn controller_cannot_cast_spells_with_permanent_type(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    player: PlayerId,
    permanent_type: PermanentType,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    if current.controller != Some(player) {
        return Ok(false);
    }
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .any(|contribution| {
                contribution.operation
                    == StaticOperation::CantCastSpellsWithPermanentType(permanent_type)
            }),
    )
}
