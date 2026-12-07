//! Retain the first arrival in exile without following later incarnations.

use crate::game::EngineFault;
use crate::game::evaluator::{RuntimeLookup, RuntimeQueries};
use crate::game::query::RulesQuery;
use crate::state::{ObjectReference, TypedValue, ZoneKind};

pub(in crate::game) fn retained(
    query: RulesQuery<'_>,
    captured: &[TypedValue],
) -> Result<Vec<TypedValue>, EngineFault> {
    let [TypedValue::Object(reference)] = captured else {
        return if captured.is_empty() {
            Ok(Vec::new())
        } else {
            Err(EngineFault::ProgramEvaluation)
        };
    };
    let mut reference = reference.clone();
    query
        .resume_information_reference(&mut reference)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let previous = query
        .reference_object(&reference)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let exile = query.location(ZoneKind::Exile, None);
    let current = if previous.location == exile {
        // A recipient root already holds the exact authorized exile occurrence.
        // If it moved again, its last-known incarnation is no longer eligible.
        matches!(reference, ObjectReference::Live(_)).then_some(reference)
    } else {
        match query.immediate_successor_in_region(&reference, exile) {
            RuntimeLookup::Present(successor) => Some(successor),
            RuntimeLookup::Absent => None,
            RuntimeLookup::Unavailable => return Err(EngineFault::ProgramEvaluation),
        }
    };
    Ok(current.into_iter().map(TypedValue::Object).collect())
}
