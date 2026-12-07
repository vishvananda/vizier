//! Soulshift expands to the shared source-death trigger and optional targeted move.
use crate::{AbilityAst, AbilityZone, EffectSpec, TargetSpecPredicate, ZoneMoveDestination};

pub(crate) fn soulshift(maximum_mana_value: u32) -> (AbilityAst, &'static str, &'static str) {
    let mut movement = crate::TargetMoveSpec::from(ZoneMoveDestination::OwnerHand);
    movement.optional = true;
    let mut ast = super::source_death_trigger_ast(EffectSpec::Primitive(
        crate::EffectPrimitive::MoveTarget(movement),
    ));
    if let AbilityAst::TriggeredEffects { targets, .. } = &mut ast {
        targets.push(crate::ability_spec::one(
            TargetSpecPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
                zone: AbilityZone::Graveyard,
                card_types: crate::BoundedZoneCardTypes::Any,
                required_subtypes: vec!["Spirit".to_owned()],
                maximum_mana_value,
            },
        ));
    }
    (ast, "keyword.soulshift", "keyword.soulshift")
}

#[cfg(test)]
pub(crate) mod tests;
