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

pub(super) use vizier_content_magic::{
    applies_from_a_grant, starts_before_ability_layer as starts_before_ability,
};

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
    let can_lose_ability_in_type_layer = !starts_before_type_layer(starting_operations);
    let sets_types = starting_operations
        .iter()
        .any(super::land_types::removes_abilities_in_type_layer);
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
                        catalog,
                        rules,
                        (object, current),
                        (source, controller),
                        &contribution.selector,
                    )?
                {
                    continue;
                }
                let operations = catalog
                    .static_operations(contribution.program)
                    .map_err(|_| CharacteristicError::UnknownEffectOperation)?;
                if operations.iter().any(|operation| {
                    matches!(operation, StaticOperation::RemoveAllAbilities { .. })
                        && can_lose_ability
                        && !(is_creature
                            && crate::state::retained_static::continues_after_departure(operation))
                }) {
                    return Ok(true);
                }
                if can_lose_ability_in_type_layer
                    && operations
                        .iter()
                        .any(super::land_types::removes_abilities_in_type_layer)
                    && !(sets_types
                        && sets_types_of(
                            state,
                            catalog,
                            rules,
                            (object, current),
                            (source, &source_current),
                        )?)
                {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

// A land type setter removes the printed rules text of a land in layer 4
// (CR 305.7). Another layer-4 effect of that text depends on the setter
// (CR 613.8a), so it never exists, whatever the timestamps are. An effect that
// started in an earlier layer continues (CR 613.6).
fn starts_before_type_layer(operations: &[StaticOperation]) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            StaticOperation::SetCardName(_) | StaticOperation::SetControllerToSourceController
        )
    })
}

/// Whether a land type setter of `land` applies to `other` too, so the two
/// setters depend on each other and keep the timestamp order (CR 613.8b).
fn sets_types_of(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    (land, current): (ObjectId, &CurrentCharacteristics),
    other: (ObjectId, &CurrentCharacteristics),
) -> Result<bool, CharacteristicError> {
    let Some(controller) = current.controller else {
        return Ok(false);
    };
    for ability in current
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
    {
        for contribution in &ability.static_contributions {
            let setter = catalog
                .static_operations(contribution.program)
                .map_err(|_| CharacteristicError::UnknownEffectOperation)?
                .iter()
                .any(super::land_types::removes_abilities_in_type_layer);
            if setter
                && static_selector_matches(
                    state,
                    catalog,
                    rules,
                    other,
                    (land, controller),
                    &contribution.selector,
                )?
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
