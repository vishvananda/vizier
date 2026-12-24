//! A host's death returns its Aura, attached if an enchantable creature exists.
use crate::{AbilityAst, EffectSpec, TriggerControllerScope};

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
            followup:
                Some(crate::SourceMovementFollowup::AttachOrBecomeNonAura {
                    granted_ability_ordinal,
                    ..
                }),
            ..
        })),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(vizier_content_magic::aura_reincarnation::program(
        *granted_ability_ordinal,
    ))
}

pub(crate) fn prepare(
    ast: &mut AbilityAst,
    index: usize,
) -> Option<(u32, AbilityAst, &'static str, &'static str)> {
    let AbilityAst::TriggeredEffects { effects, .. } = ast else {
        return None;
    };
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
            followup:
                Some(crate::SourceMovementFollowup::AttachOrBecomeNonAura {
                    upkeep_damage,
                    granted_ability_ordinal,
                }),
            ..
        })),
    ] = effects.as_mut_slice()
    else {
        return None;
    };
    *granted_ability_ordinal = u32::MAX.checked_sub(u32::try_from(index).ok()?)?;
    Some((
        *granted_ability_ordinal,
        crate::ability_spec::step_trigger_ast(
            crate::TriggerStep::Upkeep,
            TriggerControllerScope::ChosenPlayer,
            crate::SourceTapCondition::Any,
            EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::DealDamage {
                    player: crate::TriggerPlayer::ActivePlayer,
                    amount: *upkeep_damage,
                },
            },
        ),
        "internal.chosen_player_upkeep_damage",
        "internal.chosen_player_upkeep_damage",
    ))
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
        followup:
            Some(crate::SourceMovementFollowup::AttachOrBecomeNonAura {
                upkeep_damage,
                granted_ability_ordinal,
            }),
        ..
    })) = effect
    else {
        return false;
    };
    hash.bytes(b"aura-reincarnation-v1");
    hash.i64(*upkeep_damage);
    hash.u32(*granted_ability_ordinal);
    true
}

#[cfg(test)]
#[path = "compiler_aura_reincarnation_tests.rs"]
pub(crate) mod tests;

pub(crate) fn is_effect(effect: &EffectSpec) -> bool {
    matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
            object: crate::SourceMovementObject::Source,
            optional: false,
            destination: crate::ZoneMoveDestination::SourceControllerBattlefield,
            followup: Some(crate::SourceMovementFollowup::AttachOrBecomeNonAura { .. }),
        }))
    )
}
