use crate::{AbilityAst, EffectDuration, EffectRecipient, EffectSpec, TargetSpecPredicate};

pub(crate) fn source_toughness_from_combatant(
    activation: crate::ActivationSpec,
    offset: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::activated_effects(
            activation,
            vec![crate::ability_spec::one(
                TargetSpecPredicate::CreatureBlockingOrBlockedBySource,
            )],
            vec![EffectSpec::Primitive(
                crate::EffectPrimitive::SetBaseCharacteristics {
                    value: crate::BasePowerToughnessValue::TargetPowerPlus(offset),
                    recipient: EffectRecipient::Source,
                },
            )],
            Some(EffectDuration::Permanent),
        ),
        "activated.effects",
        "continuous.set_base_toughness_to_target_power",
    )
}
