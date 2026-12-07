use crate::ability_spec::{EffectSpec, SpellEffectSpec};
use crate::{AbilityAst, ManaSymbol, NumberExpr, NumberVariable};
use vizier_rules::MAXIMUM_BOUNDED_ITEMS;

pub(crate) fn validate_ast(ast: &AbilityAst) -> Result<(), &'static str> {
    match ast {
        AbilityAst::SpellEffects(SpellEffectSpec {
            target_count_cost_increase: Some(target_cost),
            effects,
            ..
        }) if effects
            .iter()
            .any(|effect| matches!(effect, EffectSpec::EvenlyDividedDamage { .. }))
            && (!matches!(
                effects.as_slice(),
                [EffectSpec::EvenlyDividedDamage {
                    amount: NumberExpr::Variable(NumberVariable::ChosenX),
                    recipients: crate::EvenlyDividedDamageRecipients::LegalTargets,
                }]
            ) || target_cost.free_targets != 1
                || !matches!(target_cost.cost.symbols.as_slice(), [ManaSymbol::Generic(value)]
                if (1..=u32::from(MAXIMUM_BOUNDED_ITEMS)).contains(value))) =>
        {
            Err("evenly divided damage requires chosen X and one bounded generic cost")
        }
        _ => Ok(()),
    }
}
