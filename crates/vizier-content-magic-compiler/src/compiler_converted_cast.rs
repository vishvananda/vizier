//! More Than Meets the Eye selects a back face without granting a zone permission.
use crate::CardCoverage;

pub(super) fn record(coverage: &mut CardCoverage) {
    coverage
        .syntax_forms
        .insert("keyword.converted_cast_mana".to_owned());
    coverage
        .mechanic_ids
        .insert("casting.more_than_meets_the_eye".to_owned());
}

pub(super) fn registered_cost_registry()
-> &'static vizier_content_text::syntax::SyntaxFormRegistry<()> {
    use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::new(vec![SyntaxForm {
            id: "mtg.frame.converted_cast.mana",
            mechanic: "casting.more_than_meets_the_eye",
            recognizer: (),
            fixtures: &["fixtures/cards/foundation-converted-cast.jsonl"],
        }])
        .expect("converted_cast frame registration has fixtures")
    })
}
pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    vizier_content_text::syntax_evidence::descriptors(registered_cost_registry())
}

pub(crate) fn ordinal(card: &crate::CompiledCard, face_index: usize) -> Option<u32> {
    card.frame_syntax
        .iter()
        .map(vizier_content_text::syntax::Registered::value)
        .find(|source| {
            source.face_index == face_index
                && source.subject == crate::FrameSyntaxSubject::ConvertedCastCost
        })
        .and_then(|source| u32::try_from(source.clause_index).ok())
}

#[cfg(test)]
#[path = "compiler_converted_cast_tests.rs"]
pub(crate) mod tests;
