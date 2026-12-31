//! Information snapshots retain object-bounded facts without a live self link.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{Duration, LastKnownState, ObjectReference};
pub(super) fn freeze_self_lifetimes(snapshot: &mut LastKnownState) {
    let target = ObjectReference::Live(snapshot.object.id);
    let needs_freeze = snapshot.object.designations.iter().any(|record| {
        matches!(
            &record.duration,
            Duration::ForecastReveal { source, .. }
                | Duration::MiracleReveal { source, .. }
                | Duration::WhileSource(source)
                | Duration::WhileSourceControlled(source)
                | Duration::WhileSourceRemainsTapped { source, .. }
                if *source == target
        )
    });
    if !needs_freeze {
        return;
    }
    for record in snapshot.object.designations.make_vec_mut() {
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
