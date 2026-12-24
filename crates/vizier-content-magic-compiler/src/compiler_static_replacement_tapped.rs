#[cfg(test)]
pub(super) fn assert_all_permanent_entry_tap_lowers_to_typed_restriction() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000275","name":"Generic Entry Rule","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"Permanents enter tapped.","keywords":[]}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
            .expect("global entry rule");
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::EmitRestriction {
                    kind: vizier_rules::RestrictionKind::PermanentsEnterTapped,
                    inputs,
                } if inputs.is_empty()
            ))
    );
}
