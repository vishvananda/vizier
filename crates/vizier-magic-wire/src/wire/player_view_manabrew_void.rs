//! Explicit coverage of Void's public evidence at the pinned external adapter.
pub(super) fn classify(ledger: &mut serde_json::Value) {
    for message in [
        "vizier.mtg.v2.VisibleHistoryFact",
        "vizier.recipient.v1.HistoryFact",
        "vizier.recipient.v1.HistoryObservation",
    ] {
        for field in ["nonland_permanent_left", "spell_warped"] {
            ledger["messages"][message][field] = serde_json::json!(
                "gap: the pinned external snapshot has no Void primitive history evidence; an audited event adapter must capture nonland departures and completed warp casts"
            );
        }
    }
}
