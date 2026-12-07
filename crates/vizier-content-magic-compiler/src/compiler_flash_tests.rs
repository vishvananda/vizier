use crate::{
    CoverageStatus, ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line,
    default_ruleset, ruleset_for_cards,
};

pub(crate) fn flash_oracle_keyword_compiles_in_plain_reminder_and_compound_forms() {
    let ruleset = default_ruleset().expect("ruleset");
    for (oracle_text, keywords) in [
        ("Flash", r#"["Flash"]"#),
        (
            "Flash (You may cast this spell any time you could cast an instant.)",
            r#"["Flash"]"#,
        ),
        ("Flash, flying", r#"["Flash","Flying"]"#),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-00000000f010","name":"Generic Flash Subject","layout":"normal","type_line":"Creature — Cat","oracle_text":"{oracle_text}","power":"2","toughness":"2","keywords":{keywords}}}"#
        );
        let compiled = compile_json_line(&source, &ruleset).expect("flash Oracle clause");
        assert_eq!(
            compiled.card.keywords.first().map(String::as_str),
            Some("Flash")
        );
        assert!(compiled.abilities.is_empty());
    }
}

pub(crate) fn flash_like_word_is_not_the_keyword() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000f011","name":"Generic Near Miss","layout":"normal","type_line":"Creature — Cat","oracle_text":"Flashy","power":"2","toughness":"2","keywords":["Flash"]}"#;
    assert!(compile_json_line(source, &ruleset).is_err());
}

pub(crate) fn assert_flash_and_first_strike_compile_and_render_from_oracle() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000009984","name":"Flash First Striker","layout":"normal","mana_cost":"{2}{W}","type_line":"Creature — Human Knight","oracle_text":"Flash (You may cast this spell any time you could cast an instant.)\nFirst strike (This creature deals combat damage before creatures without first strike.)","power":"2","toughness":"2","keywords":["Flash","First strike"]}"#;
    let base_ruleset = default_ruleset().expect("ruleset");
    let card = compile_json_line(source, &base_ruleset).expect("compile flash creature");
    assert_eq!(card.coverage.status, CoverageStatus::Parsed);
    assert_eq!(card.card.keywords, ["Flash", "First strike"]);

    let ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&card)).expect("card ruleset");
    let catalog = build_catalog(vec![card], &ruleset).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        "Flash, First strike"
    );
}
