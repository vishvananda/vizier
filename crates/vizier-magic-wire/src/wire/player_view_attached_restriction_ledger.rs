//! The pinned external adapter needs its own static-action identity binding.
use serde_json::{Value, json};

pub(super) fn classify(ledger: &mut Value) {
    ledger["messages"]["vizier.recipient.v1.PendingObjectChoice"]["ability_ordinal"] = json!(
        "gap: static restriction special actions need an audited external source/ordinal prompt binding; native PlayerView wire and independent continuation roots preserve the issued identity"
    );
}
