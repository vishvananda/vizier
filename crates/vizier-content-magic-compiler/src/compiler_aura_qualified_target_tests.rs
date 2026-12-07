use crate::{PermanentType, TargetSpecControllerRelation, TargetSpecPredicate};

pub(crate) fn qualified_aura_targets_compile_render_and_preserve_each_filter() {
    let rules = crate::default_ruleset().expect("ruleset");
    for (oracle_text, expected_types, expected_supertypes, expected_controller) in [
        (
            "Enchant basic land you control",
            vec![PermanentType::Land],
            vec!["Basic".to_owned()],
            TargetSpecControllerRelation::SourceController,
        ),
        (
            "Enchant artifact creature",
            vec![PermanentType::Artifact, PermanentType::Creature],
            Vec::new(),
            TargetSpecControllerRelation::Any,
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000001201",
            "name": "Generic Qualified Aura",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": oracle_text,
            "keywords": ["Enchant"]
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let compiled = crate::compile_oracle_fixture(&source, &rules)
            .unwrap_or_else(|failure| panic!("compile {oracle_text}: {:#?}", failure.diagnostics));
        assert!(matches!(
            compiled.abilities[0].spec.targets.as_slice(),
            [target]
                if matches!(
                    &target.predicate,
                    TargetSpecPredicate::PermanentCharacteristics {
                        required_types,
                        required_supertypes,
                        controller,
                        ..
                    } if required_types == &expected_types
                        && required_supertypes == &expected_supertypes
                        && *controller == expected_controller
                )
        ));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
            .expect("link Aura ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("build catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("plain text"),
            oracle_text
        );
    }
}
