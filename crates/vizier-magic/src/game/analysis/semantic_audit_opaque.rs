//! Physical identity guesses for opaque public rows in offline audits only.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::super::super::simulation_actions::Context;
use crate::{
    MagicEngine, SemanticReferenceGraph, SemanticRootHypothesis, SemanticRowRepresentation,
    SimulationError,
};

pub(super) fn populate(
    engine: &MagicEngine,
    context: &Context,
    graph: &SemanticReferenceGraph,
    hypothesis: &mut SemanticRootHypothesis,
) -> Result<(), SimulationError> {
    for row in graph
        .battlefield
        .iter()
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        .chain(graph.stack.iter().filter_map(|row| row.spell.as_ref()))
    {
        match &row.representation {
            SemanticRowRepresentation::Known(_) => continue,
            SemanticRowRepresentation::OpaqueFaceDown(_) => {}
        }
        let object = engine
            .state()
            .active_objects()
            .find_map(|(object, _)| {
                (context.bound_object(object) == Ok(row.handle)).then_some(object)
            })
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let definition = engine
            .card_definition(object)
            .ok_or(SimulationError::OpaqueCardIdentity)?;
        hypothesis.opaque_cards.insert(row.handle, definition);
    }
    Ok(())
}
