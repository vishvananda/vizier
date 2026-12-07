use crate::{AbilityAst, CostModificationSubject, EffectSpec};

pub(super) fn swamp_per_black_symbol(
    subject: CostModificationSubject,
) -> (AbilityAst, &'static str, &'static str) {
    let (syntax, mechanic) = match subject {
        CostModificationSubject::Spell => (
            "static.spell_cost_sacrifice_swamp_per_black_symbol",
            "cost.black_symbol.additional_payment.spell",
        ),
        CostModificationSubject::ActivatedAbility => (
            "static.activated_cost_sacrifice_swamp_per_black_symbol",
            "cost.black_symbol.additional_payment.activated",
        ),
    };
    (
        crate::ability_spec::static_effect_ast(
            EffectSpec::AdditionalSacrificeSwampPerBlackManaSymbol { subject },
        ),
        syntax,
        mechanic,
    )
}
