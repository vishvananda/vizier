//! Entry and bounded graveyard targets reuse the owned target-movement primitive.
use crate::{
    AbilityAst, AbilityZone, EffectPrimitive, EffectSpec, PermanentType, TargetSpecPredicate,
    ZoneMoveDestination,
};

pub(crate) fn return_up_to_two_creature_cards() -> (AbilityAst, &'static str, &'static str) {
    let mut target = crate::ability_spec::one(TargetSpecPredicate::SourceControllerZoneCards {
        zone: AbilityZone::Graveyard,
        card_types: vec![PermanentType::Creature],
    });
    target.minimum = 0;
    target.maximum = 2;
    (
        crate::ability_spec::spell_effects(
            vec![target],
            vec![EffectSpec::Primitive(EffectPrimitive::MoveTarget(
                ZoneMoveDestination::OwnerHand.into(),
            ))],
            None,
        ),
        "spell.move_up_to_two_graveyard_targets_owner_hand",
        "zone.move_two_targets_owner_hand",
    )
}

pub(crate) fn entry_return_trigger(
    (ast, _, mechanic): (AbilityAst, &'static str, &'static str),
    syntax: &'static str,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::SpellEffects(spell) = ast else {
        return None;
    };
    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(None, None, spell.effects);
    let AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    *targets = spell.targets;
    Some((ast, syntax, mechanic))
}

#[cfg(test)]
#[path = "compiler_zone_move_bounded_tests.rs"]
pub(crate) mod tests;
