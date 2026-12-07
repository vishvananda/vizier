//! Disturb is a printed alternative cost on the front of a transforming card.
use crate::CardCoverage;

pub(crate) fn record(coverage: &mut CardCoverage) {
    coverage
        .syntax_forms
        .insert("keyword.disturb_mana".to_owned());
    coverage.mechanic_ids.insert("casting.disturb".to_owned());
}

pub(super) fn registered_cost_registry()
-> &'static vizier_content_text::syntax::SyntaxFormRegistry<()> {
    use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::new(vec![SyntaxForm {
            id: "mtg.frame.disturb.mana",
            mechanic: "casting.disturb",
            recognizer: (),
            fixtures: &["fixtures/cards/registered-splice-sneak-disturb.jsonl"],
        }])
        .expect("disturb frame registration has fixtures")
    })
}
pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    vizier_content_text::syntax_evidence::descriptors(registered_cost_registry())
}

#[cfg(test)]
#[path = "compiler_disturb_tests.rs"]
pub(crate) mod tests;
