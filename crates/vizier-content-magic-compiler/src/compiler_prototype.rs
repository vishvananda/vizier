//! CR 718's two characteristic sets share one name, type line and Oracle abilities.
use crate::{CardCoverage, Diagnostic, Layout, NormalizedCard, UnsupportedReason};

pub(super) fn reject_structured_layout(card: &NormalizedCard, coverage: &mut CardCoverage) {
    if card.layout == Layout::Prototype
        || card.keywords.iter().any(|keyword| keyword == "Prototype")
    {
        coverage.diagnostics.push(Diagnostic {
            reason: UnsupportedReason::InvalidSource,
            face: Some(0),
            ability: None,
            source_start: 0,
            source_end: card.faces.first().map_or(0, |face| face.oracle_text.len()),
            detail: "Prototype requires Oracle input".to_owned(),
        });
    }
}

pub(super) fn materialize(
    card: &mut NormalizedCard,
    coverage: &mut CardCoverage,
    (symbols, power, toughness): (Vec<String>, String, String),
    abilities: String,
) {
    let mut prototype = card.faces[0].clone();
    prototype.mana_symbols = symbols;
    prototype.power = Some(power);
    prototype.toughness = Some(toughness);
    prototype.colors = None;
    prototype.color_indicator = None;
    prototype.oracle_text.clone_from(&abilities);
    card.faces[0].oracle_text = abilities;
    card.faces.push(prototype);
    card.layout = Layout::Prototype;
    card.keywords.retain(|keyword| keyword != "Prototype");
    coverage.layout = Layout::Prototype;
    coverage.syntax_forms.insert("layout.prototype".to_owned());
    coverage.mechanic_ids.insert("layout.prototype".to_owned());
}

#[cfg(test)]
#[path = "compiler_prototype_tests.rs"]
pub(crate) mod tests;
