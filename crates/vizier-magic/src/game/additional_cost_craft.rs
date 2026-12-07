//! Craft pays materials from two domains with one choice and validation owner.
use super::{AdditionalCostPlan, MagicEngine};
use crate::game::in_flight::InFlightSubject;
use crate::state::{
    LastKnownId, ObjectReference, ObjectRole, RegionPlacement, StackChoices, ZoneChangeRequest,
    ZoneKind,
};
use vizier_content_magic::craft::{CraftMaterial, CraftRecipe};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn eligible(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    object: ObjectId,
) -> bool {
    if object == subject.object() || engine.selected_mana_activation_disposes(object) {
        return false;
    }
    let Some(state) = engine.state.objects().get(object) else {
        return false;
    };
    match &state.role {
        ObjectRole::Permanent(permanent) => {
            !permanent.phased_out
                && engine.controller(object) == Some(player)
                && state.location == engine.location(ZoneKind::Battlefield, None)
        }
        ObjectRole::ZoneCard => {
            state.location == engine.location(ZoneKind::Graveyard, Some(player))
                && state
                    .representation
                    .card_like()
                    .is_some_and(|card| card.card_definition().is_some())
        }
        _ => false,
    }
}

pub(super) fn satisfied(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    recipe: &CraftRecipe,
    choices: &StackChoices,
) -> bool {
    recipe.valid()
        && choices.ordered_objects.len() >= recipe.materials.len()
        && (recipe.repeat_last || choices.ordered_objects.len() == recipe.materials.len())
        && prefix_matches(engine, player, subject, recipe, &choices.ordered_objects)
}

fn prefix_matches(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    recipe: &CraftRecipe,
    objects: &[ObjectReference],
) -> bool {
    if !recipe.valid() || (!recipe.repeat_last && objects.len() > recipe.materials.len()) {
        return false;
    }
    let mut edges = Vec::new();
    for (index, reference) in objects.iter().enumerate() {
        let ObjectReference::Live(object) = reference else {
            return false;
        };
        if objects[..index].contains(reference) || !eligible(engine, player, subject, *object) {
            return false;
        }
        let Ok(current) = engine.rules_query().current_characteristics(*object) else {
            return false;
        };
        let matches = |material: &CraftMaterial| match material {
            CraftMaterial::Any => true,
            CraftMaterial::NonlandWithActivatedAbility => {
                let catalog = engine.pack.catalog();
                let land = catalog.registries.card_types.id_for("Land");
                !land.is_some_and(|id| current.type_line.card_types.contains(&id))
                    && current.abilities.iter().any(|id| {
                        catalog
                            .ability(*id)
                            .is_some_and(|ability| ability.activation.is_some())
                    })
            }
            CraftMaterial::PermanentType(kind) => engine
                .pack
                .catalog()
                .registries
                .card_types
                .id_for(kind.oracle_name())
                .is_some_and(|id| current.type_line.card_types.contains(&id)),
            CraftMaterial::Subtype(id) => current.type_line.subtypes.contains(id),
        };
        if recipe.repeat_last {
            if !matches(recipe.materials.last().expect("valid recipe")) {
                return false;
            }
        } else if recipe.distinct_creature_types {
            if !matches(&CraftMaterial::PermanentType(
                vizier_content_magic::PermanentType::Creature,
            )) {
                return false;
            }
            edges.push(
                current
                    .type_line
                    .subtypes
                    .iter()
                    .filter(|id| {
                        engine
                            .pack
                            .catalog()
                            .registries
                            .subtypes
                            .get(**id)
                            .is_some_and(|entry| {
                                vizier_content_magic::CREATURE_SUBTYPES
                                    .contains(entry.external_id.as_str())
                            })
                    })
                    .map(|id| id.index() as usize)
                    .collect(),
            );
        } else {
            edges.push(
                recipe
                    .materials
                    .iter()
                    .enumerate()
                    .filter_map(|(index, material)| matches(material).then_some(index))
                    .collect(),
            );
        }
    }
    if recipe.repeat_last {
        return true;
    }
    let capacity = if recipe.distinct_creature_types {
        engine.pack.catalog().registries.subtypes.entries().len()
    } else {
        recipe.materials.len()
    };
    injective_assignment(&edges, capacity)
}

/// A multitype material may fill any one slot, never two slots. Augmenting
/// paths avoid imposing a greedy choice or a material ordering on the player.
fn injective_assignment(edges: &[Vec<usize>], capacity: usize) -> bool {
    let mut owners = vec![None; capacity];
    for material in 0..edges.len() {
        if !augment(material, edges, &mut owners, &mut vec![false; capacity]) {
            return false;
        }
    }
    true
}

fn augment(
    material: usize,
    edges: &[Vec<usize>],
    owners: &mut [Option<usize>],
    seen: &mut [bool],
) -> bool {
    for &slot in &edges[material] {
        if seen[slot] {
            continue;
        }
        seen[slot] = true;
        if owners[slot].is_none_or(|previous| augment(previous, edges, owners, seen)) {
            owners[slot] = Some(material);
            return true;
        }
    }
    false
}

pub(super) fn pending(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    recipe: &CraftRecipe,
    choices: &StackChoices,
) -> Vec<ObjectId> {
    let mut objects = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    objects.extend(engine.objects_in(engine.location(ZoneKind::Graveyard, Some(player))));
    objects
        .into_iter()
        .filter(|object| {
            let mut prospective = choices.ordered_objects.clone();
            prospective.push(ObjectReference::Live(*object));
            prefix_matches(engine, player, subject, recipe, &prospective)
        })
        .collect()
}

pub(super) fn plan(
    engine: &MagicEngine,
    choices: &StackChoices,
    preceding_zone_changes: usize,
) -> Option<AdditionalCostPlan> {
    let mut locked_choices = choices.clone();
    let mut zone_change_batches = Vec::new();
    for (index, reference) in choices.ordered_objects.iter().enumerate() {
        let ObjectReference::Live(object) = reference else {
            return None;
        };
        zone_change_batches.push(vec![ZoneChangeRequest::move_to(
            *object,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Exile, None),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )]);
        let last_known = engine
            .state
            .last_known
            .len()
            .checked_add(preceding_zone_changes)?
            .checked_add(index)?;
        locked_choices.ordered_objects[index] =
            ObjectReference::LastKnown(LastKnownId::from_index(u32::try_from(last_known).ok()?));
    }
    Some(AdditionalCostPlan {
        mutations: Vec::new(),
        zone_change_batches,
        random_discards: Vec::new(),
        locked_choices,
    })
}

#[cfg(test)]
pub(in crate::game) mod tests {
    use super::*;
    pub(in crate::game) fn materials_fill_distinct_slots_without_greedy_assignment() {
        assert!(injective_assignment(&[vec![0, 1], vec![0]], 2));
        assert!(injective_assignment(&[vec![2, 0], vec![1], vec![2]], 3));
        assert!(!injective_assignment(&[vec![0], vec![0]], 2));
        assert!(!injective_assignment(&[vec![], vec![0]], 2));
        assert!(!injective_assignment(
            &[vec![0, 1], vec![0, 1], vec![0, 1]],
            3
        ));
    }
}

#[cfg(test)]
#[path = "additional_cost_craft_activated_tests.rs"]
pub(in crate::game) mod activated_tests;
