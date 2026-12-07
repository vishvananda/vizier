use super::{
    static_define_power_toughness_program, static_grant_ability_program,
    static_power_toughness_program,
};
use crate::EffectSpec;
use vizier_rules::Program;

pub(super) fn lower_conditional_static_effect(
    effect: &EffectSpec,
) -> std::ops::ControlFlow<Option<Program>> {
    if let Some(program) = crate::compiler_source_count_condition::lower_static(effect) {
        return std::ops::ControlFlow::Break(Some(program));
    }
    let EffectSpec::Conditional {
        condition,
        effect,
        otherwise: None,
    } = effect
    else {
        return std::ops::ControlFlow::Continue(());
    };
    if !condition.is_permanent_set()
        && !condition.is_source_controller_turn()
        && !matches!(
            condition,
            crate::EffectCondition::ChosenColorIsUniqueMostCommonNontokenColor
        )
    {
        return std::ops::ControlFlow::Break(None);
    }
    std::ops::ControlFlow::Break(match effect.as_ref() {
        EffectSpec::StaticPowerToughness {
            power,
            toughness,
            keyword,
            ..
        } => Some(static_power_toughness_program(*power, *toughness, *keyword)),
        EffectSpec::StaticGrantAbility {
            granted_ability_ordinal,
            ..
        } => Some(static_grant_ability_program(*granted_ability_ordinal)),
        EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics {
            definitions:
                crate::CharacteristicValues {
                    values: [power, toughness],
                    keys: std::marker::PhantomData,
                },
        }) => Some(static_define_power_toughness_program(
            power.as_ref(),
            toughness.as_ref(),
        )),
        EffectSpec::StaticSelectedPermanentEffects { effects, .. } => Some(
            crate::compiler_static_selected::static_selected_permanent_effects_program(effects),
        ),
        EffectSpec::StaticAnimateBasicLand {
            power,
            toughness,
            color,
            ..
        } if matches!(
            condition,
            crate::EffectCondition::SourceCounterCountAtLeast { .. }
                | crate::EffectCondition::SourceCounterCountExact { .. }
        ) =>
        {
            Some(super::static_animate_basic_land_program(
                *power, *toughness, *color,
            ))
        }
        _ => None,
    })
}
