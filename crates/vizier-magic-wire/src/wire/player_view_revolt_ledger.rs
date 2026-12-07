//! Explicit external-adapter gap for the new native public history family.
use serde_json::{Value, json};

pub(super) fn classify(ledger: &mut Value) {
    for message in [
        "vizier.mtg.v2.VisibleHistoryFact",
        "vizier.recipient.v1.HistoryObservation",
        "vizier.recipient.v1.HistoryFact",
    ] {
        ledger["messages"][message]["permanent_left_controller"] = json!(
            "gap: fold public departure-control evidence at the event's turn and flow; ownership, current control and zone snapshots cannot reconstruct it"
        );
    }
}
