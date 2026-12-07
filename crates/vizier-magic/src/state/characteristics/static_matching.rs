//! Match typed static contributions in the zones where their source functions.
use super::{
    AbilityKind, AbilityZone, CardSubstrate, CharacteristicError, CharacteristicRules,
    CurrentCharacteristics, DefinitionCatalog, MagicState, MatchingStaticContribution, ObjectId,
    ObjectRole, StaticOperation, card_owner, condition_text, derive_before_power_toughness,
    derive_before_power_toughness_without_static, static_selector, static_selector_matches,
    static_source_abilities, substitute_permanent_condition, substitute_static_operation,
};
use crate::state::{ObjectState, Timestamp, ZoneKind};

#[path = "retained_static_matching.rs"]
pub(super) mod retained;

pub(crate) fn source_scope(
    state: &MagicState,
    source: &ObjectState,
) -> Option<(AbilityZone, Timestamp)> {
    match &source.role {
        ObjectRole::Permanent(permanent) if !permanent.phased_out => {
            Some((AbilityZone::Battlefield, permanent.battlefield_timestamp))
        }
        ObjectRole::ZoneCard if !source.is_token() => {
            let zone = state
                .instances
                .get(source.game)?
                .regions
                .get(source.location.region)?
                .kind;
            let zone = match zone {
                ZoneKind::Battlefield => return None,
                ZoneKind::Graveyard => AbilityZone::Graveyard,
                ZoneKind::Library => AbilityZone::Library,
                ZoneKind::Hand => AbilityZone::Hand,
                ZoneKind::Stack => AbilityZone::Stack,
                ZoneKind::Exile => AbilityZone::Exile,
                ZoneKind::Command => AbilityZone::Command,
                ZoneKind::Ante => AbilityZone::Ante,
            };
            Some((zone, source.entered_location_at))
        }
        ObjectRole::Permanent(_)
        | ObjectRole::ZoneCard
        | ObjectRole::Spell(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => None,
    }
}

pub(super) fn matching_static_contributions<'a>(
    state: &MagicState,
    catalog: &'a DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    current: &CurrentCharacteristics,
) -> Result<Vec<MatchingStaticContribution<'a>>, CharacteristicError> {
    matching_static_contributions_for_scope(
        state,
        catalog,
        rules,
        object,
        current,
        crate::state::StaticContributionSourceScope::All,
        true,
    )
}

