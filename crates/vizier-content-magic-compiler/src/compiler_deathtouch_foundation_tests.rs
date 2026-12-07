use crate::{compile_json_line, default_ruleset};

pub(crate) fn deathtouch_keyword_lowers_from_plain_and_reminder_oracle_text() {
    let ruleset = default_ruleset().expect("ruleset");
    for oracle_text in [
        "Deathtouch",
        "Deathtouch (Any amount of damage this deals to a creature is enough to destroy it.)",
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-00000000d710","name":"Generic Deathtouch Subject","layout":"normal","type_line":"Creature — Snake","oracle_text":"{oracle_text}","power":"1","toughness":"1","keywords":["Deathtouch"]}}"#,
        );
        let compiled = compile_json_line(&source, &ruleset).expect("deathtouch compiles");
        assert_eq!(compiled.card.keywords, ["Deathtouch"]);
        assert!(compiled.abilities.is_empty());
    }
}

pub(crate) fn a_deathtouch_metadata_hint_does_not_turn_unrelated_oracle_text_into_the_keyword() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d711","name":"Generic Near Miss","layout":"normal","type_line":"Creature — Snake","oracle_text":"Deathtouching","power":"1","toughness":"1","keywords":["Deathtouch"]}"#;
    assert!(compile_json_line(source, &ruleset).is_err());
}
