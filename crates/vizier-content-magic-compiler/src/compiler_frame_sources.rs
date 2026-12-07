//! Retain parsed frame obligations independently of editable fields and receipts.
use crate::catalog_frame_syntax::{PendingFrame, capture};
use crate::{Diagnostic, FrameSyntax, ManaCostExpr, NormalizedCard, UnsupportedReason};
use std::{collections::BTreeMap, sync::Arc};
use vizier_content_text::evidence::{RecordError, verify_records};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FrameSources(Arc<Vec<PendingFrame>>);
impl FrameSources {
    pub(crate) fn capture(
        card: &NormalizedCard,
        kicker_costs: &[Option<crate::KickerCost<ManaCostExpr>>],
        sources: &[FrameSyntax],
    ) -> Result<Self, Diagnostic> {
        captured(card, kicker_costs, sources).map(|records| Self(Arc::new(records)))
    }

    pub(crate) fn validate(
        &self,
        card: &NormalizedCard,
        kicker_costs: &[Option<crate::KickerCost<ManaCostExpr>>],
        sources: &[FrameSyntax],
    ) -> Result<(), Diagnostic> {
        let current = captured(card, kicker_costs, sources)?;
        let actual: BTreeMap<_, _> = current.iter().enumerate().collect();
        let expected: BTreeMap<_, _> = self.0.iter().enumerate().collect();
        verify_records(&actual, &expected).map_err(|error| {
            let key = match &error {
                RecordError::Missing(key)
                | RecordError::Stale(key)
                | RecordError::Unexpected(key)
                | RecordError::Duplicate(key) => key,
            };
            let record = expected
                .get(key)
                .or_else(|| actual.get(key))
                .expect("reported frame exists");
            diagnostic(
                record.source(),
                format!("compiled frame differs from its retained source obligation: {error:?}"),
            )
        })
    }
}

fn captured(
    card: &NormalizedCard,
    kicker_costs: &[Option<crate::KickerCost<ManaCostExpr>>],
    sources: &[FrameSyntax],
) -> Result<Vec<PendingFrame>, Diagnostic> {
    sources
        .iter()
        .map(|source| {
            capture(card, kicker_costs, source).map_err(|error| {
                diagnostic(
                    source,
                    format!("cannot bind compiled frame source: {error:?}"),
                )
            })
        })
        .collect()
}

fn diagnostic(source: &FrameSyntax, detail: String) -> Diagnostic {
    let source = source.value();
    Diagnostic {
        reason: UnsupportedReason::InvalidSource,
        face: Some(source.face_index),
        ability: Some(source.clause_index),
        source_start: source.source_start,
        source_end: source.source_start.saturating_add(source.clause.len()),
        detail,
    }
}

#[cfg(test)]
#[path = "compiler_frame_sources_tests.rs"]
mod tests;
