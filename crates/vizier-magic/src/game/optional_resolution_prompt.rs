//! Distinguish an optional prompt from the subsequent inspected-region choice.
use super::{MagicEngine, ObjectId, current_candidates};

/// The optional prompt names the resolving object, before any region inspection.
pub(crate) fn is_pending(engine: &MagicEngine, object: ObjectId) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.subject.object_opt() == Some(object)
            && matches!(&cursor.stage, crate::game::in_flight::InFlightStage::ObjectChoice { candidates, chosen }
                if chosen.is_empty() && candidates.as_slice() == [object])
            && current_candidates(engine, object).as_deref() == Some(&[object])
    })
}

impl MagicEngine {
    /// Whether the current decision offers the resolving trigger itself as
    /// the sole marker for accepting an optional effect (rule 603.5).
    #[must_use]
    pub fn offers_optional_resolution(&self, object: ObjectId) -> bool {
        is_pending(self, object)
    }
}
