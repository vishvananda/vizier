//! Match typed static contributions in the zones where their source functions.
use std::borrow::Cow;
use std::sync::Arc;
use vizier_core::PlayerId;

use super::required_blocking::deferred_bound;
use super::{
    AbilityKind, AbilityZone, CardSubstrate, CharacteristicError, CharacteristicRules,
    CurrentCharacteristics, DefinitionCatalog, MagicState, MatchingStaticContribution, ObjectId,
    ObjectRole, StaticOperation, card_owner, condition_text, derive_before_power_toughness,
    derive_before_power_toughness_without_static, source_control, static_granted, static_selector,
    static_selector_matches, static_source_abilities, substitute_permanent_condition,
    substitute_static_operation,
};
use crate::state::{ObjectState, Timestamp, ZoneKind};
use vizier_content_magic::{
    AbilityDefinition, StaticContribution, StaticObjectFilter, StaticSelectorDefinition,
};

#[path = "retained_static_matching.rs"]
pub(super) mod retained;

/// The zone and timestamp of a spell that is the source of a contribution to
/// itself. A spell supplies no other object.
fn own_spell_scope(source: &ObjectState) -> Option<(AbilityZone, Timestamp)> {
    matches!(source.role, ObjectRole::Spell(_))
        .then_some((AbilityZone::Stack, source.entered_location_at))
}

pub fn source_scope(state: &MagicState, source: &ObjectState) -> Option<(AbilityZone, Timestamp)> {
    match &source.role {
        ObjectRole::Permanent(permanent) if !permanent.phased_out => {
            // An Aura, Equipment or Fortification takes a new timestamp as
            // it becomes attached (rule 613.7e).
            let timestamp = state
                .attached_since(source.game, source.id)
                .map_or(permanent.battlefield_timestamp, |since| {
                    since.max(permanent.battlefield_timestamp)
                });
            Some((AbilityZone::Battlefield, timestamp))
        }
        ObjectRole::ZoneCard if !source.is_token() => {
            let region = state
                .instances
                .get(source.game)?
                .regions
                .get(source.location.region)?;
            if crate::state::variant_deck::is_variant_deck(region) {
                return None;
            }
            let zone = match region.kind {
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
        // Each emblem is its own object with its own timestamp (613.7).
        ObjectRole::Emblem { .. } => Some((AbilityZone::Command, source.entered_location_at)),
        ObjectRole::Permanent(_)
        | ObjectRole::ZoneCard
        | ObjectRole::Spell(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_) => None,
    }
}

/// Which sources a match reads.
#[derive(Debug, Clone, Copy)]
pub(super) struct MatchingScope {
    pub(super) sources: crate::state::StaticContributionSourceScope,
    pub(super) include_retained: bool,
    /// Read granted static abilities too. Only the layers from layer 6 ask.
    pub(super) granted: bool,
    /// Leave the keyword of a layer 6 grant to the layer, which learns what
    /// each object has there (rule 613.8a). Every other reader passes the
    /// characteristics after the layer.
    pub(super) defer_keywords: bool,
    /// The layers that read the contributions.
    pub(super) layers: LayersRead,
}

/// Which layers read the contributions that a match returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LayersRead {
    /// Layer 2 alone, to find the controller of the matched object.
    Control,
    /// The blocker restrictions that can read goad after all layers (509.1b).
    Blocking,
    Any,
}

/// The grants whose selector can read a keyword of the same layer. A static
/// keyword grant is a modifier that carries the keyword.
const fn grants_in_the_ability_layer(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::GrantSelectedKeyword(_)
            | StaticOperation::ModifyPowerToughness {
                keyword: Some(_),
                ..
            }
            | StaticOperation::GrantAbility {
                independent: false,
                only_if_no_rampage: false,
                ..
            }
    )
}

