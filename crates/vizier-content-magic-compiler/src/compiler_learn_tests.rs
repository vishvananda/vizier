pub(crate) fn learn_compiles_and_renders_without_card_identity() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (kind, text) in [
        ("Sorcery", "Learn."),
        ("Instant", "Draw a card.\nLearn."),
        ("Sorcery", "You gain 4 life.\nLearn."),
        ("Creature", "When this creature enters, learn."),
        ("Creature", "Flying\nWhen this creature dies, learn."),
        ("Artifact", "When this artifact enters, learn."),
    ] {
        let mut source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000ae01", "name":"Generic Learning Subject", "layout":"normal", "type_line":kind, "oracle_text":text, "keywords":["Learn"]});
        if text.starts_with("Flying") {
            source["keywords"] = serde_json::json!(["Flying", "Learn"]);
        }
        if kind == "Creature" {
            source["power"] = "2".into();
            source["toughness"] = "2".into();
        }
        let compiled = crate::compile_json_line(&source.to_string(), &ruleset).expect("Oracle");
        assert!(
            compiled
                .abilities
                .iter()
                .any(|a| vizier_content_magic::decode_learn(&a.program))
        );
        if kind == "Instant" || kind == "Sorcery" {
            assert_eq!(compiled.abilities.len(), 1, "one spell program");
        }
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("draft");
        let bytes =
            crate::compile_cardpack_artifact(&source.to_string(), &evidence).expect("encode");
        let loaded = crate::load_cardpack(&bytes).expect("decode");
        assert_eq!(crate::encode_cardpack(&loaded).expect("reencode"), bytes);
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("link");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        crate::catalog_ability_shapes(&catalog).expect("typed shapes");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).expect("text"), text);
    }
}

pub(crate) fn assert_foundation() {
    learn_compiles_and_renders_without_card_identity();
    assert_learn_composes_targeted_spells();
}

pub(crate) fn assert_learn_composes_targeted_spells() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for text in [
        "Put a +1/+1 counter on target creature.\nLearn.",
        "Target creature gets +3/+1 and gains trample until end of turn.\nLearn.",
        "Target creature gets -4/-0 until end of turn.\nLearn.",
        "Generic Learning Subject deals 3 damage to any target.\nLearn.",
        "Tap up to two target creatures.\nLearn.",
        "Target player draws a card.\nLearn.",
    ] {
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000ae02",
            "name":"Generic Learning Subject",
            "layout":"normal",
            "type_line":"Sorcery",
            "oracle_text":text,
            "keywords":["Learn"]
        });
        let compiled = crate::compile_json_line(&source.to_string(), &ruleset).expect("Oracle");
        assert_eq!(compiled.abilities.len(), 1, "one composed spell: {text}");
        let program = &compiled.abilities[0].program;
        assert!(
            vizier_content_magic::decode_learn_suffix(program).is_some(),
            "canonical Learn suffix: {text}"
        );
        assert!(
            program
                .required_capabilities
                .contains(&vizier_rules::Capability::CoreAction(
                    vizier_rules::ActionKind::LearnLesson
                ))
        );

        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("draft");
        let bytes =
            crate::compile_cardpack_artifact(&source.to_string(), &evidence).expect("encode");
        let loaded = crate::load_cardpack(&bytes).expect("decode");
        assert_eq!(crate::encode_cardpack(&loaded).expect("reencode"), bytes);
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("link");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        crate::catalog_ability_shapes(&catalog).expect("typed shapes");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).expect("text"), text);
        if text.starts_with("Target player") {
            let mut catalog = catalog;
            let id = catalog.abilities[0]
                .programs
                .resolution
                .expect("resolution");
            let program = &mut catalog.programs[usize::try_from(id.index()).expect("index")];
            let primary = vizier_content_magic::decode_learn_suffix(program).expect("suffix");
            let start = primary.operations.len() - 1;
            let vizier_rules::Operation::Select { out, .. } = program.operations[start] else {
                panic!("Learn options");
            };
            let invalid = vizier_content_magic::learn_program_with_controller_at(
                program.kind,
                None,
                program.parameters[0],
                out.index - 1,
            )
            .expect("target-player Learn suffix");
            program.operations.truncate(start);
            program.operations.extend(invalid.operations);
            assert!(
                !crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                    .render_card(catalog.cards[0].id)
                    .is_complete(),
                "Learning for the target player must not render as controller Learn"
            );
        }
    }
}
