//! Fixed targeted damage and its optional controller-damage rider.
use crate::ability_spec::spell_effects;
use crate::{AbilityAst, EffectRecipient, EffectSpec, NumberExpr, TargetSpecPredicate};

pub(crate) fn targeted_damage(
    amount: i64,
    target: TargetSpecPredicate,
    source_controller_damage: Option<i64>,
) -> (AbilityAst, &'static str, &'static str) {
    let attacked_player_target = matches!(&target, TargetSpecPredicate::PlayerAttackedThisTurn);
    let mut effects = vec![EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
        kind: (),
        amount: NumberExpr::Constant(amount),
        recipient: EffectRecipient::Target,
    })];
    if let Some(controller_amount) = source_controller_damage {
        effects.push(EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Constant(controller_amount),
            recipient: EffectRecipient::AbilityController,
        }));
    }
    (
        spell_effects(vec![crate::ability_spec::one(target)], effects, None),
        if source_controller_damage.is_some() {
            "spell.targeted_and_controller_damage"
        } else {
            "spell.targeted_damage"
        },
        if source_controller_damage.is_some() {
            if attacked_player_target {
                "damage.targeted_attacked_player_and_controller_numeric"
            } else {
                "damage.targeted_and_controller_numeric"
            }
        } else {
            "damage.targeted_numeric"
        },
    )
}
