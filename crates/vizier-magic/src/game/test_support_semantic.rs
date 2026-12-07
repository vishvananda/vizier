//! Exact hidden-zone witness for recipient-root game tests.

use crate::game::MagicEngine;
use crate::state::ZoneKind;
use crate::{PlayerView, SemanticReferenceGraph, SemanticRootHypothesis, ViewerProjection};

/// Bind each retained incarnation and opaque row to its actual physical card
/// for an offline proof against the permitted recipient graph.
pub(in crate::game) fn recipient_audit_truth(
    engine: &MagicEngine,
    projection: &ViewerProjection,
    view: &PlayerView,
) -> SemanticRootHypothesis {
    let graph = view.recipient().graph();
    let mut hypothesis = engine
        .recipient_audit_successors(projection, view)
        .expect("physical recipient audit witnesses");
    populate_hidden_zones(engine, graph, &mut hypothesis);
    hypothesis
}

/// Reconstruct the current physical hidden cards without sampling. The test
/// compares a fresh root with the live engine, so the hypothesis must contain
/// the live hidden assignment while using only the root constructor's inputs.
pub(in crate::game) fn recipient_truth(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
) -> SemanticRootHypothesis {
    let mut hypothesis = SemanticRootHypothesis::default();
    populate_hidden_zones(engine, graph, &mut hypothesis);
    let rows = graph
        .battlefield
        .iter()
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        .collect::<Vec<_>>();
    for snapshot in graph.snapshots.iter().filter(|row| {
        !row.representation.is_token()
            && !matches!(row.incarnation, crate::SemanticIncarnation::Present(_))
    }) {
        if let Some(row) = rows.iter().find(|row| {
            row.owner == snapshot.owner
                && row.representation.card_definition() == snapshot.representation.card_definition()
                && !hypothesis
                    .successors
                    .values()
                    .any(|used| *used == row.handle)
        }) {
            hypothesis.successors.insert(snapshot.handle, row.handle);
        }
    }
    hypothesis
}

fn populate_hidden_zones(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    hypothesis: &mut SemanticRootHypothesis,
) {
    hypothesis.rights = engine
        .recipient_hidden_rights(graph.viewer)
        .expect("rights");
    for player in engine.participating_players() {
        let cards = |kind| {
            engine
                .objects_in(engine.location(kind, Some(player)))
                .iter()
                .map(|object| engine.card_definition(*object).expect("definition"))
                .collect::<Vec<_>>()
        };
        let mut library = cards(ZoneKind::Library);
        library.reverse();
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(player, cards(ZoneKind::Hand));
    }
}
