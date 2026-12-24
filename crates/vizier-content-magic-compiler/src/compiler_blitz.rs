//! Blitz is an alternative cost with source-bound haste, death draw and sacrifice.
use crate::{AbilityAst, CardCoverage, EffectSpec};

#[cfg(test)]
pub(super) const GRAVEYARD: &str =
    "You may cast this card from your graveyard using its blitz ability.";

pub(super) fn death_ability(ordinal: usize) -> (u32, AbilityAst, &'static str, &'static str) {
    (
        u32::MAX - u32::try_from(ordinal).expect("bounded ability ordinal"),
        crate::compiler_triggers::source_death_trigger_ast(EffectSpec::TriggerPlayerDraw {
            player: crate::TriggerPlayer::AbilityController,
            count: 1,
        }),
        "internal.blitz_death",
        "internal.blitz_death",
    )
}

pub(super) fn finish(card: &mut crate::source::NormalizedCard, coverage: &mut CardCoverage) {
    if coverage.mechanic_ids.contains("blitz") {
        card.keywords.retain(|keyword| keyword != "Blitz");
    } else if card.keywords.iter().any(|keyword| keyword == "Blitz") {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 5,
            detail: "Blitz requires its printed alternative cost".into(),
        });
    }
}

#[cfg(test)]
#[path = "compiler_blitz_tests.rs"]
pub(crate) mod tests;
