use crate::{compile_json_line, default_ruleset};

pub(crate) fn hexproof_plain_and_reminder_text_compile_as_a_keyword() {
    crate::compiler_player_hexproof::tests::player_hexproof_compiles_roundtrips_and_renders_for_generic_permanents();
    crate::compiler_player_hexproof::tests::a_rule_that_ignores_the_hexproof_of_opponents_compiles(
    );
    crate::compiler_hexproof_from::tests::qualified_keywords_compile_without_unqualified_hexproof_and_render();
    let ruleset = default_ruleset().expect("ruleset");
    for oracle_text in [
        "Hexproof",
        "Hexproof (This creature can't be the target of spells or abilities your opponents control.)",
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-00000000e611","name":"Generic Hexproof Creature","layout":"normal","type_line":"Creature — Scout","oracle_text":"{oracle_text}","power":"2","toughness":"2","keywords":["Hexproof"]}}"#,
        );
        let compiled = compile_json_line(&source, &ruleset).expect("hexproof compiles");
        assert_eq!(compiled.card.keywords, ["Hexproof"]);
        assert!(compiled.abilities.is_empty());
    }
}

pub(crate) fn hexproof_metadata_does_not_admit_a_near_miss() {
    crate::compiler_player_hexproof::tests::player_hexproof_does_not_admit_other_subjects_durations_or_keywords();
    crate::compiler_hexproof_from::tests::qualified_keyword_lists_preserve_plain_hexproof_only_when_printed();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000e612","name":"Generic Near Miss","layout":"normal","type_line":"Creature — Scout","oracle_text":"Hexproofish","power":"2","toughness":"2","keywords":["Hexproof"]}"#;
    assert!(compile_json_line(source, &ruleset).is_err());
}
