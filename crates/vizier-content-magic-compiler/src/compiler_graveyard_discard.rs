//! Additional discard cost that permits casting a card from its graveyard.

use crate::CardCoverage;
use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

#[cfg(test)]
pub(super) fn matches_source_clause(clause: &str) -> bool {
    let mut cursor = crate::compiler_clause_parts::ClauseCursor::new(clause);
    if !cursor.take("You may cast ") {
        return false;
    }
    let Some(subject) = cursor.take_until(" from your graveyard ") else {
        return false;
    };
    matches!(
        subject
            .strip_prefix("this ")
            .or_else(|| subject.strip_prefix("This ")),
        Some("permanent" | "card" | "token")
    ) && (cursor.take("by discarding a card ") || cursor.take("by discarding two cards "))
        && cursor.take("in addition to paying its other costs.")
        && cursor.is_finished()
}

pub(super) fn record(coverage: &mut CardCoverage) {
    coverage
        .syntax_forms
        .insert("casting.graveyard_discard".to_owned());
    coverage
        .mechanic_ids
        .insert("casting.graveyard_discard".to_owned());
}

pub(super) fn registry() -> &'static SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.frame.graveyard-discard.permission",
            mechanic: "casting.graveyard_discard",
            recognizer: (),
            fixtures: &["fixtures/cards/registered-frame-costs.jsonl"],
        }])
        .expect("unique graveyard discard permission registration")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    vizier_content_text::syntax_evidence::descriptors(registry())
}

#[cfg(test)]
#[path = "compiler_graveyard_discard_tests.rs"]
pub(crate) mod tests;
