//! Rule 717.1: the lit numbers of an Attraction card in a public place are
//! public. They belong to the physical card, so a recipient root needs them to
//! visit on the same roll. A card that is hidden or face down shows nothing.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::simulation_actions::Context;
use super::{AnalysisHandle, SemanticReferenceGraph, SimulationError};
use crate::MagicEngine;
use crate::game::semantic_setup::SemanticSetup;
use crate::state::{ATTRACTION_LIGHTS, TypedValue, VisibilityPolicy};
use std::collections::BTreeMap;
use vizier_core::ObjectId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticAttractionLights {
    pub object: AnalysisHandle,
    pub component_index: u32,
    /// Bits one to six.
    pub lights: u8,
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Vec<SemanticAttractionLights>, SimulationError> {
    let mut result = Vec::new();
    for (id, object) in engine.state.objects().iter() {
        if object.game != engine.state.active_game_id() {
            continue;
        }
        let public = engine
            .state
            .instances
            .get(object.game)
            .and_then(|instance| instance.regions.get(object.location.region))
            .is_some_and(|region| region.visibility == VisibilityPolicy::Public);
        let Some(card) = object
            .representation
            .card_like()
            .filter(|card| public && card.face.face_down.is_none())
        else {
            continue;
        };
        let Ok(handle) = context.bound_object(id) else {
            continue;
        };
        for (index, &component) in card.components().iter().enumerate() {
            let component = engine
                .state
                .components
                .get(component)
                .ok_or(SimulationError::InvalidObservation)?;
            for record in &component.designations {
                if record.kind != ATTRACTION_LIGHTS {
                    continue;
                }
                let TypedValue::Integer(bits) = &record.value else {
                    return Err(SimulationError::InvalidObservation);
                };
                result.push(SemanticAttractionLights {
                    object: handle,
                    component_index: u32::try_from(index)
                        .map_err(|_| SimulationError::WorkBudget)?,
                    lights: u8::try_from(bits.get())
                        .map_err(|_| SimulationError::InvalidObservation)?,
                });
            }
        }
    }
    result.sort_unstable_by_key(|row| (row.object, row.component_index));
    validate(&result)?;
    Ok(result)
}

pub(super) fn validate(rows: &[SemanticAttractionLights]) -> Result<(), SimulationError> {
    if rows.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(SimulationError::WorkBudget);
    }
    if rows.windows(2).any(|pair| {
        (pair[0].object, pair[0].component_index) >= (pair[1].object, pair[1].component_index)
    }) || rows.iter().any(|row| {
        row.object.0 == 0
            || row.component_index as usize >= crate::MAX_ENUMERATED_OBJECT_CANDIDATES
            // Only the numbers one to six can be lit.
            || row.lights == 0
            || row.lights & !0b111_1110 != 0
    }) {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(())
}

pub(super) fn restore(
    setup: &mut SemanticSetup,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    validate(&graph.attraction_lights)?;
    for row in &graph.attraction_lights {
        let object = *bindings
            .get(&row.object)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        setup
            .restore_attraction_lights(object, row)
            .map_err(|_| SimulationError::InvalidObservation)?;
    }
    Ok(())
}
