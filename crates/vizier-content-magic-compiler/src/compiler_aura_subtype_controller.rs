#[cfg(test)]
pub(super) fn assert_packet_contracts() {
    tests::enchant_mountain_you_control_compiles_with_subtype_and_controller_filter();
}

#[cfg(test)]
mod tests {
    use crate::TargetSpecPredicate;

    pub(super) fn enchant_mountain_you_control_compiles_with_subtype_and_controller_filter() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000925","name":"Generic Mountain Aura","layout":"normal","mana_cost":"{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant Mountain you control\nWhen this Aura enters, exile target creature an opponent controls until this Aura leaves the battlefield.","colors":["W"],"keywords":["Enchant"]}"#;
        let compiled = {
            use crate::TargetSpecPredicateInput as Input;
            use vizier_rules::ObjectPredicate;
            let card = crate::compile_json_line(source, &ruleset).expect("Mountain Aura");
            let [host] = card.abilities[0].spec.targets.as_slice() else {
                panic!("one host")
            };
            let TargetSpecPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: ObjectPredicate::All(tests),
                inputs,
            } = &host.predicate
            else {
                panic!("enchant a Mountain you control")
            };
            assert_eq!(inputs.len(), 2);
            assert_eq!(tests.len(), 2);
            let index =
                |value| u16::try_from(inputs.iter().position(|i| *i == value).unwrap()).unwrap();
            assert!(
                tests.contains(&ObjectPredicate::Subtype(index(Input::Subtype(
                    "Mountain".to_owned()
                ))))
            );
            assert!(tests.contains(&ObjectPredicate::ControlledBy(index(Input::Controller))));
            assert_eq!((host.minimum, host.maximum), (1, 1));
            card
        };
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
