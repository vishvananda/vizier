//! CR 702.156: X entry counters and an intervening-if draw using casting X.
use crate::{
    AbilityAst, CounterKind, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr,
    TriggerConditionSpec,
};

pub(crate) fn ravenous() -> Vec<(AbilityAst, &'static str, &'static str)> {
    vec![
        (
            crate::ability_spec::static_effect_ast(EffectSpec::EntersWithVariableCounters {
                counter: CounterKind::PlusOnePlusOne,
            }),
            "keyword.ravenous.entry",
            "keyword.ravenous.entry",
        ),
        (
            crate::compiler_triggers::source_entry_trigger_ast(
                Some(TriggerConditionSpec::SourceChosenXAtLeast { minimum: 5 }),
                None,
                vec![EffectSpec::Primitive(EffectPrimitive::Draw {
                    count: NumberExpr::Constant(1),
                    recipient: EffectRecipient::AbilityController,
                })],
            ),
            "keyword.ravenous.draw",
            "keyword.ravenous.draw",
        ),
    ]
}

pub(super) fn validate_source_keyword(
    card: &crate::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card.keywords.iter().any(|keyword| keyword == "Ravenous")
        && !abilities
            .iter()
            .any(|ability| ability.mechanic_id == "keyword.ravenous.draw")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 8,
            detail: "Ravenous requires its entry replacement and conditional draw".to_owned(),
        });
    }
}

#[cfg(test)]
#[path = "compiler_ravenous_tests.rs"]
pub(crate) mod tests;
