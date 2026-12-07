use crate::{compile_json_line, default_ruleset};

pub(crate) fn improvise_metadata_does_not_accept_a_near_miss() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a122","name":"Generic Near Miss","layout":"normal","type_line":"Creature — Human","oracle_text":"Improvise-like","power":"2","toughness":"2","keywords":["Improvise"]}"#;
    assert!(compile_json_line(source, &default_ruleset().expect("ruleset")).is_err());
}

pub(crate) fn metadata_without_a_printed_clause_cannot_grant_improvise() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a123","name":"Generic Empty Text","layout":"normal","type_line":"Creature — Human","power":"1","toughness":"1","oracle_text":"","keywords":["Improvise"]}"#;
    let compiled = compile_json_line(source, &default_ruleset().unwrap()).unwrap();
    assert!(
        !compiled
            .card
            .keywords
            .iter()
            .any(|keyword| keyword == "Improvise")
    );
}

pub(crate) fn assert_improvise_compiler_contract() {
    improvise_metadata_does_not_accept_a_near_miss();
    metadata_without_a_printed_clause_cannot_grant_improvise();
}
