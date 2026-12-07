//! Simple chosen-X damage uses the existing numeric damage and life-gain IR.
use crate::ability_spec::{EffectRecipient, EffectSpec, one, spell_effects};
use crate::{AbilityAst, NumberExpr, NumberVariable, TargetSpecPredicate};

pub(crate) fn chosen_x_damage(gains_life: bool) -> (AbilityAst, &'static str, &'static str) {
    let mut effects = vec![EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
        kind: (),
        amount: NumberExpr::Variable(NumberVariable::ChosenX),
        recipient: EffectRecipient::Target,
    })];
    if gains_life {
        effects.push(EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
            amount: NumberExpr::Variable(NumberVariable::ChosenX),
            recipient: EffectRecipient::AbilityController,
        }));
    }
    (
        spell_effects(vec![one(TargetSpecPredicate::Any)], effects, None),
        if gains_life {
            "spell.ordered_effects"
        } else {
            "spell.targeted_damage"
        },
        if gains_life {
            "damage.targeted_and_controller_life_gain"
        } else {
            "damage.targeted_numeric"
        },
    )
}

#[cfg(test)]
#[path = "compiler_numeric_effect_chosen_x_tests.rs"]
pub(crate) mod tests;