pub(super) fn matching_static_contributions<'a>(
    state: &MagicState,
    catalog: &'a DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    current: &CurrentCharacteristics,
) -> Result<Vec<MatchingStaticContribution<'a>>, CharacteristicError> {
    matching_in_layers(state, catalog, rules, object, current, LayersRead::Any)
}

pub(super) fn matching_in_layers<'a>(
    state: &MagicState,
    catalog: &'a DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    current: &CurrentCharacteristics,
    layers: LayersRead,
) -> Result<Vec<MatchingStaticContribution<'a>>, CharacteristicError> {
    matching_static_contributions_for_scope(
        state,
        catalog,
        rules,
        object,
        current,
        MatchingScope {
            sources: crate::state::StaticContributionSourceScope::All,
            include_retained: true,
            granted: true,
            defer_keywords: false,
            layers,
        },
    )
}

/// The contributions of the rules that `asks` names which match `object` and
/// whose guards hold now (rule 611.3a). The reader of a rule comes here, so
/// no rule applies without its guard.
pub(super) fn rule_contributions<'a>(
    state: &MagicState,
    catalog: &'a DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    current: &CurrentCharacteristics,
    asks: impl Fn(&StaticOperation) -> bool,
) -> Result<Vec<MatchingStaticContribution<'a>>, CharacteristicError> {
    let mut query = super::CharacteristicQuery::reference(state, catalog, rules);
    let mut held = Vec::new();
    for contribution in matching_static_contributions(state, catalog, rules, object, current)? {
        if asks(&contribution.operation) && contribution.condition_holds(&mut query)? {
            held.push(contribution);
        }
    }
    Ok(held)
}

