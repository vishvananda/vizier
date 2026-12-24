//! CR 702.43: one entry replacement and one optional source-death counter placement.
pub(super) fn validate_source_keyword(
    card: &crate::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card.keywords.iter().any(|keyword| keyword == "Modular")
        && !abilities
            .iter()
            .any(|ability| ability.mechanic_id == "keyword.modular.death")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 7,
            detail: "Modular requires its printed numbered entry and death abilities".to_owned(),
        });
    }
}

#[cfg(test)]
#[path = "compiler_modular_tests.rs"]
pub(crate) mod tests;
