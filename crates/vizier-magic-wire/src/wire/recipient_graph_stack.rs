//! Stack rows share the recipient graph's object and reference codecs.

use vizier_magic::{AnalysisHandle, SemanticStackReferences};

use super::{
    Wired, nonzero, object_row, proto, references, required, semantic_references, semantic_row,
};

pub(super) fn encode(entries: &[SemanticStackReferences]) -> Wired<Vec<proto::StackEntry>> {
    entries
        .iter()
        .map(|entry| {
            Ok(proto::StackEntry {
                object: entry.object.0,
                references: Some(references(&entry.references)?),
                spell: entry
                    .spell
                    .as_ref()
                    .map(|row| object_row(row, |handle| handle.0))
                    .transpose()?,
            })
        })
        .collect()
}

pub(super) fn decode(entries: Vec<proto::StackEntry>) -> Wired<Vec<SemanticStackReferences>> {
    entries
        .into_iter()
        .map(|entry| {
            Ok(SemanticStackReferences {
                object: AnalysisHandle(nonzero(entry.object, "graph.stack")?),
                references: semantic_references(required(entry.references, "graph.stack")?)?,
                spell: entry
                    .spell
                    .map(|row| semantic_row(row, AnalysisHandle))
                    .transpose()?,
            })
        })
        .collect()
}
