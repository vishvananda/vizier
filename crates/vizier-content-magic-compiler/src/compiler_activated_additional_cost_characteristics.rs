use crate::{
    AbilityAst, ActivationSpec, AdditionalCostExtension, AdditionalCostSpec, EffectRecipient,
    EffectSpec, ModeChoiceSpec, ModeSpec, PermanentType, TargetSpecPredicate,
};

pub(crate) fn discard_counter_choice(
    activation: ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    let target = crate::ability_spec::one(TargetSpecPredicate::PermanentTypes(vec![
        PermanentType::Creature,
    ]));
    let first = EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
        optional: false,
        counter: Some(crate::CounterKind::PlusZeroPlusOne),
        amount: crate::CounterChangeAmount::Fixed(1),
        recipient: EffectRecipient::Target,
    });
    let second = EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
        optional: false,
        counter: Some(crate::CounterKind::PlusOnePlusZero),
        amount: crate::CounterChangeAmount::Fixed(1),
        recipient: EffectRecipient::Target,
    });
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: vec![AdditionalCostSpec::Extension(
                AdditionalCostExtension::DiscardChosenCard,
            )],
            targets: vec![target.clone()],
            mode_choice: Some(ModeChoiceSpec {
                allow_repetition: false,
                extension: crate::ModeChoiceExtension {
                    choose_on_resolution: true,
                    commander_both: false,
                    spree_costs: Vec::new(),
                    awaken: None,
                    cleave: None,
                    overload: None,
                    escalate: None,
                    entwine: None,
                },
                minimum: 1,
                maximum: 1,
                modes: vec![
                    ModeSpec {
                        targets: vec![target.clone()],
                        effects: vec![first.clone()],
                        duration: None,
                    },
                    ModeSpec {
                        targets: vec![target],
                        effects: vec![second],
                        duration: None,
                    },
                ],
            }),
            effects: vec![first],
            duration: None,
        },
        "activated.additional_discard_counter_choice",
        "counter.change_target_choice",
    )
}
