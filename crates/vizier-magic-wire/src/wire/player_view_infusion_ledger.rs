//! Native life-gain history is typed; the pinned external adapter needs review.
use serde_json::{Value, json};

pub(super) fn classify(ledger: &mut Value) {
    for message in [
        "vizier.mtg.v2.VisibleHistoryFact",
        "vizier.recipient.v1.HistoryFact",
        "vizier.recipient.v1.HistoryObservation",
    ] {
        ledger["messages"][message]["life_gained_player"] = json!(
            "gap: the retired player-only life-gain tag is explicitly rejected; external adapters must not emit it"
        );
        ledger["messages"][message]["life_gained"] = json!(
            "gap: public life-gain amounts need an audited external history mapping; native export, wire and independent roots are covered by infusion foundation tests"
        );
    }
    for message in [
        "vizier.mtg.v2.VisibleHistoryLifeGain",
        "vizier.recipient.v1.HistoryLifeGain",
    ] {
        ledger["messages"][message] = json!({
            "player": "gap: bind the public player from the actual life-gain event",
            "amount": "gap: retain the positive applied gain, independent of later losses"
        });
    }
}
