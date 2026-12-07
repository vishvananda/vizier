use crate::{
    AbilityAst, EffectRecipient, EffectSpec, NumberExpr, TargetSpecPredicate, TriggerEffect,
    TriggerPlayer,
};

pub(crate) fn source_dies_damage(
    amount: i64,
    targeted: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let effect = if targeted {
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Constant(amount),
            recipient: EffectRecipient::Target,
        })
    } else {
        EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::DealDamage {
                player: TriggerPlayer::AbilityController,
                amount,
            },
        }
    };
    let mut ast = super::source_death_trigger_ast(effect);
    if targeted && let AbilityAst::TriggeredEffects { targets, .. } = &mut ast {
        targets.push(crate::ability_spec::one(TargetSpecPredicate::Any));
    }
    (
        ast,
        "trigger.source_dies_damage",
        "trigger.source_death_damage",
    )
}

#[cfg(test)]
pub(crate) mod tests;
