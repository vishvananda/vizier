//! Oracle flanking recognition and lowering through the combat-pair trigger owner.

use crate::AbilitySpec;

pub(crate) fn validate_source_keyword(
    card: &crate::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card.keywords.iter().any(|keyword| keyword == "Flanking")
        && !abilities
            .iter()
            .any(|ability| ability.mechanic_id == "keyword.flanking")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 8,
            detail: "Flanking requires its printed combat trigger".to_owned(),
        });
    }
}

pub(crate) fn contributions(spec: &AbilitySpec) -> Option<Vec<vizier_rules::Program>> {
    if spec.trigger.as_ref()?.event != crate::TriggerEventKind::CreatureBlocks {
        return None;
    }
    crate::compiler_observed_pump::lower(spec)?;
    Some(vec![
        crate::compiler_continuous_effect::captured_power_toughness_contribution(),
    ])
}

#[cfg(test)]
#[path = "compiler_flanking_tests.rs"]
pub(crate) mod tests;
