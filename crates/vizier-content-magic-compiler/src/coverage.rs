use std::collections::BTreeSet;

use crate::{CardCoverage, CoverageStatus, Diagnostic, NormalizedCard, UnsupportedReason};

#[cfg(test)]
#[path = "coverage_tests.rs"]
mod tests;

/// Returns a card's coverage before clause lowering, holding the card-level
/// blockers that no clause can lift: a mana cost the engine cannot pay.
pub(super) fn for_card(card: &NormalizedCard) -> CardCoverage {
    CardCoverage {
        oracle_id: card.oracle_id.clone(),
        local_id: card.local_id.clone(),
        layout: card.layout,
        status: CoverageStatus::DataOnly,
        syntax_forms: BTreeSet::new(),
        mechanic_ids: BTreeSet::new(),
        required_capabilities: BTreeSet::new(),
        diagnostics: unpayable_cost_diagnostics(card),
    }
}

/// Returns one diagnostic for each distinct unpayable symbol on each face: a
/// symbol that the cost vocabulary does not name, such as `{Y}` or `{HW}`.
/// The engine pays every symbol that it names. The detail names the family
/// first and the exact symbol last, so audits group these costs together.
fn unpayable_cost_diagnostics(card: &NormalizedCard) -> Vec<Diagnostic> {
    let mut seen = BTreeSet::new();
    let mut diagnostics = Vec::new();
    for (face_index, face) in card.faces.iter().enumerate() {
        for symbol in &face.mana_symbols {
            if crate::catalog_builder::parse_mana_symbol(symbol).is_err()
                && seen.insert((face_index, symbol.as_str()))
            {
                diagnostics.push(Diagnostic {
                    reason: UnsupportedReason::UnpayableCost,
                    face: Some(face_index),
                    ability: None,
                    source_start: 0,
                    source_end: 0,
                    detail: format!("unpayable cost {{{symbol}}}"),
                });
            }
        }
    }
    diagnostics
}
