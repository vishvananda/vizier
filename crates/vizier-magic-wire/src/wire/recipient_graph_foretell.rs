//! Foretell timing belongs only to a bound public exile occurrence.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{SemanticObjectState, SemanticReferenceGraph, Wired, invalid};
use vizier_magic::state::{RegionScope, VisibilityPolicy, ZoneKind};

pub(super) fn validate(graph: &SemanticReferenceGraph) -> Wired<()> {
    for row in graph
        .battlefield
        .iter()
        .chain(graph.stack.iter().filter_map(|entry| entry.spell.as_ref()))
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
    {
        validate_row(graph, row)?;
    }
    for row in &graph.snapshots {
        validate_row(graph, row)?;
    }
    Ok(())
}

fn validate_row<H>(graph: &SemanticReferenceGraph, row: &SemanticObjectState<H>) -> Wired<()> {
    if !row.foretell_timing_is_valid() {
        return Err(invalid("graph.row.foretold_at"));
    }
    if let Some(time) = row.foretold_at
        && (!graph.history.timestamps.contains(&time)
            || row.location.container.is_some()
            || !graph.locations.regions.iter().any(|region| {
                region.handle == row.location.region
                    && region.configuration.kind == ZoneKind::Exile
                    && region.configuration.scope == RegionScope::Shared
                    && region.configuration.visibility == VisibilityPolicy::Public
            }))
    {
        return Err(invalid("graph.row.foretold_at"));
    }
    Ok(())
}
