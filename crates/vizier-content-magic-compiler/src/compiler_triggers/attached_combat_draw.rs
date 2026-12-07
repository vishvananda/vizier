use crate::{AbilityAst, EffectRecipient, EffectSpec, TargetSpecPredicate, TriggerSubject};

pub(crate) fn optional_draw() -> (AbilityAst, &'static str, &'static str) {
    (
        super::damage_trigger_ast(
            TriggerSubject::AttachedCreatureCombatDamage,
            Some(TargetSpecPredicate::OpponentPlayer),
            EffectSpec::OptionalDraw {
                count: 1,
                recipient: EffectRecipient::AbilityController,
            },
        ),
        "trigger.attached_combat_damage_opponent_optional_draw",
        "trigger.attached_combat_damage_opponent_optional_draw",
    )
}

#[cfg(test)]
#[path = "attached_combat_draw_tests.rs"]
pub(crate) mod tests;
