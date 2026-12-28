//! Offline physical successor witnesses for independent recipient root audits.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::super::simulation_actions::Context;
use crate::state::{CardComponentId, CardLikeRepresentation, MagicState, ObjectState};
use crate::{MagicEngine, SimulationError, ViewerProjection};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::ObjectId;
#[path = "semantic_audit_opaque.rs"]
mod opaque;

fn cards(object: &ObjectState) -> &[CardComponentId] {
    object
        .representation
        .card_like()
        .map_or(&[], CardLikeRepresentation::components)
}

/// The present object that continues a departed one. The two cards of a
/// melded permanent that left share its lineage (rule 712.21), so the
/// physical card tells them apart.
fn present<'a>(
    state: &'a MagicState,
    departed: &ObjectState,
) -> Option<(ObjectId, &'a ObjectState)> {
    let mut first = None;
    for (id, object) in state.objects().iter() {
        if object.provenance.lineage != departed.provenance.lineage {
            continue;
        }
        if cards(object)
            .iter()
            .any(|card| cards(departed).contains(card))
        {
            return Some((id, object));
        }
        first = first.or(Some((id, object)));
    }
    first
}

/// Exact physical successors are an offline audit witness, never recipient facts
/// or a sampled search hypothesis. Capture them through the canonical exporter.
pub(in crate::game::analysis) fn audit_successors(
    engine: &MagicEngine,
    projection: &ViewerProjection,
    view: &crate::PlayerView,
) -> Result<crate::SemanticRootHypothesis, SimulationError> {
    let context = Context::from_player_projection(engine, projection.clone(), view.view().clone())?;
    let super::reference_export::BoundExport {
        graph,
        snapshots: bindings,
        concealed_progress,
        ..
    } = super::reference_export::export_bound(engine, &context, None)?;
    if graph.snapshots != view.recipient().graph().snapshots {
        return Err(SimulationError::InvalidObservation);
    }
    let strict = super::source_successors::required(engine.card_pack().catalog(), &graph);
    let mut successors = crate::SemanticRootHypothesis {
        concealed_progress,
        ..crate::SemanticRootHypothesis::default()
    };
    let mut chronology = BTreeMap::<_, BTreeMap<_, _>>::new();
    let mut separated = BTreeSet::new();
    opaque::populate(engine, &context, &graph, &mut successors)?;
    for snapshot in &graph.snapshots {
        let incarnation = match snapshot.incarnation {
            crate::SemanticIncarnation::Present(_) => continue,
            crate::SemanticIncarnation::Departed(incarnation) => incarnation,
        };
        if snapshot.representation.leaves_no_card() {
            continue;
        }
        let id = bindings
            .iter()
            .find_map(|(id, handle)| (*handle == snapshot.handle).then_some(*id))
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let retained = engine
            .rules_query()
            .last_known(id)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let Some((current, object)) = present(engine.state(), &retained.object) else {
            let definition = snapshot
                .representation
                .card_definition()
                .ok_or(SimulationError::IncompleteKnowledge)?;
            successors
                .retired_successors
                .insert(snapshot.handle, definition);
            continue;
        };
        let departed_meld = snapshot.representation.known().is_some_and(|card| {
            matches!(
                card.substrate,
                crate::state::CardSubstrate::Components {
                    arrangement: crate::state::ComponentArrangement::Melded { .. },
                    ..
                }
            )
        });
        let absorbed = object.representation.card_like().is_some_and(|card| {
            if let crate::state::CardSubstrate::Components {
                arrangement: crate::state::ComponentArrangement::Melded { result },
                ..
            } = card.substrate
            {
                engine
                    .card_pack()
                    .catalog()
                    .meld_pair(result)
                    .is_some_and(|pair| {
                        snapshot
                            .representation
                            .card_definition()
                            .is_some_and(|part| pair.parts.contains(&part))
                    })
            } else {
                false
            }
        });
        if departed_meld || absorbed {
            let definition = snapshot
                .representation
                .card_definition()
                .ok_or(SimulationError::IncompleteKnowledge)?;
            successors
                .retired_successors
                .insert(snapshot.handle, definition);
            continue;
        }
        if chronology
            .entry(current)
            .or_default()
            .insert(retained.object.provenance.created_by, incarnation)
            .is_some_and(|previous| previous != incarnation)
        {
            return Err(SimulationError::InvalidObservation);
        }
        if object.provenance.prior_object != Some(retained.object.id) {
            separated.insert(snapshot.handle);
            if strict.contains(&snapshot.handle) {
                successors.indirect_successors.insert(snapshot.handle);
            }
        }
        if let Ok(handle) = context.bound_object(current) {
            let visible = graph.stack.iter().any(|row| row.object == handle)
                || graph
                    .battlefield
                    .iter()
                    .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
                    .any(|row| row.handle == handle)
                || graph.recipient_hand.iter().any(|row| row.handle == handle)
                || graph
                    .visible_other_hands
                    .iter()
                    .any(|row| row.handle == handle)
                || graph
                    .visible_library
                    .iter()
                    .chain(graph.revealed_draw.iter())
                    .chain(&graph.prior_revealed_draws)
                    .any(|row| row.handle == handle);
            if visible {
                successors.successors.insert(snapshot.handle, handle);
                continue;
            }
        }
        let region = engine
            .state()
            .active_instance()
            .regions
            .get(object.location.region)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        // A card in a deck of the command zone is face down again. No later
        // reference finds it, so the past card stands alone.
        if crate::state::variant_deck::is_variant_deck(region) {
            let definition = snapshot
                .representation
                .card_definition()
                .ok_or(SimulationError::IncompleteKnowledge)?;
            successors
                .retired_successors
                .insert(snapshot.handle, definition);
            continue;
        }
        let zone = region.kind;
        let cards = engine.objects_in(object.location);
        let position = cards
            .iter()
            .position(|id| *id == current)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let index = match zone {
            crate::state::ZoneKind::Hand => {
                crate::game::analysis::semantic_hidden_hand::cards(engine, snapshot.owner)
                    .position(|card| card == current)
                    .ok_or(SimulationError::IncompleteKnowledge)?
            }
            crate::state::ZoneKind::Library => cards.len() - position - 1,
            crate::state::ZoneKind::Graveyard
            | crate::state::ZoneKind::Battlefield
            | crate::state::ZoneKind::Stack
            | crate::state::ZoneKind::Exile
            | crate::state::ZoneKind::Command
            | crate::state::ZoneKind::Ante => return Err(SimulationError::IncompleteKnowledge),
        };
        successors.hidden_successors.insert(
            snapshot.handle,
            crate::SemanticHiddenCardSlot {
                owner: snapshot.owner,
                zone,
                index: u32::try_from(index).map_err(|_| SimulationError::WorkBudget)?,
            },
        );
    }
    successors.successor_chains = chronology
        .into_values()
        .filter(|incarnations| incarnations.len() > 1)
        .map(|incarnations| incarnations.into_values().collect())
        .collect();
    let chained = successors
        .successor_chains
        .iter()
        .flatten()
        .copied()
        .collect::<BTreeSet<_>>();
    successors
        .indirect_successors
        .extend(graph.snapshots.iter().filter_map(|snapshot| {
            let crate::SemanticIncarnation::Departed(incarnation) = snapshot.incarnation else {
                return None;
            };
            (chained.contains(&incarnation) && separated.contains(&snapshot.handle))
                .then_some(snapshot.handle)
        }));
    Ok(successors)
}
