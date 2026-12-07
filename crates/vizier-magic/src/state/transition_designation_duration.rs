use crate::state::{DesignationSet, Duration, ObjectReference};
use vizier_core::ObjectId;

/// An object-bounded designation ends with that exact object existence.
/// Retained designations still receive the ordinary last-known remapping.
pub(super) fn expire_for_departure(designations: &mut DesignationSet, departed: ObjectId) {
    designations.retain(|designation| {
        !matches!(
            designation.duration,
            Duration::WhileSource(ObjectReference::Live(source))
                | Duration::WhileSourceRemainsTapped {
                    source: ObjectReference::Live(source),
                    ..
                } if source == departed
        )
    });
}
