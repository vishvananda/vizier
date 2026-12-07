fn assert_attachment_controller_target_round_trip() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000090f","name":"Typed Attached Controller Hunter","layout":"normal","mana_cost":"{W}","type_line":"Creature — Human Cleric","oracle_text":"{T}: Destroy target Aura attached to a creature you control.","power":"1","toughness":"1"}"#;
    let ruleset = default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(source, &ruleset).expect("compiled attached target");
    let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
    let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let loaded = load_cardpack(&artifact).expect("loaded artifact");

    assert!(loaded.catalog.abilities.iter().any(|ability| {
        matches!(
            ability.targets.first().map(|target| &target.predicate),
            Some(
                crate::TargetPredicate::PermanentAttachedToTypesByController {
                    controller: crate::TargetControllerRelation::SourceController,
                    ..
                }
            )
        )
    }));
    assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
}

fn assert_existing_conditional_color_target_round_trip() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000910","name":"Typed Hydroblast","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Choose one —\n• Counter target spell if it's red.\n• Destroy target permanent if it's red."}"#;
    let ruleset = default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(source, &ruleset).expect("compiled conditional color target");
    let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
    let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let loaded = load_cardpack(&artifact).expect("loaded artifact");

    assert!(matches!(
        loaded.catalog.abilities[0].targets[0].predicate,
        crate::TargetPredicate::SpellOrPermanentColorsConditional(ref colors)
            if colors == &[crate::ManaColor::Red]
    ));
    assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
}
