//! Printed, self-named copy-limit exceptions are catalog data, not play abilities.
#[cfg(test)]
use crate::CardDeckRestriction;
#[cfg(any(test, feature = "oracle-grammar"))]
use vizier_content_text::grammar::Row;
use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

#[cfg(any(test, feature = "oracle-grammar"))]
const OPENINGS: &[Row<()>] = &[Row::new("A deck can have any number of cards named ", ())];
#[cfg(any(test, feature = "oracle-grammar"))]
const CLOSINGS: &[Row<()>] = &[Row::new(".", ())];

#[cfg(any(test, feature = "oracle-grammar"))]
pub(super) fn matches_source(name: &str, clause: &str) -> bool {
    vizier_content_text::shape::framed(clause, OPENINGS, CLOSINGS)
        .is_some_and(|((), named, ())| named == name && !name.is_empty())
}

pub(super) fn registry() -> &'static SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.frame.deck-permission.unlimited-copies",
            mechanic: "deck.unlimited-copies",
            recognizer: (),
            fixtures: &["fixtures/cards/registered-deck-copies.jsonl"],
        }])
        .expect("copy permission has source fixtures")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    vizier_content_text::syntax_evidence::descriptors(registry())
}

#[cfg(test)]
pub(crate) mod tests;
