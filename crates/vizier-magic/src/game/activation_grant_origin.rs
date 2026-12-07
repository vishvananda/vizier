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
        let count = if needs_origin(engine, ability) {
            origins(engine, source, *id)?.len()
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

pub(super) fn origin(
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
