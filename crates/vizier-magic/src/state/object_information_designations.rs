//! Information snapshots retain object-bounded facts without a live self link.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{Duration, LastKnownState, ObjectReference};
pub(super) fn freeze_self_lifetimes(snapshot: &mut LastKnownState) {
    for record in &mut snapshot.object.designations {
        match &mut record.duration {
            Duration::ForecastReveal {
                source: reference, ..
            }
            | Duration::MiracleReveal {
                source: reference, ..
            }
            | Duration::WhileSource(reference)
            | Duration::WhileSourceControlled(reference)
            | Duration::WhileSourceRemainsTapped {
                source: reference, ..
            } => {
                if *reference == ObjectReference::Live(snapshot.object.id) {
                    *reference = ObjectReference::LastKnown(snapshot.id);
                }
            }
            Duration::Permanent
            | Duration::DuringNextTurn { .. }
            | Duration::UntilEndOfTurn(_)
            | Duration::UntilEndOfCombat(_)
            | Duration::UntilNextTurn { .. }
            | Duration::UntilNextStep { .. }
            | Duration::UntilControllerUntap(_)
            | Duration::UntilEvent(_)
            | Duration::UntilOccurrence { .. }
            | Duration::Uses(_) => {}
        }
    }
}
