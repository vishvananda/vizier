//! Bind a blind current-top source to an explicitly sampled library card.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    AnalysisHandle, SemanticReferenceGraph, SemanticRootHypothesis, SimulationError, cost_root,
};
use crate::{MagicEngine, ViewerProjection, VisibleActionKind};
use std::collections::BTreeMap;
use vizier_core::ObjectId;

pub(super) fn bind(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
    completion: cost_root::RootCompletion<'_>,
    bindings: &mut BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    graph.validate_library_cast_sources()?;
    match completion {
        cost_root::RootCompletion::Cost(_) => return Ok(()),
        cost_root::RootCompletion::Complete => {}
    }
    for row in &graph.library_cast_sources {
        let object = completion.library_object(engine, hypothesis, row.owner, 0)?;
        if bindings.insert(row.handle, object).is_some() {
            return Err(SimulationError::InvalidObservation);
        }
    }
    Ok(())
}

pub(super) fn validate(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    completion: cost_root::RootCompletion<'_>,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    graph.validate_library_permissions(engine.card_pack())?;
    if super::super::library_cast_sources::look_owners(engine, graph.viewer)
        != graph.library_top_look
    {
        return Err(SimulationError::InvalidObservation);
    }
    match completion {
        cost_root::RootCompletion::Cost(_) => return Ok(()),
        cost_root::RootCompletion::Complete => {}
    }
    if graph.library_cast_sources.is_empty() {
        return Ok(());
    }
    let mut projection = ViewerProjection::for_search(graph.viewer, 1);
    let view = engine.project_with(&mut projection);
    for row in &graph.library_cast_sources {
        let object = *bindings
            .get(&row.handle)
            .ok_or(SimulationError::InvalidObservation)?;
        let offered = |kind| {
            view.actions.iter().any(|offer| {
                offer.kind == kind
                    && offer.source.and_then(|source| projection.resolve(source)) == Some(object)
            })
        };
        if row.front != offered(VisibleActionKind::CastSpell)
            || row.back != offered(VisibleActionKind::PlayBackFace)
            || (row.front
                && !crate::game::library_top_permission::can_cast(engine, row.owner, object, false))
            || (row.back
                && !crate::game::library_top_permission::can_cast(engine, row.owner, object, true))
        {
            return Err(SimulationError::InvalidObservation);
        }
    }
    Ok(())
}
