//! Public zones other than the battlefield and stack, with every card in the
//! zone's order and the same object rows as the battlefield. Face-down cards
//! use recipient-opaque rows unless this recipient sees their definition.
//! Unsupported hidden objects or container content still reject the graph.
use std::collections::BTreeMap;

use super::{Closure, Namespaces, RecipientRowVisibility, SemanticObjectState};
use crate::state::{
    ObjectLocation, ObjectReference, ObjectRole, Representation, VisibilityPolicy, ZoneKind,
};
use crate::{AnalysisHandle, SemanticLocation, SimulationError, ViewerProjection};
use vizier_core::PlayerId;

/// One public zone. Ordered zones list their top card last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticZoneState {
    pub location: SemanticLocation,
    pub cards: Vec<SemanticObjectState<AnalysisHandle>>,
    /// Public command-zone emblems and their verified ability templates.
    pub emblems: Vec<SemanticOpeningEmblem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticOpeningEmblem {
    pub handle: AnalysisHandle,
    pub owner: PlayerId,
    pub definition: vizier_content_magic::CardDefId,
    /// The layer time of the emblem's static abilities (rule 613.7).
    pub created_at: crate::SemanticTimestamp,
}

pub(super) fn export(
    closure: &mut Closure<'_>,
    namespaces: &mut Namespaces,
) -> Result<Vec<SemanticZoneState>, SimulationError> {
    let engine = closure.engine;
    let game = engine.rules_query().active_game();
    let mut zones = Vec::new();
    let mut cards = 0_usize;
    let mut visible_definitions = BTreeMap::new();
    for zone in &closure.context.view.zones {
        for card in &zone.cards {
            let handle = closure.context.handle(card.handle)?;
            if visible_definitions
                .insert(handle, card.definition)
                .is_some()
            {
                return Err(SimulationError::InvalidObservation);
            }
        }
    }
    for (id, region) in game.regions.iter() {
        // A planar deck is hidden, but its cards that the viewer saw are rows.
        let deck = region.kind == ZoneKind::Command
            && region.visibility != VisibilityPolicy::Public
            && region.loose_objects.iter().any(|object| {
                closure
                    .context
                    .bound_object(*object)
                    .is_ok_and(|handle| visible_definitions.contains_key(&handle))
            });
        if matches!(region.kind, ZoneKind::Battlefield | ZoneKind::Stack)
            || (region.visibility != VisibilityPolicy::Public && !deck)
        {
            continue;
        }
        if region
            .containers
            .iter()
            .any(|(_, container)| !container.objects.is_empty())
        {
            return Err(SimulationError::IncompleteKnowledge);
        }
        cards = cards.saturating_add(region.loose_objects.len());
        if cards > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
            return Err(SimulationError::WorkBudget);
        }
        let location = namespaces.locations.bind(
            engine,
            &ObjectLocation {
                region: id,
                container: None,
            },
        )?;
        let mut emblems = Vec::new();
        let mut objects = Vec::new();
        let query = engine.rules_query();
        for object in &region.loose_objects {
            let state = query
                .object(*object)
                .ok_or(SimulationError::IncompleteKnowledge)?;
            if let Representation::Emblem {
                definition,
                owner,
                source,
            } = &state.representation
            {
                if region.kind != ZoneKind::Command
                    || source.is_some()
                    || state.role != (ObjectRole::Emblem { controller: *owner })
                {
                    return Err(SimulationError::IncompleteKnowledge);
                }
                crate::state::emblem::ability_face(engine.pack.catalog(), *definition)
                    .ok_or(SimulationError::IncompleteKnowledge)?;
                emblems.push(SemanticOpeningEmblem {
                    handle: closure.context.bound_object(*object)?,
                    owner: *owner,
                    definition: *definition,
                    created_at: namespaces.history.timestamp(state.created_at)?,
                });
            } else if !deck
                || closure
                    .context
                    .bound_object(*object)
                    .is_ok_and(|handle| visible_definitions.contains_key(&handle))
            {
                objects.push(object);
            }
        }
        let rows = objects
            .into_iter()
            .map(|object| {
                let handle = closure.context.bound_object(*object)?;
                let reference = ObjectReference::Live(*object);
                let query = engine.rules_query();
                let state = query
                    .object(*object)
                    .ok_or(SimulationError::IncompleteKnowledge)?;
                let visible_definition = visible_definitions.get(&handle).copied();
                let definition_visible = match visible_definition {
                    Some(definition) if Some(definition) == engine.card_definition(*object) => true,
                    Some(_) => return Err(SimulationError::InvalidObservation),
                    None => false,
                };
                let characteristics = if state
                    .representation
                    .card_like()
                    .is_some_and(|card| card.face.face_down.is_some())
                {
                    query
                        .current_characteristics(*object)
                        .map_err(|_| SimulationError::IncompleteKnowledge)?
                } else {
                    let mut projection = ViewerProjection::new(closure.context.view.viewer, 1);
                    engine
                        .stack_ability_source(
                            closure.context.view.viewer,
                            &reference,
                            &mut projection,
                        )
                        .ok_or(SimulationError::IncompleteKnowledge)?
                        .characteristics
                        .into_owned()
                };
                let owner = engine
                    .rules_query()
                    .reference_owner(&reference)
                    .ok_or(SimulationError::IncompleteKnowledge)?;
                let relations = super::super::semantic_relations::live(engine, *object)?;
                closure.object_state(
                    state,
                    &characteristics,
                    RecipientRowVisibility {
                        owner,
                        definition_visible,
                    },
                    (
                        handle,
                        super::super::SemanticIncarnation::Present(handle),
                        crate::SemanticObjectReference::Present(handle),
                    ),
                    &relations,
                    namespaces,
                )
            })
            .collect::<Result<_, _>>()?;
        zones.push(SemanticZoneState {
            location,
            cards: rows,
            emblems,
        });
    }
    Ok(zones)
}
