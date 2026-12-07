#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectDuration, EffectRecipient, EffectSpec, NumberExpr};

    pub(crate) fn tapped_attached_source_pumps_the_enchanted_creature() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "Enchant creature\n{T}: Enchanted creature gets +2/-2 until end of turn.",
            "Enchantment — Aura",
        );

        let AbilityAst::ActivatedEffects {
            activation,
            effects,
            duration,
            ..
        } = &card
            .abilities
            .iter()
            .find(|ability| ability.spec.activation.is_some())
            .expect("activated attached pump")
            .ast
        else {
            panic!("activated effects");
        };
        assert!(activation.taps_source);
        assert_eq!(
            effects.as_slice(),
            [EffectSpec::Pump {
                power: NumberExpr::Constant(2),
                toughness: NumberExpr::Constant(-2),
                recipient: EffectRecipient::AttachedObject,
            }]
        );
        assert_eq!(*duration, Some(EffectDuration::UntilEndOfTurn));
    }
}
