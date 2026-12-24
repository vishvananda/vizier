//! Preserve the granting incarnation separately from the activated creature.
use std::borrow::Cow;

use super::{AbilityActivation, MagicEngine};
use crate::state::ObjectReference;
use vizier_content_magic::{AbilityDefId, AbilityDefinition};
use vizier_core::ObjectId;

pub(in crate::game) fn needs_origin(engine: &MagicEngine, ability: &AbilityDefinition) -> bool {
    if token_text_uses_grant(engine.pack.catalog(), ability) {
        return true;
    }
    ability
        .programs
        .resolution
        .and_then(|id| engine.pack.catalog().program(id))
        .is_some_and(|program| {
            vizier_content_magic::granting_object_counter::parameter(program).is_some()
                || vizier_content_magic::granting_object_controller::parameter(program).is_some()
        })
}

/// An ordinary token instruction uses the text of the object that grants it.
pub(in crate::game) fn token_text_uses_grant(
    catalog: &vizier_content_magic::DefinitionCatalog,
    ability: &AbilityDefinition,
) -> bool {
    !ability.token_definitions.is_empty()
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                super::super::program_action::proposes(
                    &program.operations,
                    vizier_rules::ProposalKind::CreateToken,
                )
            })
        && catalog
            .intrinsic_abilities(ability.owner)
            .is_some_and(|intrinsic| {
                !intrinsic.contains(&ability.id)
                    && intrinsic
                        .iter()
                        .filter_map(|id| catalog.ability(*id))
                        .any(|grant| {
                            grant.static_contributions.iter().any(|contribution| {
                                catalog
                                    .program(contribution.program)
                                    .is_some_and(|program| {
                                        matches!(vizier_content_magic::decode_static_operation(program),
                                Ok(vizier_content_magic::StaticOperation::GrantAbility {
                                    ordinal, independent: false, ..
                                }) if ordinal == ability.ordinal)
                                    })
                            })
                        })
            })
}

pub(super) fn expanded<'a>(
    engine: &MagicEngine,
    source: ObjectId,
    ids: &'a [AbilityDefId],
) -> Option<Cow<'a, [AbilityDefId]>> {
    let mut result = None;
    for (position, id) in ids.iter().enumerate() {
        let ability = engine.pack.catalog().ability(*id)?;
        let count = if needs_origin(engine, ability)
            || crate::game::additional_cost::granted::names_grantor(&ability.additional_costs)
        {
            origins(engine, source, *id)?.len()
        } else if limited_grant(ability)
            && !ids[..position].contains(id)
            && !ids[position + 1..].contains(id)
        {
            engine
                .rules_query()
                .granted_ability_instances(source, *id)
                .ok()?
                .len()
                .max(1)
        } else {
            1
        };
        if count > 1 && result.is_none() {
            result = Some(ids[..position].to_vec());
        }
        if let Some(result) = &mut result {
            result.extend(std::iter::repeat_n(*id, count.max(1)));
        }
    }
    Some(result.map_or(Cow::Borrowed(ids), Cow::Owned))
}

pub(in crate::game) fn origin(
    engine: &MagicEngine,
    activation: AbilityActivation,
    ability: &AbilityDefinition,
) -> Option<ObjectReference> {
    let origins = origins(engine, activation.source, ability.id)?;
    if origins.is_empty() {
        let intrinsic = super::super::effective_ability_identity::intrinsic_ability_ids(
            engine.pack.catalog(),
            &engine
                .state
                .active_object(activation.source)?
                .representation,
        )?;
        return intrinsic
            .contains(&ability.id)
            .then_some(ObjectReference::Live(activation.source));
    }
    let position = engine
        .effective_activated_abilities(activation.source)?
        .iter()
        .filter(|(_, candidate)| candidate.id == ability.id)
        .position(|(ordinal, _)| *ordinal == activation.ability_ordinal)?;
    origins.get(position).copied().map(ObjectReference::Live)
}

