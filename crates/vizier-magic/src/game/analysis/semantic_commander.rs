//! Public physical-card designations use recipient handles and component positions.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::simulation_actions::Context;
use super::{AnalysisHandle, SemanticObjectState, SemanticReferenceGraph, SimulationError};
use crate::MagicEngine;
use crate::game::semantic_setup::SemanticSetup;
use crate::state::{GameInt, RegionScope, VisibilityPolicy, ZoneKind};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::{ObjectId, PlayerId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticCommanderComponent {
    pub object: AnalysisHandle,
    pub component_index: u32,
    pub player: PlayerId,
    pub command_casts: BTreeMap<PlayerId, u32>,
    pub combat_damage: BTreeMap<PlayerId, GameInt>,
}

impl SemanticReferenceGraph {
    pub(in crate::game) fn commander_cast_sources(
        &self,
    ) -> impl Iterator<Item = &SemanticObjectState<AnalysisHandle>> {
        self.zones
            .iter()
            .filter(|zone| {
                zone.location.container.is_none()
                    && self.locations.regions.iter().any(|region| {
                        region.handle == zone.location.region
                            && region.configuration.kind == ZoneKind::Command
                            && region.configuration.scope == RegionScope::Shared
                            && region.configuration.visibility == VisibilityPolicy::Public
                    })
            })
            .flat_map(|zone| &zone.cards)
            .filter(|card| {
                self.commanders
                    .iter()
                    .any(|row| row.object == card.handle && row.component_index == 0)
            })
    }
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<(Vec<SemanticCommanderComponent>, bool), SimulationError> {
    let mut result = Vec::new();
    let history = &engine.state.active_instance().commander_history;
    let mut unbound_history = history
        .command_casts
        .keys()
        .chain(history.combat_damage.keys())
        .map(|(component, _)| *component)
        .collect::<BTreeSet<_>>();
    for (id, object) in engine.state.objects().iter() {
        if object.game != engine.state.active_game_id() {
            continue;
        }
        let Ok(handle) = context.bound_object(id) else {
            continue;
        };
        let Some(card) = object.representation.card_like() else {
            continue;
        };
        for (index, &component_id) in card.components().iter().enumerate() {
            let component = engine
                .state
                .components
                .get(component_id)
                .ok_or(SimulationError::InvalidObservation)?;
            for record in &component.designations {
                if record.kind != crate::state::commander::COMMANDER_DESIGNATION {
                    continue;
                }
                let player = crate::state::commander::designating_player(record)
                    .ok_or(SimulationError::InvalidObservation)?;
                if engine.player(player).is_none() {
                    return Err(SimulationError::InvalidObservation);
                }
                unbound_history.remove(&component_id);
                result.push(SemanticCommanderComponent {
                    object: handle,
                    component_index: u32::try_from(index)
                        .map_err(|_| SimulationError::WorkBudget)?,
                    player,
                    command_casts: history
                        .command_casts
                        .iter()
                        .filter_map(|(&(id, caster), &count)| {
                            (id == component_id).then_some((caster, count))
                        })
                        .collect(),
                    combat_damage: history
                        .combat_damage
                        .iter()
                        .filter_map(|(&(id, damaged), &amount)| {
                            (id == component_id).then_some((damaged, amount))
                        })
                        .collect(),
                });
            }
        }
    }
    result.sort_unstable_by_key(|row| (row.object, row.component_index));
    validate(&result)?;
    Ok((result, !unbound_history.is_empty()))
}

pub(super) fn validate(rows: &[SemanticCommanderComponent]) -> Result<(), SimulationError> {
    if rows.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(SimulationError::WorkBudget);
    }
    if rows.windows(2).any(|pair| {
        (pair[0].object, pair[0].component_index) >= (pair[1].object, pair[1].component_index)
    }) || rows.iter().any(|row| {
        row.object.0 == 0
            || row.player.0 == 0
            || row.component_index as usize >= crate::MAX_ENUMERATED_OBJECT_CANDIDATES
            || row
                .command_casts
                .iter()
                .any(|(caster, count)| caster.0 == 0 || *count == 0)
            || row
                .combat_damage
                .iter()
                .any(|(damaged, amount)| damaged.0 == 0 || *amount <= GameInt::ZERO)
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
    validate(&graph.commanders)?;
    for row in &graph.commanders {
        let object = *bindings
            .get(&row.object)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        setup
            .restore_commander_component(object, row)
            .map_err(|_| SimulationError::InvalidObservation)?;
    }
    Ok(())
}
