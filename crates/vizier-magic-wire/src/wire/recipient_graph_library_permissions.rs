//! Current library permissions contain scoped occurrences, never hidden faces.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{AnalysisHandle, CardPack, SemanticReferenceGraph, Wired, invalid, nonzero, proto};
use vizier_core::PlayerId;
use vizier_magic::SemanticLibraryCastSource;

pub(super) fn encode_sources(
    sources: &[SemanticLibraryCastSource],
) -> Vec<proto::LibraryCastSource> {
    sources
        .iter()
        .map(|source| proto::LibraryCastSource {
            handle: source.handle.0,
            owner: source.owner.0,
            front: source.front,
            back: source.back,
        })
        .collect()
}

pub(super) fn decode_sources(
    sources: Vec<proto::LibraryCastSource>,
) -> Wired<Vec<SemanticLibraryCastSource>> {
    sources
        .into_iter()
        .map(|source| {
            Ok(SemanticLibraryCastSource {
                handle: AnalysisHandle(nonzero(
                    source.handle,
                    "graph.library_cast_sources.handle",
                )?),
                owner: PlayerId(source.owner),
                front: source.front,
                back: source.back,
            })
        })
        .collect()
}

pub(super) fn validate(graph: &SemanticReferenceGraph, pack: &CardPack) -> Wired<()> {
    graph
        .validate_library_cast_sources()
        .map_err(|_| invalid("graph.library_cast_sources"))?;
    graph
        .validate_library_permissions(pack)
        .map_err(|_| invalid("graph.library_top_look"))
}
