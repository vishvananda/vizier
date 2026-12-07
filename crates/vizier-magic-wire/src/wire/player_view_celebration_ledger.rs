//! The pinned external adapter has no mapping for native nonland-entry history.
use serde_json::{Value, json};

pub(super) fn classify(ledger: &mut Value) {
    for message in [
        "vizier.mtg.v2.VisibleHistoryFact",
        "vizier.recipient.v1.HistoryObservation",
        "vizier.recipient.v1.HistoryFact",
    ] {
        ledger["messages"][message]["nonland_permanent_entered_controller"] = json!(
            "gap: fold public nonland-entry control at the event's turn and flow; current battlefield types, ownership and control cannot reconstruct departed or repeated entries"
        );
    }
}
