//! CR 702.32: numbered entry replacement and mandatory controller-upkeep trigger.
use crate::{AbilityAst, CounterKind, EffectCondition, EffectSpec, ResolutionNumberExpression};

pub(super) fn fading(count: u32) -> Vec<(AbilityAst, &'static str, &'static str)> {
    let counter = CounterKind::Fade;
    vec![
        (
            crate::ability_spec::static_effect_ast(EffectSpec::EntersWithCounters {
                counter,
                count: crate::EntryCounterAmount::Expression(crate::NumberExpr::Constant(
                    i64::from(count),
                )),
            }),
            "keyword.fading.entry",
            "keyword.fading.entry",
        ),
        (
            crate::ability_spec::step_trigger_ast(
                crate::TriggerStep::Upkeep,
                crate::TriggerControllerScope::SourceController,
                crate::SourceTapCondition::Any,
                EffectSpec::Conditional {
                    condition: EffectCondition::SourceCounterCountAtLeast { counter, count: 1 },
                    effect: Box::new(EffectSpec::ChangeSourceCounters {
                        counter,
                        amount: ResolutionNumberExpression::Constant(-1),
                        maximum: None,
                    }),
                    otherwise: Some(Box::new(EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice)),
                },
            ),
            "keyword.fading.upkeep",
            "keyword.fading.upkeep",
        ),
    ]
}

pub(super) fn lower_counter_fallback(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    let [
        EffectSpec::Conditional {
            condition: EffectCondition::SourceCounterCountAtLeast { counter, count: 1 },
            effect,
            otherwise: Some(otherwise),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != crate::AbilityKind::Triggered
        || !matches!(effect.as_ref(),
        EffectSpec::ChangeSourceCounters { counter: removed, amount: ResolutionNumberExpression::Constant(-1),
            maximum: None } if removed == counter)
        || !matches!(
            otherwise.as_ref(),
            EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice
        )
    {
        return None;
    }
    Some(vizier_content_magic::source_counter_fallback::program(
        *counter,
    ))
}

pub(super) fn validate_source_keyword(
    card: &crate::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card.keywords.iter().any(|keyword| keyword == "Fading")
        && !abilities
            .iter()
            .any(|ability| ability.mechanic_id == "keyword.fading.upkeep")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 6,
            detail: "Fading requires its printed number and entry/upkeep pair".to_owned(),
        });
    }
}

#[cfg(test)]
#[path = "compiler_fading_tests.rs"]
pub(crate) mod tests;