/// Whether static contributions can apply to the object, and its permanent
/// state when it is one.
fn takes_contributions(target: &ObjectState) -> bool {
    match &target.role {
        ObjectRole::Permanent(permanent) => !permanent.phased_out,
        ObjectRole::ZoneCard => target
            .representation
            .card_like()
            .is_some_and(|card| !matches!(&card.substrate, CardSubstrate::Token { .. })),
        ObjectRole::Spell(_) => true,
        ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RequiredKeyword {
    Named(vizier_content_magic::KeywordAbilityId),
    Toxic,
}

/// The keyword that a selector asks of the objects it describes.
fn filtered_keyword(
    catalog: &DefinitionCatalog,
    filter: Option<&StaticObjectFilter>,
) -> Option<RequiredKeyword> {
    match filter {
        Some(StaticObjectFilter::HasToxic) => Some(RequiredKeyword::Toxic),
        Some(StaticObjectFilter::HasKeyword(keyword)) => catalog
            .registries
            .keywords
            .id_for(keyword.oracle_name())
            .map(RequiredKeyword::Named),
        Some(
            StaticObjectFilter::AnyCounter
            | StaticObjectFilter::AttackingLastChosenPlayer
            | StaticObjectFilter::Counter(_)
            | StaticObjectFilter::Modified
            | StaticObjectFilter::State(_),
        )
        | None => None,
    }
}

/// What the source of static abilities has, and its "you": none for a source
/// without a controller and an owner.
fn source_facts(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    matched: Option<ObjectId>,
) -> Result<Option<(Arc<CurrentCharacteristics>, PlayerId)>, CharacteristicError> {
    let current = derive_before_power_toughness_without_static(state, catalog, rules, source)?;
    let stated = current.controller;
    let controller =
        source_control::source_controller(state, catalog, rules, source, stated, matched)?
            .or_else(|| card_owner(state, source));
    Ok(controller.map(|controller| (current, controller)))
}

/// Whether the ability is a static ability that functions in `zone`.
fn functions_in(ability: &AbilityDefinition, zone: AbilityZone) -> bool {
    ability.kind == AbilityKind::Static
        && ability
            .active_zones
            .zones
            .iter()
            .any(|active| *active == zone || *active == AbilityZone::Any)
}

/// Whether the contribution belongs to layer 2, which settles the controller
/// before any other ability is read (rule 613.1b). The selector of another
/// contribution can ask for that controller, so a read of layer 2 leaves it
/// out.
fn sets_controller(
    catalog: &DefinitionCatalog,
    contribution: &StaticContribution,
) -> Result<bool, CharacteristicError> {
    Ok(catalog
        .static_operations(contribution.program)
        .map_err(|_| CharacteristicError::UnknownEffectOperation)?
        .iter()
        .any(super::static_monarch_control::sets_controller))
}

/// Only blocker restrictions read goad after all layers (509.1b).
/// The query for goaders also reads static contributions, so leave the
/// predicate out of that query and evaluate it at most once per object.
fn goad_matcher<'a>(
    state: &'a MagicState,
    catalog: &'a DefinitionCatalog,
    rules: &'a CharacteristicRules,
    object: ObjectId,
    layers: LayersRead,
) -> impl FnMut(&mut Cow<'_, StaticSelectorDefinition>) -> Result<bool, CharacteristicError> + 'a {
    let mut goaded = None;
    move |selector| {
        if selector.object_filter
            != Some(StaticObjectFilter::State(
                vizier_rules::ObjectStateFact::Goaded,
            ))
        {
            return Ok(true);
        }
        if layers != LayersRead::Blocking {
            return Ok(false);
        }
        let matches = if let Some(cached) = goaded {
            cached
        } else {
            let value =
                !super::required_blocking::goaders(state, catalog, rules, object)?.is_empty();
            goaded = Some(value);
            value
        };
        if matches {
            selector.to_mut().object_filter = None;
        }
        Ok(matches)
    }
}

pub(super) fn matching_static_contributions_for_scope<'a>(
    state: &MagicState,
    catalog: &'a DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    current: &CurrentCharacteristics,
    MatchingScope {
        sources: scope,
        include_retained,
        granted: from_abilities,
        defer_keywords,
        layers,
    }: MatchingScope,
) -> Result<Vec<MatchingStaticContribution<'a>>, CharacteristicError> {
    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
    crate::state::profile::record_static_contribution_match();
    let target = state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?;
    if !takes_contributions(target) {
        return Ok(Vec::new());
    }
    let target_permanent = if let ObjectRole::Permanent(permanent) = &target.role {
        Some(permanent)
    } else {
        None
    };

    let matched = (layers == LayersRead::Control).then_some(object);
    let mut contributions = Vec::new();
    let mut no_abilities_gated = Vec::new();
    let mut matches_goad = goad_matcher(state, catalog, rules, object, layers);
    let granted = if from_abilities {
        static_granted::statics(state, catalog, rules, target.game)?
    } else {
        None
    };
    let mut sources =
        state.static_contribution_sources_for_object(catalog, rules, scope, object)?;
    if let Some(granted) = &granted {
        granted.add_sources(&mut sources, object);
    }
    for source_id in sources {
        let Some(source) = state.objects().get(source_id) else {
            continue;
        };
        if source.game != target.game {
            continue;
        }
        let Some((source_zone, source_timestamp)) = source_scope(state, source).or_else(|| {
            (source_id == object)
                .then(|| own_spell_scope(source))
                .flatten()
        }) else {
            continue;
        };
        let Some((source_current, source_controller)) =
            source_facts(state, catalog, rules, source_id, matched)?
        else {
            continue;
        };
        let text_substitutions = &source_current.text_substitutions;
        // A permanent and an emblem affect every object that their abilities
        // describe (rule 113.6).
        let in_play = source_zone == AbilityZone::Battlefield
            || matches!(source.role, ObjectRole::Emblem { .. });
        let granted_here = granted
            .as_ref()
            .map_or(&[][..], |granted| granted.of(source_id));
        let abilities = source_current
            .abilities
            .iter()
            .map(|&ability| (ability, source_timestamp, false))
            .chain(
                granted_here
                    .iter()
                    .map(|granted| (granted.ability, granted.timestamp, true)),
            );
        for (ability_id, ability_timestamp, is_granted) in abilities {
            let ability = catalog
                .ability(ability_id)
                .ok_or(CharacteristicError::UnknownAbility)?;
            if !functions_in(ability, source_zone) {
                continue;
            }
            // So does a card whose ability states its zone (rule 113.6b). An
            // ability of every zone supplies only its own card there.
            let supplies_others = in_play || ability.active_zones.zones.contains(&source_zone);
            for (ordinal, contribution) in ability.static_contributions.iter().enumerate() {
                if layers == LayersRead::Control && !sets_controller(catalog, contribution)? {
                    continue;
                }
                let mut selector = condition_text::substitute_static_selector(
                    catalog,
                    &contribution.selector,
                    text_substitutions,
                )?;
                let self_grant =
                    object == source_id && selector.object_relation.describes_source_alone();
                // A zone domain describes objects that are not permanents.
                let zones = selector.object_relation.zone_domain().is_some();
                let spell_grant = grants_to_spell(catalog, &selector, target, current);
                let graveyard_grant = is_graveyard_creature_grant(catalog, &selector);
                // Nonpermanent sources only grant their own zone-scoped abilities.
                if !supplies_others && !self_grant {
                    continue;
                }
                if target_permanent.is_none()
                    && !self_grant
                    && !zones
                    && !spell_grant
                    && !graveyard_grant
                    && !static_selector::is_unrestricted(&selector)
                {
                    continue;
                }
                if !matches_goad(&mut selector)? {
                    continue;
                }
                let required = filtered_keyword(catalog, selector.object_filter.as_ref());
                // A keyword that the catalog does not name is on no object,
                // so its selector stays and selects nothing.
                if defer_keywords
                    && required.is_some()
                    && catalog
                        .static_operations(contribution.program)
                        .is_ok_and(|operations| operations.iter().all(grants_in_the_ability_layer))
                {
                    selector.to_mut().object_filter = None;
                }
                let bound = deferred_bound(catalog, contribution.program, &mut selector);
                // A selector that reads present objects selects for layer 6
                // and later alone, which the readers of granted abilities
                // apply. Its test reads other objects before abilities, which
                // must not ask it again.
                if (!from_abilities && reads_present_objects(&selector))
                    || !contribution_matches(
                        state,
                        catalog,
                        rules,
                        (object, current),
                        (source_id, source_controller),
                        &selector,
                        contribution.program,
                    )?
                {
                    continue;
                }
                let operations = catalog
                    .static_operations(contribution.program)
                    .map_err(|_| CharacteristicError::UnknownEffectOperation)?;
                if !zone_admits_operations(
                    catalog,
                    ability,
                    operations,
                    (supplies_others, target_permanent.is_some()),
                    (self_grant, spell_grant, graveyard_grant),
                    zones,
                ) {
                    continue;
                }
                // A granted ability already accounts for each loss of all
                // abilities, in timestamp order.
                if is_granted {
                    if !static_source_abilities::applies_from_a_grant(operations) {
                        continue;
                    }
                } else if static_source_abilities::abilities_removed(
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
                let gates_no_abilities = selector.object_filter
                    == Some(StaticObjectFilter::State(
                        vizier_rules::ObjectStateFact::NoAbilities,
                    ));
                let excludes_creatures = excludes_creature_type(catalog, &selector);
                let condition = substituted_condition(
                    catalog,
                    contribution.condition.as_ref(),
                    text_substitutions,
                )?;
                for (operation_ordinal, operation) in operations.iter().cloned().enumerate() {
                    let operation = substitute_static_operation(operation, text_substitutions);
                    if gates_no_abilities {
                        no_abilities_gated.push(contributions.len());
                    }
                    contributions.push(MatchingStaticContribution {
                        bound: bound.clone(),
                        started_before_power_toughness,
                        excludes_creatures,
                        source: source_id,
                        source_controller,
                        source_ability: ability_id,
                        source_position: (ability.ordinal, ordinal, operation_ordinal),
                        // What a card states about itself applies first in
                        // its layer (rule 613.3).
                        timestamp: if self_grant && zones {
                            Timestamp(0)
                        } else {
                            ability_timestamp
                        },
                        selected_keyword: selected_keyword(catalog, &operation, text_substitutions),
                        required_keyword: required
                            .filter(|_| grants_in_the_ability_layer(&operation)),
                        operation,
                        value: contribution.value,
                        condition: condition.clone(),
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
    if !no_abilities_gated.is_empty()
        && has_direct_protection(
            state,
            catalog,
            rules,
            object,
            current,
            target.game,
            &contributions,
        )?
    {
        retain_unindexed(&mut contributions, &no_abilities_gated);
    }
    contributions.sort_by_key(MatchingStaticContribution::order_key);
    Ok(contributions)
}

fn retain_unindexed<T>(items: &mut Vec<T>, excluded: &[usize]) {
    let mut drop = excluded.iter().copied().peekable();
    let mut index = 0_usize;
    items.retain(|_| {
        let keep = drop.peek().copied() != Some(index);
        if !keep {
            drop.next();
        }
        index += 1;
        keep
    });
}

fn grants_to_spell(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    target: &ObjectState,
    current: &CurrentCharacteristics,
) -> bool {
    matches!(target.role, ObjectRole::Spell(_))
        && selector
            .spell_grant_filter()
            .is_some_and(|filter| filter.matches_spell(catalog, &current.type_line, current.colors))
}

fn is_graveyard_creature_grant(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
) -> bool {
    selector.object_relation
        == vizier_content_magic::StaticObjectRelation::CardsInSourceControllerGraveyard
        && selector.controller == vizier_content_magic::StaticControllerScope::Any
        && catalog
            .registries
            .card_types
            .id_for("Creature")
            .is_some_and(|creature| selector.permanent_types.as_slice() == [creature])
}

fn excludes_creature_type(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
) -> bool {
    catalog
        .registries
        .card_types
        .id_for("Creature")
        .is_some_and(|creature| selector.excluded_permanent_types.contains(&creature))
}

fn substituted_condition<'a>(
    catalog: &DefinitionCatalog,
    condition: Option<&'a vizier_content_magic::PermanentSetCondition>,
    text_substitutions: &[crate::state::TextWordSubstitution],
) -> Result<Option<condition_text::StaticCondition<'a>>, CharacteristicError> {
    condition
        .map(|condition| {
            substitute_permanent_condition(catalog, condition, text_substitutions)
                .map(condition_text::StaticCondition::from)
        })
        .transpose()
}

/// Whether `object` holds a protection grant outside its derived ability list
/// (a direct static contribution, a borrowed keyword, or a captured color
/// protection effect that survived layer 6). Called only when a `NoAbilities`
/// selector already matched.
fn has_direct_protection(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    current: &CurrentCharacteristics,
    game: crate::state::GameInstanceId,
    contributions: &[MatchingStaticContribution<'_>],
) -> Result<bool, CharacteristicError> {
    let mut query = super::CharacteristicQuery::reference(state, catalog, rules);
    let removal = super::ability_grant::last_removal(&mut query, object, current, contributions)?;
    for contribution in contributions {
        if contribution.source != object
            && removal.is_some_and(|removal| contribution.timestamp < removal)
        {
            continue;
        }
        if matches!(
            contribution.operation,
            StaticOperation::ProtectionFromColor { .. }
                | StaticOperation::ProtectionFromChosenColor { .. }
                | StaticOperation::ProtectionFromMulticolored { .. }
                | StaticOperation::ProtectionFromObjects { .. }
                | StaticOperation::ProtectionFromSharedColors { .. }
        ) && contribution.condition_holds(&mut query)?
        {
            return Ok(true);
        }
    }
    if !super::static_borrowed_keywords::protections(&mut query, object, current, contributions)?
        .is_empty()
    {
        return Ok(true);
    }
    for (_, effect) in state.effects().iter() {
        let crate::state::EffectKind::Query(effect_query) = &effect.kind else {
            continue;
        };
        if effect_query.kind != crate::state::RuleQueryKind::Permission
            || effect_query.query != crate::state::CAPTURED_COLOR_PROTECTION
            || effect.game != game
            || !super::duration_active(state, &effect.duration)
            || removal.is_some_and(|removed| removed >= effect.created_at)
        {
            continue;
        }
        if let [
            crate::state::TypedValue::Object(crate::state::ObjectReference::Live(target)),
            crate::state::TypedValue::Integer(mask),
        ] = effect.captured.as_slice()
            && *target == object
            && mask.get() != 0
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether the zones of the source and the target admit these operations. A
/// source that is not in play, or a target that is not a permanent, takes only
/// the grants that name it.
fn zone_admits_operations(
    catalog: &DefinitionCatalog,
    ability: &vizier_content_magic::AbilityDefinition,
    operations: &[StaticOperation],
    (supplies_others, on_permanent): (bool, bool),
    (self_grant, spell_grant, graveyard_grant): (bool, bool, bool),
    zones: bool,
) -> bool {
    let grants_self = self_grant
        && operations
            .iter()
            .all(|operation| matches!(operation, StaticOperation::GrantAbility { .. }));
    // A spell takes an ability or a keyword, such as lifelink or deathtouch
    // for the damage that it deals (CR 613.1f). A printed keyword grant is a
    // change of zero power and toughness that carries the keyword.
    let grants_spell = spell_grant
        && operations.iter().all(|operation| {
            matches!(
                operation,
                StaticOperation::GrantAbility { .. }
                    | StaticOperation::GrantKeyword { .. }
                    | StaticOperation::GrantSelectedKeyword(_)
                    | StaticOperation::ModifyPowerToughness {
                        power: 0,
                        toughness: 0,
                        keyword: Some(_),
                    }
            )
        });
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
    let supplied = supplies_others || grants_self || (self_grant && zones);
    let recipient = on_permanent
        || zones
        || grants_self
        || grants_spell
        || grants_graveyard
        || operations == [StaticOperation::AddSourceChosenColor];
    supplied && recipient
}

/// The keyword that an operation on one selected keyword names, after text
/// changes.
fn selected_keyword(
    catalog: &DefinitionCatalog,
    operation: &StaticOperation,
    text_substitutions: &[crate::state::TextWordSubstitution],
) -> Option<vizier_content_magic::KeywordAbilityId> {
    match operation {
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
                super::substitute_landwalk_keyword(catalog, keyword, text_substitutions)
            }),
        _ => None,
    }
}

/// Whether the selector compares its object with the objects that are
/// present.
fn reads_present_objects(selector: &vizier_content_magic::StaticSelectorDefinition) -> bool {
    let mut reads = false;
    if let Some(definition) = selector.predicate.as_deref() {
        definition.predicate.visit(&mut |atom| {
            reads |= matches!(
                atom,
                vizier_rules::ObjectPredicate::SharesWithPresent { .. }
                    | vizier_rules::ObjectPredicate::ExtremeAmongPresent { .. }
            );
        });
    }
    reads
}

fn contribution_matches(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    (object, current): (ObjectId, &CurrentCharacteristics),
    (source, controller): (ObjectId, vizier_core::PlayerId),
    selector: &StaticSelectorDefinition,
    program: vizier_content_magic::ProgramId,
) -> Result<bool, CharacteristicError> {
    use vizier_content_magic::StaticObjectRelation;

    let matches = |selector| {
        static_selector_matches(
            state,
            catalog,
            rules,
            (object, current),
            (source, controller),
            selector,
        )
    };
    if matches(selector)? {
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
    matches(&selector)
}
