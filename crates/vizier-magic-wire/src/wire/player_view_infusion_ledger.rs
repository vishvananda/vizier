//! Native life-gain history is typed; the pinned external adapter needs review.
use serde_json::{Value, json};

pub(super) fn classify(ledger: &mut Value) {
    for message in [
        "vizier.mtg.v2.VisibleHistoryFact",
        "vizier.recipient.v1.HistoryFact",
        "vizier.recipient.v1.HistoryObservation",
    ] {
        ledger["messages"][message]["life_gained_player"] = json!(
            "gap: public positive life-gain turn facts need an audited external history mapping; native export, wire and independent roots are covered by infusion foundation tests"
        );
    }
}
