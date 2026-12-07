//! Oracle recognition for sunburst, including modular's variable entry amount.
use crate::{AbilityAst, EffectSpec};

pub(super) fn sunburst() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::Sunburst),
        "keyword.sunburst",
        "keyword.sunburst.entry",
    )
}

pub(super) fn is_sunburst(ability: &crate::CompiledAbility) -> bool {
    ability.program == vizier_content_magic::sunburst::program()
        || (ability.mechanic_id == "keyword.modular.entry"
            && matches!(
                vizier_content_magic::decode_static_operation(&ability.program),
                Ok(
                    vizier_content_magic::StaticOperation::EntersWithManaColorsCounters {
                        counter: crate::CounterKind::PlusOnePlusOne
                    }
                )
            ))
}

pub(super) fn validate_source_keyword(
    card: &crate::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card
        .keywords
        .iter()
        .any(|keyword| keyword.eq_ignore_ascii_case("Sunburst"))
        && !abilities.iter().any(is_sunburst)
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 8,
            detail: "Sunburst requires its printed entry replacement".to_owned(),
        });
    }
}

#[cfg(test)]
#[path = "compiler_sunburst_tests.rs"]
pub(crate) mod tests;
