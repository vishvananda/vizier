//! Bargain's payment-dependent text reuses ordinary effects and source-entry triggers.
use crate::{AbilityAst, EffectSpec, TriggerConditionSpec};

pub(super) fn discount(amount: u32) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::SelfSpellCostReductionIfBargained {
            amount,
            basis: crate::self_spell_cost_reduction::Basis::Bargained,
        }),
        "static.bargain_cost_reduction",
        "cost.reduction.self_if_bargained",
    )
}

pub(super) fn condition_entry(
    mut ast: AbilityAst,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger.intervening_condition = Some(TriggerConditionSpec::SourceWasBargained);
    Some((ast, "trigger.bargain_entry", "trigger.bargain_entry"))
}

#[cfg(test)]
#[path = "compiler_bargain_tests.rs"]
pub(crate) mod tests;
