//! Remove spell keywords whose syntax was already bound.
use crate::{CardCoverage, NormalizedCard};

pub(super) fn finish(card: &mut NormalizedCard, coverage: &CardCoverage) {
    card.keywords.retain(|keyword| {
        let syntax = match keyword.as_str() {
            "Awaken" => "keyword.awaken",
            "Cleave" => "keyword.cleave",
            "Overload" => "keyword.overload",
            "Entwine" => "modal.entwine",
            _ => return true,
        };
        !coverage.syntax_forms.contains(syntax)
    });
}
