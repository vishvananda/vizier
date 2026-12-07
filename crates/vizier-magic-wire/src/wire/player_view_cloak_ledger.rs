//! Native cloak choices retain a public mode occurrence; external bindings need review.
use serde_json::{Value, json};

pub(super) fn classify(ledger: &mut Value) {
    ledger["messages"]["vizier.recipient.v1.PendingObjectChoice"]["cloak_mode_position"] = json!(
        "gap: the pinned external adapter needs an audited mapping for cloak subset mode occurrences; native issued choices, wire round trips and both recipient roots are covered by cloak foundation tests"
    );
}
