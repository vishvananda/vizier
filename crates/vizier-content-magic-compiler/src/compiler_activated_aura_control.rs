use crate::{
    AbilityAst, ActivationSpec, AdditionalCostSpec, EffectDuration, EffectPlayer, EffectRecipient,
    EffectSpec, PermanentType, TargetSpecPredicate,
};

pub(crate) fn temporary_control(
    activation: ActivationSpec,
    additional_costs: Vec<AdditionalCostSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: vec![crate::ability_spec::one(
                TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
            )],
            mode_choice: None,
            effects: vec![EffectSpec::SetController {
                recipient: EffectRecipient::Target,
                controller: EffectPlayer::AbilityController,
            }],
            duration: Some(EffectDuration::UntilEndOfTurn),
        },
        "activated.attached_land_temporary_control",
        "continuous.temporary_control",
    )
}

#[cfg(test)]
pub(crate) fn assert_packet_contracts() {
    tests::chamber_of_manipulation_compiles_with_its_attached_land_ability();
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityAst, AdditionalCostExtension, AdditionalCostSpec, EffectDuration, EffectSpec,
        PermanentType, TargetSpecPredicate,
    };

    pub(crate) fn chamber_of_manipulation_compiles_with_its_attached_land_ability() {
        let source = r#"{"oracle_id":"010e0d5c-e751-4f67-b305-8a598cc1f0de","name":"Chamber of Manipulation","layout":"normal","mana_cost":"{2}{U}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nEnchanted land has \"{T}, Discard a card: Gain control of target creature until end of turn.\"","keywords":["Enchant"]}"#;
        let compiled =
            crate::compile_json_line(source, &crate::default_ruleset().expect("default ruleset"))
                .expect("Chamber of Manipulation");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let artifact = crate::compile_cardpack_artifact(source, &evidence).expect("cardpack");
        let pack = crate::load_cardpack(&artifact).expect("decode");
        assert_eq!(crate::encode_cardpack(&pack).expect("encode"), artifact);
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let input: serde_json::Value = serde_json::from_str(source).unwrap();
        assert_eq!(
            report.plain_text(&pack.catalog).unwrap(),
            input["oracle_text"].as_str().unwrap()
        );
        assert_eq!(compiled.abilities.len(), 3);
        assert!(compiled.abilities.iter().any(|ability| matches!(
            &ability.ast,
            AbilityAst::ActivatedEffects { activation, additional_costs, targets, effects, duration, .. }
                if activation.taps_source
                && additional_costs == &[AdditionalCostSpec::Extension(AdditionalCostExtension::DiscardChosenCard)]
                && targets[0].predicate == TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
                && *duration == Some(EffectDuration::UntilEndOfTurn)
                && effects == &[EffectSpec::SetController {
                    recipient: crate::EffectRecipient::Target,
                    controller: crate::EffectPlayer::AbilityController,
                }]
        )));
    }
}
