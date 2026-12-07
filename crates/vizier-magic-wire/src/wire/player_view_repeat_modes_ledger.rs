//! Explicit external-adapter gap for multiplicity in native modal prompts.
use serde_json::{Value, json};

pub(super) fn classify(ledger: &mut Value) {
    ledger["messages"]["vizier.mtg.v2.ModeSelectionRequest"]["allow_repetition"] = json!(
        "gap: repeatable mode selections need an audited external prompt and answer mapping that preserves each occurrence and its targets"
    );
}
