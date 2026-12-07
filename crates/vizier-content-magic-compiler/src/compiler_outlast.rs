//! CR 702.107: outlast is an ordinary source-counter activation, not a new effect.
use crate::{AbilityAst, ActivationTiming, CounterKind, EffectSpec};

pub(crate) fn outlast(mana: crate::ManaCostExpr) -> AbilityAst {
    let mut activation = crate::ability_spec::ordinary_activation(mana, true);
    activation.timing = ActivationTiming::Sorcery;
    crate::ability_spec::activated_effects(
        activation,
        Vec::new(),
        vec![EffectSpec::ChangeSourceCounters {
            counter: CounterKind::PlusOnePlusOne,
            amount: crate::ResolutionNumberExpression::Constant(1),
            maximum: None,
        }],
        None,
    )
}

pub(crate) fn grant(
    selector: crate::StaticPermanentSelector,
    ability: AbilityAst,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::StaticGrantAbility {
            condition: None,
            selector,
            granted: Box::new(ability),
            granted_syntax: "keyword.outlast",
            granted_mechanic: "keyword.outlast",
            granted_ability_ordinal: 0,
        },
        "static.grant_outlast",
        "continuous.grant_ability",
    )
}

#[cfg(test)]
#[path = "compiler_outlast_tests.rs"]
pub(crate) mod tests;
