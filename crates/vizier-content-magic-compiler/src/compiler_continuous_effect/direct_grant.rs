use vizier_rules::Program;

use crate::{AbilitySpec, EffectSpec};

pub(super) fn contribution(spec: &AbilitySpec) -> Option<Program> {
    let ordinal = if let [
        EffectSpec::GiveAbility {
            granted_ability_ordinal,
            ..
        },
    ] = spec.effects.as_slice()
    {
        Some(*granted_ability_ordinal)
    } else {
        if spec
            .effects
            .iter()
            .filter(|effect| matches!(effect, EffectSpec::GiveAbility { .. }))
            .count()
            != 1
            || !spec.effects.iter().all(|effect| {
                matches!(
                    effect,
                    EffectSpec::GiveAbility { .. }
                        | EffectSpec::Primitive(
                            crate::EffectPrimitive::ChangeObjectCounters { .. }
                        )
                        | EffectSpec::ModifyRelatedObjects { .. }
                )
            })
        {
            return None;
        }
        spec.effects.iter().find_map(|effect| match effect {
            EffectSpec::GiveAbility {
                granted_ability_ordinal,
                ..
            } => Some(*granted_ability_ordinal),
            _ => None,
        })
    }?;
    Some(crate::compiler_static::targeted_grant_ability_program(
        ordinal, false,
    ))
}