fn origins(engine: &MagicEngine, source: ObjectId, ability: AbilityDefId) -> Option<Vec<ObjectId>> {
    crate::state::characteristics::static_grant_sources(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        source,
        ability,
    )
    .ok()
}

fn limited_grant(ability: &AbilityDefinition) -> bool {
    ability.activation.as_ref().is_some_and(|activation| {
        activation.tracking == vizier_content_magic::ActivationTracking::OncePerObject
    })
}

/// Each resolving spell grants a separate instance (113.2c, 602.5).
/// The spell incarnation is already preserved on its continuous effect.
/// Use the same public reference for the marker on the recipient, so a
/// later grant cannot inherit a use from an earlier spell.
pub(in crate::game) fn tracking(
    engine: &MagicEngine,
    activation: AbilityActivation,
    ability: &AbilityDefinition,
) -> Option<(ObjectReference, Option<crate::state::Duration>)> {
    if limited_grant(ability) {
        let query = engine.rules_query();
        let grants = query
            .granted_ability_instances(activation.source, ability.id)
            .ok()?;
        if !grants.is_empty() {
            let effective = engine.effective_activated_abilities(activation.source)?;
            let mut instances = effective
                .iter()
                .filter(|(_, candidate)| candidate.id == ability.id);
            if instances.clone().count() != grants.len() {
                return None;
            }
            let slot = instances.position(|(ordinal, _)| *ordinal == activation.ability_ordinal)?;
            let effect = query.effect(*grants.get(slot)?)?;
            if let crate::state::RulesSource::Object(origin) = &effect.source
                && matches!(effect.duration, crate::state::Duration::UntilEndOfTurn(_))
            {
                return Some((origin.clone(), Some(effect.duration.clone())));
            }
        }
    }
    graveyard(engine, activation, ability).map(|origin| (origin, None))
}

/// A tracked activated ability copied from one particular graveyard object.
/// Scope identity to a single unambiguous kind of material grant.
pub(in crate::game) fn graveyard(
    engine: &MagicEngine,
    activation: AbilityActivation,
    ability: &AbilityDefinition,
) -> Option<ObjectReference> {
    // Limits need the granting occurrence. A resolution-time count is a
    // separate query and still reads the ordinary activation history.
    if ability.activation.as_ref()?.tracking
        == vizier_content_magic::ActivationTracking::ThisAbilityThisTurn
    {
        return None;
    }
    let object = engine.state.active_object(activation.source)?;
    let current = engine
        .current_characteristics_shared(activation.source)
        .ok()?;
    let catalog = engine.pack.catalog();
    let material = crate::state::characteristics::graveyard_materials(
        &engine.state,
        catalog,
        &engine.characteristic_rules,
        object.id,
        &current,
        ability.id,
    )
    .ok()?;
    if material.is_empty() {
        return None;
    }
    // Older positions can carry an unscoped use without a recoverable
    // granting incarnation. Continue their existing count for that duration.
    let lifetime = ability
        .activation
        .as_ref()?
        .tracking
        .tracks_object_lifetime();
    if engine.rules_query().tracked_activation_count(
        &ObjectReference::Live(object.id),
        ability.id,
        lifetime,
    ) != 0
    {
        return None;
    }
    // The characteristic list stores a multiset ordered by definition. When
    // other effects add the same definition, their grant identities need a
    // richer provenance mapping than the material-only list supplies.
    if current
        .abilities
        .iter()
        .filter(|&&id| id == ability.id)
        .count()
        != material.len()
    {
        return None;
    }
    let intrinsic = super::super::effective_ability_identity::intrinsic_ability_ids(
        catalog,
        &object.representation,
    )?;
    let position = super::super::effective_ability_identity::with_effective_ordinals(
        catalog,
        &current.abilities,
        &intrinsic,
    )?
    .filter(|(_, candidate)| candidate.id == ability.id)
    .position(|(ordinal, _)| ordinal == activation.ability_ordinal)?;
    material.get(position).copied().map(ObjectReference::Live)
}
