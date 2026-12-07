use std::collections::BTreeSet;

use crate::{
    CardCoverage, CoverageStatus, Diagnostic, ManaSymbol, NormalizedCard, UnsupportedReason,
};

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

/// A family of mana-cost symbols with no payment path in the match engine.
/// `CardPack::locked_cost_payment_options` pays ordinary mana and a colored
/// Phyrexian symbol. Unsupported composite symbols remain blockers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum UnpayableSymbol {
    /// `{G/W/P}`: composite Phyrexian mana has no typed symbol yet.
    Phyrexian,
    /// A symbol the cost vocabulary does not name, such as `{Y}` or `{HW}`.
    Unrecognized,
}

impl UnpayableSymbol {
    const fn label(self) -> &'static str {
        match self {
            Self::Phyrexian => "phyrexian",
            Self::Unrecognized => "unpayable",
        }
    }
}

/// Returns one diagnostic for each distinct unpayable symbol and family on
/// each face. The detail names the family first and the exact symbol last,
/// as in `phyrexian cost {W/P}`, so audits group every Phyrexian cost
/// together.
fn unpayable_cost_diagnostics(card: &NormalizedCard) -> Vec<Diagnostic> {
    let mut seen = BTreeSet::new();
    let mut diagnostics = Vec::new();
    for (face_index, face) in card.faces.iter().enumerate() {
        for symbol in &face.mana_symbols {
            for family in unpayable_families(symbol) {
                if seen.insert((face_index, *family, symbol.as_str())) {
                    diagnostics.push(Diagnostic {
                        reason: UnsupportedReason::UnpayableCost,
                        face: Some(face_index),
                        ability: None,
                        source_start: 0,
                        source_end: 0,
                        detail: format!("{} cost {{{symbol}}}", family.label()),
                    });
                }
            }
        }
    }
    diagnostics
}

/// Classifies one normalized cost symbol by the typed symbol the catalog
/// builder would link. Hybrid Phyrexian `{G/W/P}` has no typed symbol; its
/// Phyrexian half is what the engine cannot pay.
fn unpayable_families(symbol: &str) -> &'static [UnpayableSymbol] {
    match crate::catalog_builder::parse_mana_symbol(symbol) {
        Ok(
            ManaSymbol::Generic(_)
            | ManaSymbol::Kind(_)
            | ManaSymbol::Snow
            | ManaSymbol::Variable
            | ManaSymbol::Hybrid(_, _)
            | ManaSymbol::GenericHybrid(_, _)
            | ManaSymbol::Phyrexian(_),
        ) => &[],
        Err(_) if is_hybrid_phyrexian(symbol) => &[UnpayableSymbol::Phyrexian],
        Err(_) => &[UnpayableSymbol::Unrecognized],
    }
}

fn is_hybrid_phyrexian(symbol: &str) -> bool {
    symbol.strip_suffix("/P").is_some_and(|hybrid| {
        matches!(
            crate::catalog_builder::parse_mana_symbol(hybrid),
            Ok(ManaSymbol::Hybrid(_, _))
        )
    })
}
