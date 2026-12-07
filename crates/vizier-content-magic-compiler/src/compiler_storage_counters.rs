use crate::{AbilityAst, ManaCostExpr};

pub(super) fn counters_to_mana(
    counter: crate::CounterKind,
    color: crate::ManaColor,
    adds_base: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let mut activation = crate::ability_spec::ordinary_activation(
        ManaCostExpr {
            symbols: Vec::new(),
        },
        true,
    );
    activation.mana_ability = true;
    activation.resolution_payment = Some(Box::new(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::SourceCounters {
            counter,
            amount: crate::ResolutionNumberExpression::ResolutionVariable { variable: 0 },
        },
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    }));
    (
        crate::ability_spec::activated_effects(
            activation,
            Vec::new(),
            vec![crate::EffectSpec::Primitive(
                crate::EffectPrimitive::ProduceResources {
                    choices: crate::ability_spec::repeated_mana_outputs(&[color], 1),
                    recipient: crate::ResourceRecipient::ActivatingPlayer,
                    stored_kind: None,
                    dynamic_count: Some(if adds_base {
                        crate::ResolutionNumberExpression::ActivationVariable { variable: 0 }
                    } else {
                        crate::ResolutionNumberExpression::ResolutionVariable { variable: 0 }
                    }),
                    validation: false,
                },
            )],
            None,
        ),
        if adds_base {
            "activated.remove_source_counters_add_base_and_mana"
        } else {
            "activated.remove_source_counters_add_mana"
        },
        if adds_base {
            "mana.add_base_and_variable_source_counter"
        } else {
            "mana.add_for_removed_source_counters"
        },
    )
}
