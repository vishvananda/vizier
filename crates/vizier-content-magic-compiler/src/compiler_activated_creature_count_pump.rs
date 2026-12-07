use crate::{
    AbilityAst, ActivationSpec, EffectDuration, EffectRecipient, EffectSpec, NumberExpr,
    NumberQuery, TargetSpecPredicate,
};

pub(crate) fn count_pump(
    activation: ActivationSpec,
    target: TargetSpecPredicate,
) -> (AbilityAst, &'static str, &'static str) {
    let count = NumberExpr::Extension(NumberQuery::ControlledCreatureCount);
    (
        crate::ability_spec::activated_effects(
            activation,
            vec![crate::ability_spec::one(target)],
            vec![EffectSpec::Pump {
                power: count,
                toughness: NumberExpr::Extension(NumberQuery::ControlledCreatureCount),
                recipient: EffectRecipient::Target,
            }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.target_pump",
        "continuous.pump_until_end_of_turn",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn controller_creature_count_pump_compiles() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "{1}, {T}: Target creature gets +1/+1 until end of turn for each creature you control.",
            "Creature",
        );
        let ability = &card.abilities[0];
        assert_eq!(ability.syntax_form, "activated.target_pump");
        assert_eq!(ability.mechanic_id, "continuous.pump_until_end_of_turn");
        let AbilityAst::ActivatedEffects {
            activation,
            targets,
            effects,
            duration,
            ..
        } = &ability.ast
        else {
            panic!("activated effects");
        };
        assert!(activation.taps_source);
        assert_eq!(targets.len(), 1);
        assert_eq!(*duration, Some(EffectDuration::UntilEndOfTurn));
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::Pump {
                power: NumberExpr::Extension(NumberQuery::ControlledCreatureCount),
                toughness: NumberExpr::Extension(NumberQuery::ControlledCreatureCount),
                recipient: EffectRecipient::Target,
            }]
        ));
    }
}
