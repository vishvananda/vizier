//! Native batch choices are covered; the pinned external adapter has no transcript.
use serde_json::{Value, json};

pub(super) fn classify(ledger: &mut Value) {
    ledger["messages"]["vizier.recipient.v1.PendingValueChoice"]["time_travel"] = json!(
        "gap: recover the current time travel repetition and its uncommitted Boolean choice transcript from an audited source-program continuation; a scalar prompt alone cannot reconstruct the simultaneous counter batch"
    );
}
