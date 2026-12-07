use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
    ruleset_for_cards,
};

pub(crate) fn assert_shroud_contract() {
    shroud_metadata_does_not_admit_a_near_miss();
    shroud_plain_reminder_and_compound_forms_compile_and_render();
}

fn shroud_plain_reminder_and_compound_forms_compile_and_render() {
    let ruleset = default_ruleset().expect("ruleset");
    for (oracle_text, keywords, type_line, expected) in [
        ("Shroud", r#"["Shroud"]"#, "Creature — Insect", "Shroud"),
        (
            "Shroud (This creature can't be the target of spells or abilities.)",
            r#"["Shroud"]"#,
            "Creature — Insect",
            "Shroud",
        ),
        (
            "Flying, shroud",
            r#"["Flying","Shroud"]"#,
            "Creature — Insect",
            "Flying, Shroud",
        ),
        ("Shroud", r#"["Shroud"]"#, "Artifact", "Shroud"),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-00000000e181","name":"Generic Shroud Subject","layout":"normal","type_line":"{type_line}","oracle_text":"{oracle_text}","power":"2","toughness":"2","keywords":{keywords}}}"#,
        );
        let compiled = compile_json_line(&source, &ruleset).expect("shroud Oracle clause");
        assert!(
            compiled
                .card
                .keywords
                .iter()
                .any(|keyword| keyword == "Shroud")
        );
        assert!(compiled.abilities.is_empty());
        let linked =
            ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
        let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).expect("rules text"), expected);
    }
}

fn shroud_metadata_does_not_admit_a_near_miss() {
    let ruleset = default_ruleset().expect("ruleset");
    for oracle_text in ["Shrouded", "Shroud from red"] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-00000000e182","name":"Generic Near Miss","layout":"normal","type_line":"Creature — Insect","oracle_text":"{oracle_text}","power":"2","toughness":"2","keywords":["Shroud"]}}"#,
        );
        assert!(compile_json_line(&source, &ruleset).is_err());
    }
}
