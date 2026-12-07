use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
    ruleset_for_cards,
};

pub(crate) fn infect_oracle_forms_compile_render_and_keep_stable_keyword_tag() {
    let base = default_ruleset().unwrap();
    for (text, keywords, expected) in [
        ("Infect", "[\"Infect\"]", "Infect"),
        (
            "Infect (This creature deals damage to creatures in the form of -1/-1 counters and to players in the form of poison counters.)",
            "[\"Infect\"]",
            "Infect",
        ),
        (
            "Flying, infect",
            "[\"Flying\",\"Infect\"]",
            "Flying, Infect",
        ),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-000000009090","name":"Generic Infect Subject","layout":"normal","type_line":"Artifact Creature — Construct","oracle_text":"{text}","power":"2","toughness":"3","keywords":{keywords}}}"#
        );
        let compiled = compile_json_line(&source, &base).unwrap();
        assert!(
            compiled
                .card
                .keywords
                .iter()
                .any(|keyword| keyword == "Infect")
        );
        assert!(compiled.abilities.is_empty());
        let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
        let catalog = build_catalog(vec![compiled], &ruleset).unwrap();
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), expected);
    }
    let keyword = crate::GrantedKeyword::Infect;
    assert_eq!(keyword.runtime_tag(), 24);
    assert_eq!(
        crate::GrantedKeyword::from_runtime_tag(23),
        Some(crate::GrantedKeyword::Changeling)
    );
    assert_eq!(crate::GrantedKeyword::from_runtime_tag(24), Some(keyword));
    assert_eq!(
        crate::compiler_static::parse_granted_keyword("infect"),
        Some(keyword)
    );
}

pub(crate) fn infect_metadata_does_not_accept_a_near_miss() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000009091","name":"Generic Near Miss","layout":"normal","type_line":"Creature — Construct","oracle_text":"Infection","power":"2","toughness":"3","keywords":["Infect"]}"#;
    assert!(compile_json_line(source, &default_ruleset().unwrap()).is_err());
}