pub(super) fn matching_static_contributions_for_scope<'a>(
    state: &MagicState,
    catalog: &'a DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    current: &CurrentCharacteristics,
    scope: crate::state::StaticContributionSourceScope,
    include_retained: bool,
) -> Result<Vec<MatchingStaticContribution<'a>>, CharacteristicError> {
    let target = state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?;
    let target_permanent = match &target.role {
        ObjectRole::Permanent(permanent) if !permanent.phased_out => Some(permanent),
        ObjectRole::Permanent(_) => return Ok(Vec::new()),
        ObjectRole::ZoneCard
            if target
                .representation
                .card_like()
                .is_some_and(|card| !matches!(&card.substrate, CardSubstrate::Token { .. })) =>
        {
            None
        }
        ObjectRole::Spell(_) => None,
        ObjectRole::ZoneCard
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => {
            return Ok(Vec::new());
        }
    };

    let mut contributions = Vec::new();
    for source_id in state.static_contribution_sources_for_object(catalog, rules, scope, object)? {
        let Some(source) = state.objects().get(source_id) else {
            continue;
        };
        if source.game != target.game {
            continue;
        }
        let Some((source_zone, source_timestamp)) = source_scope(state, source) else {
            continue;
        };
        let source_current =
            derive_before_power_toughness_without_static(state, catalog, rules, source_id)?;
        let Some(source_controller) = source_current
            .controller
            .or_else(|| card_owner(state, source_id))
        else {
            continue;
        };
        let text_substitutions = &source_current.text_substitutions;
        for &ability_id in &source_current.abilities {
            let ability = catalog
                .ability(ability_id)
                .ok_or(CharacteristicError::UnknownAbility)?;
            if ability.kind != AbilityKind::Static
                || !ability
                    .active_zones
                    .zones
                    .iter()
                    .any(|zone| *zone == source_zone || *zone == AbilityZone::Any)
            {
                continue;
            }
            for (ordinal, contribution) in ability.static_contributions.iter().enumerate() {
                let selector = condition_text::substitute_static_selector(
                    catalog,
                    &contribution.selector,
                    text_substitutions,
                )?;
                let self_grant = object == source_id
                    && selector.object_relation
                        == vizier_content_magic::StaticObjectRelation::Source;
                let spell_grant = selector.spell_grant_filter().is_some_and(|filter| {
                    matches!(target.role, ObjectRole::Spell(_))
                        && filter.matches(catalog, &current.type_line)
                });
                let graveyard_grant = selector.object_relation
                    == vizier_content_magic::StaticObjectRelation::CardsInSourceControllerGraveyard
                    && selector.controller == vizier_content_magic::StaticControllerScope::Any
                    && catalog
                        .registries
                        .card_types
                        .id_for("Creature")
                        .is_some_and(|creature| selector.permanent_types.as_slice() == [creature]);
                // Nonpermanent sources only grant their own zone-scoped abilities.
                if source_zone != AbilityZone::Battlefield && !self_grant {
                    continue;
                }
                if target_permanent.is_none()
                    && !self_grant
                    && !spell_grant
                    && !graveyard_grant
                    && !static_selector::is_unrestricted(&selector)
                {
                    continue;
                }
                if !contribution_matches(
                    state,
                    catalog,
                    rules,
                    (object, current),
                    (source_id, source_controller),
                    &selector,
                    contribution.program,
                )? {
                    continue;
                }
                let operations = catalog
                    .static_operations(contribution.program)
                    .map_err(|_| CharacteristicError::UnknownEffectOperation)?;
                let grants_self = self_grant
                    && operations
                        .iter()
                        .all(|operation| matches!(operation, StaticOperation::GrantAbility { .. }));
                let grants_spell = spell_grant
                    && operations
                        .iter()
                        .all(|operation| matches!(operation, StaticOperation::GrantAbility { .. }));
                // Zone-card selection is limited to actual graveyard activated
                // abilities. It must not allow arbitrary static changes to cards.
                let grants_graveyard = graveyard_grant
                    && !operations.is_empty()
                    && operations.iter().all(|operation| match operation {
                        StaticOperation::GrantAbility {
                            ordinal,
                            independent: false,
                            only_if_no_rampage: false,
                        } => catalog
                            .ability_on_owner(ability.owner, *ordinal)
                            .and_then(|id| catalog.ability(id))
                            .is_some_and(|granted| {
                                granted.kind == AbilityKind::Activated
                                    && granted.active_zones.zones == [AbilityZone::Graveyard]
                            }),
                        _ => false,
                    });
                if (source_zone != AbilityZone::Battlefield && !grants_self)
                    || (target_permanent.is_none()
                        && !grants_self
                        && !grants_spell
                        && !grants_graveyard
                        && operations != [StaticOperation::AddSourceChosenColor])
                {
                    continue;
                }
                if static_source_abilities::abilities_removed(
                    state,
                    catalog,
                    rules,
                    source_id,
                    &source_current,
                    operations,
                    include_retained,
                )? {
                    continue;
                }
                let started_before_power_toughness =
                    static_source_abilities::starts_before_power_toughness(operations);
                if scope == crate::state::StaticContributionSourceScope::BasePowerToughness
                    && !started_before_power_toughness
                    && !derive_before_power_toughness(state, catalog, rules, source_id)?
                        .abilities
                        .contains(&ability_id)
                {
                    continue;
                }
                for (operation_ordinal, operation) in operations.iter().cloned().enumerate() {
                    let operation = substitute_static_operation(operation, text_substitutions);
                    contributions.push(MatchingStaticContribution {
                        started_before_power_toughness,
                        excludes_creatures: catalog
                            .registries
                            .card_types
                            .id_for("Creature")
                            .is_some_and(|creature| {
                                selector.excluded_permanent_types.contains(&creature)
                            }),
                        source: source_id,
                        source_controller,
                        source_ability: ability_id,
                        source_position: (ability.ordinal, ordinal, operation_ordinal),
                        timestamp: source_timestamp,
                        selected_keyword: match &operation {
                            StaticOperation::GrantSelectedKeyword(keyword)
                            | StaticOperation::RemoveSelectedKeyword(keyword)
                            | StaticOperation::ModifyPowerToughness {
                                keyword: Some(keyword),
                                ..
                            } => catalog
                                .registries
                                .keywords
                                .id_for(keyword.oracle_name())
                                .map(|keyword| {
                                    super::substitute_landwalk_keyword(
                                        catalog,
                                        keyword,
                                        text_substitutions,
                                    )
                                }),
                            _ => None,
                        },
                        operation,
                        condition: contribution
                            .condition
                            .as_ref()
                            .map(|condition| {
                                substitute_permanent_condition(
                                    catalog,
                                    condition,
                                    text_substitutions,
                                )
                                .map(condition_text::StaticCondition::from)
                            })
                            .transpose()?,
                    });
                }
            }
        }
    }
    if include_retained && target_permanent.is_some() {
        contributions.extend(retained::matching(
            state,
            catalog,
            rules,
            object,
            current,
            target.game,
        )?);
    }
    contributions.sort_by_key(MatchingStaticContribution::order_key);
    Ok(contributions)
}

fn contribution_matches(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    (object, current): (ObjectId, &CurrentCharacteristics),
    (source, controller): (ObjectId, vizier_core::PlayerId),
    selector: &vizier_content_magic::StaticSelectorDefinition,
    program: vizier_content_magic::ProgramId,
) -> Result<bool, CharacteristicError> {
    use vizier_content_magic::StaticObjectRelation;

    let enchanted_by_any_aura = selector.object_relation
        == StaticObjectRelation::EnchantedByAnyAura
        && selector
            .permanent_types
            .iter()
            .any(|kind| current.type_line.card_types.contains(kind))
        && static_selector::is_enchanted_by_any_aura(state, catalog, rules, object)?;
    let matches = |selector| {
        static_selector_matches(
            state,
            object,
            source,
            selector,
            controller,
            current,
            enchanted_by_any_aura,
        )
    };
    if matches(selector) {
        return Ok(true);
    }
    if selector.object_relation != StaticObjectRelation::AttachedToSource
        || !matches!(
            catalog.static_operations(program),
            Ok([StaticOperation::SetControllerToSourceController
                | StaticOperation::SetControllerToMonarch])
        )
    {
        return Ok(false);
    }
    // The attachment identifies its recipient in layer 2 (CR 303.4m).
    // Enchant legality reads the completed characteristics, including layer 4.
    let mut selector = selector.clone();
    selector.permanent_types.clear();
    selector.subtypes.clear();
    Ok(matches(&selector))
}
