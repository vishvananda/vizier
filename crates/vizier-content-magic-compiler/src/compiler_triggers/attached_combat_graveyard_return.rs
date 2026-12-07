//! Optional graveyard recovery when the enchanted creature deals combat damage.

use crate::{AbilityAst, EffectSpec, TargetSpecPredicate, TriggerSubject, ZoneMoveDestination};

pub(crate) fn returns_creature(
    predicate: TargetSpecPredicate,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut movement = crate::TargetMoveSpec::from(ZoneMoveDestination::OwnerHand);
    movement.optional = true;
    let mut ast = super::damage_trigger_ast(
        TriggerSubject::AttachedCreatureCombatDamage,
        Some(TargetSpecPredicate::Player),
        EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(movement)),
    );
    let AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    targets.push(crate::ability_spec::one(predicate));
    Some((
        ast,
        "trigger.attached_combat_damage_player_optional_graveyard_return",
        "trigger.attached_combat_damage_player_optional_graveyard_return",
    ))
}

#[cfg(test)]
#[path = "attached_combat_graveyard_return_tests.rs"]
pub(crate) mod tests;
