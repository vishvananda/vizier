//! Source-blind renderer inputs for visible live objects. Constructed once at
//! the player-view boundary; search/evaluation projections never call this.
use std::collections::BTreeMap;

use crate::state::{CurrentCharacteristics, ObjectRole, ObjectState};
use crate::{MagicEngine, MagicView, ViewerProjection};
use vizier_content_magic::{AbilityDefId, RulesTextBlockSource};

use super::{VisibleAbilityText, VisibleKeywordText, VisibleTextRecipe, needs_stack_text_recipe};

pub(in crate::game) fn recipes(
    engine: &MagicEngine,
    projection: &ViewerProjection,
    view: &MagicView,
) -> Result<BTreeMap<u64, VisibleTextRecipe>, u64> {
    let mut recipes = BTreeMap::new();
    for visible in &view.battlefield {
        if visible.face_down {
            continue;
        }
        let object = projection.resolve(visible.handle).ok_or(visible.handle)?;
        let state = engine.rules_query().object(object).ok_or(visible.handle)?;
        let current = engine
            .current_characteristics_shared(object)
            .map_err(|_| visible.handle)?;
        let recipe = recipe(engine, state, &current, None).ok_or(visible.handle)?;
        recipes.insert(visible.handle, recipe);
    }
    for visible in &view.stack {
        if visible.face_down {
            continue;
        }
        let Some(object) = projection.resolve(visible.handle) else {
            if needs_stack_text_recipe(visible) {
                return Err(visible.handle);
            }
            continue;
        };
        let Some(state) = engine.rules_query().object(object) else {
            if needs_stack_text_recipe(visible) {
                return Err(visible.handle);
            }
            continue;
        };
        let resolved = match &state.role {
            ObjectRole::Spell(_) => engine
                .current_characteristics_shared(object)
                .ok()
                .and_then(|current| recipe(engine, state, &current, None)),
            ObjectRole::StackAbility(ability) => {
                let mut lookup = projection.clone();
                engine
                    .stack_ability_source(view.viewer, &ability.source, &mut lookup)
                    .and_then(|source| {
                        recipe(
                            engine,
                            source.state,
                            &source.characteristics,
                            Some(ability.definition),
                        )
                    })
                    .or_else(|| {
                        emblem_recipe(engine, view.viewer, &ability.source, ability.definition)
                    })
            }
            ObjectRole::InherentAbility(_)
            | ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::Emblem { .. } => None,
        };
        if let Some(recipe) = resolved {
            recipes.insert(visible.handle, recipe);
        } else if needs_stack_text_recipe(visible) {
            return Err(visible.handle);
        }
    }
    Ok(recipes)
}

pub(in crate::game) fn trigger_recipes(
    engine: &MagicEngine,
    projection: &ViewerProjection,
    view: &MagicView,
) -> Result<BTreeMap<u32, VisibleTextRecipe>, u32> {
    let Some(order) = &view.trigger_order else {
        return Ok(BTreeMap::new());
    };
    let query = engine.rules_query();
    let triggers = &query.active_flow().pending_triggers;
    if triggers.len() < order.candidates.len() {
        return Err(0);
    }
    let mut recipes = BTreeMap::new();
    let mut lookup = projection.clone();
    for (trigger, candidate) in triggers.iter().zip(&order.candidates) {
        let crate::state::PendingTriggerOrigin::Card {
            ability, source, ..
        } = &trigger.origin
        else {
            if candidate.ability.is_some() || candidate.source.is_some() {
                return Err(candidate.id);
            }
            continue;
        };
        if Some(*ability) != candidate.ability {
            return Err(candidate.id);
        }
        let recipe = engine
            .stack_ability_source(view.viewer, source, &mut lookup)
            .and_then(|source| {
                recipe(
                    engine,
                    source.state,
                    &source.characteristics,
                    Some(*ability),
                )
            })
            .or_else(|| emblem_recipe(engine, view.viewer, source, *ability))
            .ok_or(candidate.id)?;
        recipes.insert(candidate.id, recipe);
    }
    Ok(recipes)
}

pub(super) fn emblem_recipe(
    engine: &MagicEngine,
    viewer: vizier_core::PlayerId,
    source: &crate::state::ObjectReference,
    ability: AbilityDefId,
) -> Option<VisibleTextRecipe> {
    let (_, template) = engine.public_emblem_source(viewer, source)?;
    let face = engine.card_pack().default_face(template)?;
    // A delayed ability of the emblem belongs to the face without being one
    // of its printed abilities (rule 603.7).
    engine
        .card_pack()
        .catalog()
        .ability(ability)
        .is_some_and(|definition| {
            definition.owner == vizier_content_magic::AbilityOwner::Face(face.id)
        })
        .then(|| VisibleTextRecipe {
            face: face.id,
            effective_name: face.name,
            abilities: vec![VisibleAbilityText {
                ability,
                provenance: crate::VisibleRulesTextProvenance::Printed,
            }],
            keywords: Vec::new(),
            substitutions: Vec::new(),
        })
}

fn recipe(
    engine: &MagicEngine,
    state: &ObjectState,
    current: &CurrentCharacteristics,
    stack_ability: Option<AbilityDefId>,
) -> Option<VisibleTextRecipe> {
    let card = state.representation.card_like()?;
    if card.face.face_down.is_some() {
        return None;
    }
    let abilities =
        stack_ability.map_or_else(|| current.abilities.clone(), |ability| [ability].into());
    let keywords = if stack_ability.is_some() {
        vizier_content_magic::TypeList::default()
    } else {
        current.keywords.clone()
    };
    let catalog = engine.card_pack().catalog();
    Some(VisibleTextRecipe {
        face: card.face.face,
        effective_name: current.name,
        abilities: abilities
            .into_iter()
            .map(|ability| VisibleAbilityText {
                ability,
                provenance: crate::game::projection::rules_text_provenance(
                    catalog,
                    state,
                    &RulesTextBlockSource::Ability(ability),
                ),
            })
            .collect(),
        keywords: keywords
            .into_iter()
            .map(|keyword| VisibleKeywordText {
                keyword,
                provenance: crate::game::projection::rules_text_provenance(
                    catalog,
                    state,
                    &RulesTextBlockSource::IntrinsicKeywords(vec![keyword]),
                ),
            })
            .collect(),
        substitutions: current
            .text_substitutions
            .iter()
            .copied()
            .map(crate::game::projection::project_substitution)
            .collect(),
    })
}
