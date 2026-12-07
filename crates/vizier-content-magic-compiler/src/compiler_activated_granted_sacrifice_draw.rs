use crate::{
    AbilityAst, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr,
    ability_spec::activated_effects,
};

pub(crate) fn sacrifice_and_draw(
    activation: crate::ActivationSpec,
    costs: Vec<crate::AdditionalCostSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    let mut ast = activated_effects(
        activation,
        Vec::new(),
        vec![
            EffectSpec::SacrificeBoundObject,
            EffectSpec::Primitive(EffectPrimitive::Draw {
                count: NumberExpr::Constant(1),
                recipient: EffectRecipient::GrantingSourceController,
            }),
        ],
        None,
    );
    let AbilityAst::ActivatedEffects {
        additional_costs, ..
    } = &mut ast
    else {
        unreachable!("activated effects builder");
    };
    *additional_costs = costs;
    (
        ast,
        "activated.granting_source_controller_sacrifices_source_and_draws",
        "zone.sacrifice_granting_source_then_draw",
    )
}

#[cfg(test)]
pub(crate) fn assert_packet_contracts() {
    tests::hold_for_ransom_compiles_its_combined_aura_text();
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr};

    pub(crate) fn hold_for_ransom_compiles_its_combined_aura_text() {
        let source = r#"{"oracle_id":"0c9336c0-c0ec-4fb4-af7c-a7766265e927","name":"Hold for Ransom","layout":"normal","mana_cost":"{1}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature can't attack or block and has \"{7}: Hold for Ransom's controller sacrifices it and draws a card. Activate only as a sorcery.\"","keywords":["Enchant"]}"#;
        let compiled =
            crate::compile_json_line(source, &crate::default_ruleset().expect("default ruleset"))
                .expect("Hold for Ransom");
        assert!(compiled.abilities.iter().any(|ability| matches!(
            &ability.ast,
            AbilityAst::ActivatedEffects { activation, effects, .. }
                if activation.timing == crate::ActivationTiming::Sorcery
                && effects == &[
                    EffectSpec::SacrificeBoundObject,
                    EffectSpec::Primitive(EffectPrimitive::Draw {
                        count: NumberExpr::Constant(1),
                        recipient: EffectRecipient::GrantingSourceController,
                    }),
                ]
        )));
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
    }
}
