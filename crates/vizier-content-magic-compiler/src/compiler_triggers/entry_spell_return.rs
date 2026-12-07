//! Entry recovery composes the existing source trigger and shared target movement.
use crate::{AbilityAst, EffectPrimitive, EffectSpec, ZoneMoveDestination};

pub(crate) fn move_target_to_owner_hand(target: crate::TargetSpec) -> AbilityAst {
    let mut ast = super::source_entry_trigger_ast(
        None,
        None,
        vec![EffectSpec::Primitive(EffectPrimitive::MoveTarget(
            ZoneMoveDestination::OwnerHand.into(),
        ))],
    );
    if let AbilityAst::TriggeredEffects { targets, .. } = &mut ast {
        targets.push(target);
    }
    ast
}

#[cfg(test)]
pub(crate) mod tests;
