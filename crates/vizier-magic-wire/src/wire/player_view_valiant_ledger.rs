//! Native friendly-target history is typed; the pinned external adapter needs review.
use serde_json::{Value, json};

pub(super) fn classify(ledger: &mut Value) {
    for message in [
        "vizier.mtg.v2.VisibleHistoryFact",
        "vizier.recipient.v1.HistoryObservation",
        "vizier.recipient.v1.HistoryFact",
    ] {
        ledger["messages"][message]["friendly_targeted"] = json!(
            "gap: public friendly-target turn occurrences need an audited external history mapping preserving exact incarnations and reset boundaries; native export, wire and independent roots are covered by Valiant foundation tests"
        );
    }
}
