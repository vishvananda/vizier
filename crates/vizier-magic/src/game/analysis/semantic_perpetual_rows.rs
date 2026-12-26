//! The perpetual record of each card that a recipient may see in a concealed
//! zone. A card without a row for this recipient states no record, so the
//! graph of an opponent does not change with it.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{AnalysisHandle, Closure, SemanticReferenceGraph};
use crate::game::analysis::semantic_history::History;
use crate::state::{Duration, perpetual};
use crate::{SemanticCostSource, SemanticDesignation, SimulationError};

/// Whether a row of a recipient graph is a row of a perpetual record.
#[must_use]
pub fn perpetual_row_admitted(row: &SemanticDesignation) -> bool {
    perpetual::is_record(row.kind)
        && row.source == SemanticCostSource::Rule(perpetual::RULE)
        && row.duration == Duration::Permanent
        && perpetual::admits(row.slot, &row.value)
}

/// Whether a row of a recipient graph is one that the layers read: a row of a
/// perpetual record, or of what a permanent became as it entered.
pub(in crate::game::analysis) fn layered_row_admitted(row: &SemanticDesignation) -> bool {
    perpetual_row_admitted(row)
        || (row.source == SemanticCostSource::Rule(perpetual::RULE)
            && row.duration == Duration::Permanent
            && perpetual::admits_entry_form(row.kind, row.slot, &row.value))
}

/// Fill the record of each row. Work is one object read for each row.
pub(super) fn attach<'rows>(
    closure: &mut Closure<'_>,
    history: &mut History,
    rows: impl Iterator<Item = (AnalysisHandle, &'rows mut Vec<SemanticDesignation>)>,
) -> Result<(), SimulationError> {
    for (handle, record) in rows {
        let object = closure.context.object(handle)?;
        let stored = closure
            .engine
            .rules_query()
            .object(object)
            .ok_or(SimulationError::InvalidObservation)?
            .designations
            .iter()
            .filter(|row| perpetual::is_record(row.kind))
            .cloned()
            .collect::<Vec<_>>();
        if !stored.is_empty() {
            *record = closure.designations(&stored, history)?;
        }
    }
    Ok(())
}

/// The record of every concealed row of a graph, by the handle of the card.
pub(in crate::game::analysis) fn concealed_records(
    graph: &SemanticReferenceGraph,
) -> impl Iterator<Item = (AnalysisHandle, &[SemanticDesignation])> {
    let hands = graph
        .recipient_hand
        .iter()
        .map(|row| (row.handle, row.perpetual.as_slice()))
        .chain(
            graph
                .visible_other_hands
                .iter()
                .map(|row| (row.handle, row.perpetual.as_slice())),
        );
    let library = graph
        .prior_revealed_draws
        .iter()
        .chain(&graph.revealed_draw)
        .chain(&graph.visible_library)
        .map(|row| (row.handle, row.perpetual.as_slice()));
    let inspected = graph
        .pending_object_choice
        .iter()
        .flat_map(|choice| &choice.inspected)
        .chain(
            graph
                .pending_object_group
                .iter()
                .flat_map(|group| &group.inspected),
        )
        .map(|row| (row.handle, row.perpetual.as_slice()));
    hands.chain(library).chain(inspected)
}
