use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
    ruleset_for_cards,
};

pub(crate) fn indestructible_lowers_on_creatures_and_artifact_lands() {
    let ruleset = default_ruleset().expect("ruleset");
    for (name, type_line, oracle_text, extra) in [
        (
            "Generic Sturdy Creature",
            "Creature — Golem",
            "Indestructible",
            r#", "power":"1", "toughness":"1""#,
        ),
        (
            "Generic Sturdy Land",
            "Artifact Land",
            "Indestructible\n{T}: Add {C}.",
            "",
        ),
        (
            "Generic Bridge",
            "Artifact Land",
            "This land enters tapped.\nIndestructible\n{T}: Add {B} or {G}.",
            "",
        ),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-00000000d712","name":"{name}","layout":"normal","type_line":"{type_line}","oracle_text":{},"keywords":["Indestructible"]{extra}}}"#,
            serde_json::to_string(oracle_text).expect("Oracle text JSON"),
        );
        let compiled = compile_json_line(&source, &ruleset).expect("indestructible compiles");
        assert_eq!(compiled.card.keywords, ["Indestructible"]);
        if type_line.starts_with("Creature") {
            assert!(compiled.abilities.is_empty());
        } else {
            assert!(!compiled.abilities.is_empty());
        }
        let linked_ruleset =
            ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
        let catalog = build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{name}: {:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("source-blind text"),
            oracle_text,
            "{name}"
        );
    }
}

pub(crate) fn a_keyword_hint_does_not_turn_a_near_miss_into_indestructible() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d713","name":"Generic Near Miss","layout":"normal","type_line":"Creature — Golem","oracle_text":"When this creature enters, target creature you control becomes hard to destroy.","power":"1","toughness":"1","keywords":["Indestructible"]}"#;
    assert!(compile_json_line(source, &ruleset).is_err());
}
