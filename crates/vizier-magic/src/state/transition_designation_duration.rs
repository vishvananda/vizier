use crate::state::exile_record::EXILED_WITH_DESIGNATION;
use crate::state::{DesignationSet, Duration, ObjectReference, TypedValue};
use vizier_core::ObjectId;

/// An object-bounded designation ends with that exact object existence.
/// Retained designations still receive the ordinary last-known remapping.
/// The entry of an exiled card ends as the card leaves exile (rule 607.2a).
pub(super) fn expire_for_departure(designations: &mut DesignationSet, departed: ObjectId) {
    designations.retain(|designation| {
        if designation.kind == EXILED_WITH_DESIGNATION
            && matches!(designation.value, TypedValue::Object(ObjectReference::Live(card)) if card == departed)
        {
            return false;
        }
        !matches!(
            designation.duration,
            Duration::WhileSource(ObjectReference::Live(source))
                | Duration::WhileSourceControlled(ObjectReference::Live(source))
                | Duration::WhileSourceRemainsTapped {
                    source: ObjectReference::Live(source),
                    ..
                } if source == departed
        )
    });
}
