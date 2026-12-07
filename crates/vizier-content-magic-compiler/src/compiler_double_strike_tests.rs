use crate::{
    CoverageStatus, ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line,
    default_ruleset, ruleset_for_cards,
};

pub(crate) fn double_strike_oracle_keyword_compiles_and_roundtrips_as_printed() {
    let base = default_ruleset().expect("ruleset");
    for text in [
        "Double strike",
        "Double strike (This creature deals both first-strike and regular combat damage.)",
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-00000000d501","name":"Generic Double Striker","layout":"normal","type_line":"Creature — Warrior","oracle_text":"{text}","power":"2","toughness":"2","keywords":["Double strike"]}}"#
        );
        let compiled = compile_json_line(&source, &base).expect("double strike Oracle text");
        assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
        assert_eq!(compiled.card.keywords, ["Double strike"]);
        assert!(compiled.abilities.is_empty());
        let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("ruleset");
        let catalog = build_catalog(vec![compiled], &ruleset).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rules text"),
            "Double strike"
        );
    }
}

pub(crate) fn double_strike_near_miss_is_not_admitted_as_the_keyword() {
    let base = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d502","name":"Generic Near Miss","layout":"normal","type_line":"Creature — Warrior","oracle_text":"Double strikes","power":"2","toughness":"2","keywords":["Double strike"]}"#;
    assert!(compile_json_line(source, &base).is_err());
}
