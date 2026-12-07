use crate::{
    ManaColor, ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line,
    default_ruleset, ruleset_for_cards,
};

pub(crate) fn devoid_plain_and_reminder_clauses_define_color_without_changing_identity() {
    let ruleset = default_ruleset().expect("ruleset");
    for oracle_text in ["Devoid", "Devoid (This card has no color.)"] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-00000000d114","name":"Generic Devoid Creature","layout":"normal","mana_cost":"{{2}}{{R}}","type_line":"Creature — Eldrazi","oracle_text":{},"power":"2","toughness":"2","keywords":["Devoid"]}}"#,
            serde_json::to_string(oracle_text).expect("JSON text"),
        );
        let compiled = compile_json_line(&source, &ruleset).expect("devoid compiles");
        assert_eq!(compiled.card.faces[0].colors, None);
        assert_eq!(compiled.card.keywords, ["Devoid"]);
        let linked =
            ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
        let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
        assert!(catalog.faces[0].colors.contains(ManaColor::Red));
        assert!(catalog.cards[0].color_identity.contains(ManaColor::Red));
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).expect("text"), "Devoid");
    }
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d118","name":"Generic Devoid Tramper","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Eldrazi","oracle_text":"Devoid (This card has no color.)\nTrample","power":"3","toughness":"3","keywords":["Devoid","Trample"]}"#;
    let compiled = compile_json_line(source, &ruleset).expect("two keywords compile");
    let linked =
        ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert_eq!(
        report.plain_text(&catalog).expect("text"),
        "Devoid\nTrample"
    );
}

pub(crate) fn devoid_metadata_without_oracle_clause_does_not_define_color() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d115","name":"Generic Near Miss","layout":"normal","mana_cost":"{R}","type_line":"Creature — Eldrazi","oracle_text":"Devoidness","power":"2","toughness":"2","keywords":["Devoid"]}"#;
    assert!(compile_json_line(source, &ruleset).is_err());
}
