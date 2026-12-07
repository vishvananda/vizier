//! Typed source-controller upkeep mana payments.

use crate::{
    AbilityAst, EffectSpec, ManaCostExpr, TriggerControllerScope, TriggerEffect, TriggerPlayer,
};

pub(crate) fn upkeep_gain_life(
    mana: ManaCostExpr,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        super::step_trigger_with_payment_ast(
            TriggerControllerScope::SourceController,
            TriggerPlayer::AbilityController,
            mana,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::GainLife {
                    player: TriggerPlayer::AbilityController,
                    amount,
                },
            },
        ),
        "trigger.upkeep_controller_may_pay_gain_life",
        "trigger.resolution_optional_mana_payment",
    )
}
