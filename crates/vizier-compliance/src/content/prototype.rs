//! Canonical Oracle inputs for the prototype foundation recipient tests.
pub(super) const EXEMPLARS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/prototype-foundation-exemplars.jsonl"
));
