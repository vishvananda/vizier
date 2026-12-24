//! The active game's stored relations, such as attachments, with their
//! source, creation time and duration. Rows already show each relation's
//! kind and endpoints; a root needs the whole record to rebuild it.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::Closure;
use crate::game::analysis::semantic_history::History;
use crate::state::{RelationEndpoint, RelationKind};
use crate::{
    SemanticCostSource, SemanticDuration, SemanticObjectReference, SemanticTimestamp,
    SimulationError,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticRelation {
    pub kind: RelationKind,
    pub from: RelationEndpoint<SemanticObjectReference>,
    pub to: RelationEndpoint<SemanticObjectReference>,
    pub source: SemanticCostSource,
    pub created_at: SemanticTimestamp,
    pub duration: SemanticDuration,
}

/// Every stored relation of the active game in semantic endpoint order. An endpoint
/// the recipient cannot bind rejects the graph.
pub(super) fn export(
    closure: &mut Closure<'_>,
    history: &mut History,
) -> Result<Vec<SemanticRelation>, SimulationError> {
    let engine = closure.engine;
    let game = engine.state.active_game_id();
    let relations = engine
        .state
        .relations()
        .iter()
        .filter(|(_, relation)| relation.game == game)
        .map(|(_, relation)| relation.clone())
        .collect::<Vec<_>>();
    if relations.len() > 1024 {
        return Err(SimulationError::WorkBudget);
    }
    let mut endpoints = relations
        .iter()
        .map(|relation| {
            let mut endpoint = |value: &RelationEndpoint| match value {
                RelationEndpoint::Object(object) => Ok(RelationEndpoint::Object(
                    closure.reference(&crate::state::ObjectReference::Live(*object))?,
                )),
                RelationEndpoint::Player(player) => Ok(RelationEndpoint::Player(*player)),
                RelationEndpoint::Component(_)
                | RelationEndpoint::Team(_)
                | RelationEndpoint::Region(_)
                | RelationEndpoint::Effect(_) => Err(SimulationError::IncompleteKnowledge),
            };
            Ok((endpoint(&relation.from)?, endpoint(&relation.to)?, relation))
        })
        .collect::<Result<Vec<_>, SimulationError>>()?;
    // The history numbers a time when it first sees it. A rebuilt game stores
    // its relations in another order, so read their times in endpoint order.
    endpoints.sort_by_key(|(from, to, relation)| {
        (
            super::super::semantic_relations::kind_order(relation.kind),
            *from,
            *to,
        )
    });
    endpoints
        .into_iter()
        .map(|(from, to, relation)| {
            let source = closure.cost_source(&relation.source)?;
            let created_at = history.timestamp(relation.created_at)?;
            let duration = super::super::semantic_designations::duration(
                engine,
                &relation.duration,
                history,
                |reference| closure.reference(reference),
            )?;
            Ok(SemanticRelation {
                kind: relation.kind,
                from,
                to,
                source,
                created_at,
                duration,
            })
        })
        .collect()
}
