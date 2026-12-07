use std::collections::BTreeSet;

use crate::{
    AbilityAst, ActivationSpec, EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword,
    ModeChoiceSpec, ModeSpec, NumberExpr,
};

pub(crate) fn source_keyword_choice(
    activation: ActivationSpec,
    power: i64,
    toughness: i64,
    keywords: Vec<GrantedKeyword>,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let unique = keywords.iter().copied().collect::<BTreeSet<_>>();
    (keywords.len() >= 2 && keywords.len() == unique.len()).then_some(())?;
    let modes = keywords
        .into_iter()
        .map(|keyword| ModeSpec {
            targets: Vec::new(),
            effects: vec![
                EffectSpec::Pump {
                    power: NumberExpr::Constant(power),
                    toughness: NumberExpr::Constant(toughness),
                    recipient: EffectRecipient::Source,
                },
                EffectSpec::GrantKeyword {
                    keyword,
                    recipient: EffectRecipient::Source,
                },
            ],
            duration: Some(EffectDuration::UntilEndOfTurn),
        })
        .collect::<Vec<_>>();
    let effects = modes.first()?.effects.clone();
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: Vec::new(),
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
                modes,
            }),
            effects,
            duration: Some(EffectDuration::UntilEndOfTurn),
        },
        "activated.self_pump_and_keyword_choice_until_end_of_turn",
        "continuous.self_power_toughness_and_keyword_choice_until_end_of_turn",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_keyword_choice_compiles_without_card_identity() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "{0}: This creature gets -1/-1 and gains your choice of banding, flying, first strike, or trample until end of turn.",
            "Creature",
        );
        let AbilityAst::ActivatedEffects {
            mode_choice: Some(choice),
            ..
        } = &card.abilities[0].ast
        else {
            panic!("activated mode choice")
        };
        assert!(choice.extension.choose_on_resolution);
        assert_eq!((choice.minimum, choice.maximum), (1, 1));
        assert_eq!(choice.modes.len(), 4);
        assert_eq!(
            choice
                .modes
                .iter()
                .filter_map(|mode| match mode.effects.as_slice() {
                    [
                        EffectSpec::Pump {
                            power: NumberExpr::Constant(-1),
                            toughness: NumberExpr::Constant(-1),
                            recipient: EffectRecipient::Source,
                        },
                        EffectSpec::GrantKeyword { keyword, .. },
                    ] => {
                        Some(*keyword)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>(),
            vec![
                crate::GrantedKeyword::Banding,
                crate::GrantedKeyword::Flying,
                crate::GrantedKeyword::FirstStrike,
                crate::GrantedKeyword::Trample,
            ]
        );
    }
}
