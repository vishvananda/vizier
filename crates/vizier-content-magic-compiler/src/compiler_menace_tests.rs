use crate::{
    CoverageStatus, ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line,
    default_ruleset, ruleset_for_cards,
};

pub(crate) fn menace_oracle_forms_compile_and_render_as_a_keyword() {
    let base_ruleset = default_ruleset().expect("ruleset");
    for (oracle_text, keywords, expected) in [
        ("Menace", r#"["Menace"]"#, "Menace"),
        (
            "Menace (This creature can't be blocked except by two or more creatures.)",
            r#"["Menace"]"#,
            "Menace",
        ),
        ("Flying, menace", r#"["Flying","Menace"]"#, "Flying, Menace"),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-00000000e111","name":"Generic Menace Subject","layout":"normal","type_line":"Creature — Cat","oracle_text":"{oracle_text}","power":"2","toughness":"2","keywords":{keywords}}}"#
        );
        let compiled = compile_json_line(&source, &base_ruleset).expect("menace Oracle clause");
        assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
        assert!(
            compiled
                .card
                .keywords
                .iter()
                .any(|keyword| keyword == "Menace")
        );
        let ruleset = ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled))
            .expect("card ruleset");
        let catalog = build_catalog(vec![compiled], &ruleset).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).expect("rules text"), expected);
    }
}

pub(crate) fn a_similar_word_does_not_lower_to_menace() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000e112","name":"Generic Near Miss","layout":"normal","type_line":"Creature — Cat","oracle_text":"Menacing","power":"2","toughness":"2","keywords":["Menace"]}"#;
    assert!(compile_json_line(source, &default_ruleset().expect("ruleset")).is_err());
}
