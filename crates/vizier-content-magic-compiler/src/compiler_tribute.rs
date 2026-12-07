//! Tribute is a numbered entry replacement and a history-dependent source trigger.
use crate::{AbilityAst, EffectSpec, ReplacementEffectSpec};

pub(crate) fn tribute(amount: u32) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::ReplacementEffect(
            ReplacementEffectSpec::Tribute { amount },
        )),
        "keyword.tribute",
        "tribute.entry",
    )
}

pub(super) fn validate_source_keyword(
    card: &crate::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card
        .keywords
        .iter()
        .any(|k| k.eq_ignore_ascii_case("Tribute"))
        && !abilities.iter().any(|a| a.mechanic_id == "tribute.entry")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 7,
            detail: "Tribute requires its printed numeric entry ability".into(),
        });
    }
}

#[cfg(test)]
#[path = "compiler_tribute_tests.rs"]
pub(crate) mod tests;
