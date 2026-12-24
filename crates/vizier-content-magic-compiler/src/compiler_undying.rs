//! CR 702.93: Oracle keyword lowering through ordinary death and return owners.

pub(super) fn finish_keywords(
    card: &mut crate::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if abilities
        .iter()
        .any(|ability| ability.mechanic_id == "keyword.undying")
    {
        card.keywords.retain(|keyword| keyword != "Undying");
    } else if card.keywords.iter().any(|keyword| keyword == "Undying") {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 7,
            detail: "Undying requires its printed death trigger".to_owned(),
        });
    }
}

#[cfg(test)]
#[path = "compiler_undying_tests.rs"]
pub(crate) mod tests;
