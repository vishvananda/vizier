#[cfg(test)]
pub(super) fn assert_packet_contracts() {
    tests::enchant_mountain_you_control_compiles_with_subtype_and_controller_filter();
}

#[cfg(test)]
mod tests {
    use crate::{EffectSpec, TargetSpecPredicate};

    pub(super) fn enchant_mountain_you_control_compiles_with_subtype_and_controller_filter() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000925","name":"Generic Mountain Aura","layout":"normal","mana_cost":"{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant Mountain you control\nWhen this Aura enters, exile target creature an opponent controls until this Aura leaves the battlefield.","colors":["W"],"keywords":["Enchant"]}"#;
        let compiled = crate::compile_json_line(source, &ruleset).expect("Mountain Aura");

        assert!(matches!(
            compiled.abilities[0].spec.targets.as_slice(),
            [target]
                if matches!(
                    &target.predicate,
                    TargetSpecPredicate::PermanentCharacteristics {
                        required_types,
                        required_subtypes,
                        controller: crate::TargetSpecControllerRelation::SourceController,
                        ..
                    } if required_types.is_empty() && required_subtypes == &["Mountain"]
                )
        ));
        assert_eq!(
            compiled.abilities[0].spec.effects,
            [EffectSpec::AuraAttachment]
        );
        let evidence = crate::draft_evidence(&[compiled]).expect("draft evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("load artifact");
        assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&loaded.catalog).expect("rules text"),
            "Enchant Mountain you control\nWhen this Aura enters, exile target creature an opponent controls until this Aura leaves the battlefield."
        );
    }
}
