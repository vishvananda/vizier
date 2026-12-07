use vizier_rules::Program;

use crate::{EffectSpec, MassDamageSelector};

pub(super) fn lower_conditional_mass_damage(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Conditional {
            condition: crate::EffectCondition::SourceControllerControlsSnowSwamp,
            effect,
            otherwise: Some(otherwise),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if !spec.targets.is_empty() {
        return None;
    }
    let (
        EffectSpec::Primitive(crate::EffectPrimitive::MassDamage {
            opponents_only: false,
            exclude_source: false,
            amount: normal_amount,
            permanent_types,
            required_subtypes,
            excluded_subtypes,
            keyword,
            attacking,
            players,
        }),
        EffectSpec::Primitive(crate::EffectPrimitive::MassDamage {
            opponents_only: false,
            exclude_source: false,
            amount: upgraded_amount,
            permanent_types: upgraded_types,
            required_subtypes: upgraded_subtypes,
            excluded_subtypes: upgraded_excluded_subtypes,
            keyword: upgraded_keyword,
            attacking: upgraded_attacking,
            players: upgraded_players,
        }),
    ) = (otherwise.as_ref(), effect.as_ref())
    else {
        return None;
    };
    (permanent_types == upgraded_types
        && required_subtypes == upgraded_subtypes
        && excluded_subtypes == upgraded_excluded_subtypes
        && keyword == upgraded_keyword
        && attacking == upgraded_attacking
        && players == upgraded_players)
        .then(|| {
            crate::compiler_numeric::conditional_mass_damage(
                normal_amount,
                upgraded_amount,
                &MassDamageSelector {
                    permanent_types: permanent_types.clone(),
                    required_subtypes: required_subtypes.clone(),
                    excluded_subtypes: excluded_subtypes.clone(),
                    keyword: *keyword,
                    attacking: *attacking,
                    players: *players,
                },
            )
        })
}
