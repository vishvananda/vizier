//! Printed escape costs lower to face metadata, never a card-specific operation.
use crate::CardCoverage;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EscapeSpec {
    pub mana_cost: crate::ManaCostExpr,
    pub exile_count: u16,
}

use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

pub(super) fn record(coverage: &mut CardCoverage) {
    coverage
        .syntax_forms
        .insert("keyword.escape_mana_exile".to_owned());
    coverage.mechanic_ids.insert("casting.escape".to_owned());
}

pub(super) fn registered_cost_registry()
-> &'static vizier_content_text::syntax::SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.frame.escape.mana-exile",
            mechanic: "casting.escape",
            recognizer: (),
            fixtures: &["fixtures/cards/registered-frame-costs.jsonl"],
        }])
        .expect("escape frame registration has fixtures")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    use vizier_content_text::syntax_evidence::descriptors;
    descriptors(registered_cost_registry())
}

#[cfg(test)]
#[path = "compiler_escape_tests.rs"]
pub(crate) mod tests;
