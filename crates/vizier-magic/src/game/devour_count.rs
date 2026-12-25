//! The record of how many permanents an entrant devoured. "For each creature
//! it devoured" reads it from the permanent, also after it has left (rules
//! 608.2h and 702.82c).

use vizier_core::CheckedI64;

use super::MagicEngine;
use crate::state::{
    CHOSEN_INTEGER_DESIGNATION, DesignationOccurrenceId, DesignationState, Duration, RuleTag,
    RulesSource, TypedValue,
};

const RULE: RuleTag = RuleTag(702_082);

/// Add the number to the designations of the entrant. No record is zero.
///
/// Work: one pass over the designations of the entrant.
pub(super) fn record(engine: &MagicEngine, count: i64, designations: &mut Vec<DesignationState>) {
    if count == 0 {
        return;
    }
    let mut id = DesignationOccurrenceId(engine.state.next_transaction.0);
    while designations.iter().any(|designation| designation.id == id) {
        id.0 = id.0.wrapping_add(1);
    }
    designations.push(DesignationState {
        id,
        kind: CHOSEN_INTEGER_DESIGNATION,
        slot: vizier_content_magic::devour_count::SLOT,
        value: TypedValue::Integer(CheckedI64::new(count)),
        source: RulesSource::Rule(RULE),
        created_at: engine.state.next_timestamp,
        duration: Duration::Permanent,
    });
}
