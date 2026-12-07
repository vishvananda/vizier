//! Harmonize frame evidence and typed casting cost registration.

use crate::CardCoverage;

use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

pub(super) fn record(coverage: &mut CardCoverage) {
    coverage
        .syntax_forms
        .insert("keyword.graveyard_power_cost_mana".to_owned());
    coverage
        .mechanic_ids
        .insert("casting.graveyard_power_cost".to_owned());
}

pub(super) fn registered_cost_registry()
-> &'static vizier_content_text::syntax::SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.frame.graveyard-power-cost.mana",
            mechanic: "casting.graveyard_power_cost",

            recognizer: (),
            fixtures: &["fixtures/cards/registered-frame-costs.jsonl"],
        }])
        .expect("harmonize frame registration has fixtures")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    use vizier_content_text::syntax_evidence::descriptors;
    descriptors(registered_cost_registry())
}

#[cfg(test)]
#[path = "compiler_harmonize_tests.rs"]
pub(crate) mod tests;
