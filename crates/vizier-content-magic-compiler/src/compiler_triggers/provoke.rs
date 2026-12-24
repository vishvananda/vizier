//! The provoke keyword needs its printed attack trigger (rule 702.39).

/// Redundant source metadata cannot replace a printed triggered ability.
pub(crate) fn validate_source_keyword(
    card: &crate::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card
        .keywords
        .iter()
        .any(|keyword| keyword.eq_ignore_ascii_case("Provoke"))
        && !abilities
            .iter()
            .any(|ability| ability.mechanic_id == "keyword.provoke")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 7,
            detail: "Provoke requires its printed attack trigger".to_owned(),
        });
    }
}

#[cfg(test)]
pub(crate) mod tests;
