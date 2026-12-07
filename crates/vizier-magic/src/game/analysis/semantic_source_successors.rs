//! Incarnations whose typed continuation distinguishes one departure from later visits.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{SemanticObjectReference, SemanticQueuedTrigger, SemanticReferenceGraph};
use std::collections::BTreeSet;

pub(super) fn required(
    catalog: &vizier_content_magic::DefinitionCatalog,
    graph: &SemanticReferenceGraph,
) -> BTreeSet<crate::SemanticSnapshotHandle> {
    let mut result = BTreeSet::new();
    let mut source = |reference: Option<&SemanticObjectReference>, definition| {
        let strict = catalog
            .ability(definition)
            .and_then(|ability| ability.programs.resolution)
            .and_then(|program| catalog.program(program))
            .is_some_and(|program| {
                vizier_content_magic::source_successor_program::decode(program).is_some()
            });
        if strict
            && let Some(SemanticObjectReference::Snapshot(handle)) = reference
            && let Some(snapshot) = graph.snapshots.iter().find(|row| row.handle == *handle)
        {
            result.extend(
                graph
                    .snapshots
                    .iter()
                    .filter(|row| row.incarnation == snapshot.incarnation)
                    .map(|row| row.handle),
            );
        }
    };
    for entry in &graph.stack {
        if let Some(announcement) = &entry.references.triggered {
            source(entry.references.source.as_ref(), announcement.definition);
        }
    }
    if let Some(order) = &graph.pending_trigger_order {
        for queued in &order.queued {
            match queued {
                SemanticQueuedTrigger::Card {
                    source: reference,
                    announcement,
                } => source(Some(reference), announcement.definition),
                SemanticQueuedTrigger::Inherent(_) => {}
            }
        }
    }
    result
}
