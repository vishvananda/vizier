//! A contribution needs its source ability when it starts applying.
use super::{
    CharacteristicError, CharacteristicQuery, MatchingStaticContribution,
    derive_before_power_toughness,
};
use super::{
    CharacteristicRules, CurrentCharacteristics, MagicState,
    derive_before_power_toughness_without_static, static_selector_matches,
};
use crate::state::{ObjectRole, StaticContributionSourceScope};
use vizier_content_magic::{AbilityKind, AbilityZone, DefinitionCatalog, StaticOperation};
use vizier_core::ObjectId;

pub(super) fn starts_before_power_toughness(operations: &[StaticOperation]) -> bool {
    operations.iter().any(|operation| {
        super::static_contribution::is_type_operation(operation)
            || matches!(
                operation,
                StaticOperation::SetCardName(_)
                    | StaticOperation::SetControllerToSourceController
                    | StaticOperation::SetControllerToMonarch
                    | StaticOperation::SetColorSet(_)
                    | StaticOperation::AddColorSet(_)
                    | StaticOperation::SetToSourceChosenColor
                    | StaticOperation::AddSourceChosenColor
                    | StaticOperation::RemoveAllAbilities { .. }
                    | StaticOperation::GrantSelectedKeyword(_)
                    | StaticOperation::RemoveSelectedKeyword(_)
                    | StaticOperation::GrantAbility { .. }
                    | StaticOperation::ModifyPowerToughness {
                        keyword: Some(_),
                        ..
                    }
            )
    })
}

pub(super) fn keeps_contribution(
    query: &CharacteristicQuery<'_>,
    contribution: &MatchingStaticContribution<'_>,
) -> Result<bool, CharacteristicError> {
    if contribution.started_before_power_toughness {
        return Ok(true);
    }
    let game = query
        .state
        .objects()
        .get(contribution.source)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    if !query.state.has_static_contribution_sources(
        game,
        query.catalog,
        query.rules,
        StaticContributionSourceScope::BeforePowerToughness,
    )? {
        return Ok(true);
    }
    Ok(
        derive_before_power_toughness(
            query.state,
            query.catalog,
            query.rules,
            contribution.source,
        )?
        .abilities
        .contains(&contribution.source_ability),
    )
}

// Effects that started in an earlier layer continue after their source loses the
// ability (CR 613.6). A layer-6 grant or a later rule requires the ability itself.
pub(super) fn starts_before_ability(operations: &[StaticOperation]) -> bool {
    operations.iter().any(|operation| {
        super::static_contribution::is_type_operation(operation)
            || matches!(
                operation,
                StaticOperation::SetCardName(_)
                    | StaticOperation::SetControllerToSourceController
                    | StaticOperation::SetControllerToMonarch
                    | StaticOperation::SetColorSet(_)
                    | StaticOperation::AddColorSet(_)
                    | StaticOperation::SetToSourceChosenColor
                    | StaticOperation::AddSourceChosenColor
            )
    })
}

pub(super) fn abilities_removed(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    current: &CurrentCharacteristics,
    starting_operations: &[StaticOperation],
    include_retained: bool,
) -> Result<bool, CharacteristicError> {
    let target = state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?;
    let ObjectRole::Permanent(_) = &target.role else {
        return Ok(false);
    };
    let can_lose_ability = !starts_before_ability(starting_operations);
    let can_lose_ability_in_type_layer = !starts_in_or_before_type_layer(starting_operations);
    if !can_lose_ability && !can_lose_ability_in_type_layer {
        return Ok(false);
    }
    let is_creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .is_some_and(|creature| current.type_line.card_types.contains(&creature));
    if include_retained
        && can_lose_ability
        && !is_creature
        && super::static_matching::retained::matching(
            state,
            catalog,
            rules,
            object,
            current,
            target.game,
        )?
        .iter()
        .any(|contribution| {
            matches!(
                contribution.operation,
                StaticOperation::RemoveAllAbilities { .. }
            ) && contribution.condition.is_none()
        })
    {
        return Ok(true);
    }
    for source in state.static_ability_removal_sources(target.game, catalog, rules)? {
        let source_state = state
            .objects()
            .get(source)
            .ok_or(CharacteristicError::UnknownObject)?;
        if !matches!(&source_state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        {
            continue;
        }
        let source_current =
            derive_before_power_toughness_without_static(state, catalog, rules, source)?;
        let Some(controller) = source_current.controller else {
            continue;
        };
        for ability in source_current
            .abilities
            .iter()
            .filter_map(|id| catalog.ability(*id))
        {
            if ability.kind != AbilityKind::Static
                || !ability
                    .active_zones
                    .zones
                    .contains(&AbilityZone::Battlefield)
            {
                continue;
            }
            for contribution in &ability.static_contributions {
                if contribution.condition.is_some()
                    || !static_selector_matches(
                        state,
                        object,
                        source,
                        &contribution.selector,
                        controller,
                        current,
                        contribution.selector.object_relation
                            == vizier_content_magic::StaticObjectRelation::EnchantedByAnyAura
                            && contribution
                                .selector
                                .permanent_types
                                .iter()
                                .any(|kind| current.type_line.card_types.contains(kind))
                            && super::static_selector::is_enchanted_by_any_aura(
                                state, catalog, rules, object,
                            )?,
                    )
                {
                    continue;
                }
                if catalog
                    .static_operations(contribution.program)
                    .map_err(|_| CharacteristicError::UnknownEffectOperation)?
                    .iter()
                    .any(|operation| {
                        (matches!(operation, StaticOperation::RemoveAllAbilities { .. })
                            && can_lose_ability
                            && !(is_creature
                                && crate::state::retained_static::continues_after_departure(
                                    operation,
                                )))
                            || (super::land_types::removes_abilities_in_type_layer(operation)
                                && can_lose_ability_in_type_layer)
                    })
                {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

// CR 613.6: an effect that already began in an earlier layer continues.
// Color (layer 5), ability (layer 6), and numeric effects cannot start after
// a layer-4 replacement has removed their source's printed ability.
fn starts_in_or_before_type_layer(operations: &[StaticOperation]) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            StaticOperation::SetCardName(_)
                | StaticOperation::SetControllerToSourceController
                | StaticOperation::ChangeSelectedCardTypes { .. }
                | StaticOperation::SetBasicLandType(_)
                | StaticOperation::SetNonbasicLandType(_)
                | StaticOperation::SetAttachedChosenBasicLandType
                | StaticOperation::GrantSelectedSupertype(_)
                | StaticOperation::RemoveSelectedSupertype(_)
                | StaticOperation::AnimateBasicLand { .. }
                | StaticOperation::AnimateNoncreatureArtifactManaValue { .. }
        )
    })
}
