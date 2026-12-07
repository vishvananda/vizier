//! The combat-damage return uses the ordinary move action with a typed mutate filter.
use crate::{AbilityAst, EffectSpec, TargetSpecPredicate, TriggerSubject, ZoneMoveDestination};

pub(crate) fn combat_damage_return() -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut ast = super::damage_trigger_ast(
        TriggerSubject::SourceCombatDamage,
        Some(TargetSpecPredicate::Player),
        EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(
            ZoneMoveDestination::OwnerHand.into(),
        )),
    );
    let AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    targets.push(crate::ability_spec::one(
        TargetSpecPredicate::SourceControllerGraveyardCreatureWithMutate,
    ));
    Some((
        ast,
        "trigger.combat_damage_return_creature_with_mutate",
        "trigger.combat_damage_return_creature_with_mutate",
    ))
}
