fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000005711", "name":"Generic Strive Subject",
        "layout":"normal", "type_line":"Sorcery", "mana_cost":"{R}", "oracle_text":text,
        "keywords":["Strive"]
    })
    .to_string()
}

pub(crate) fn metadata_does_not_supply_cost_and_near_misses_refuse() {
    let ruleset = crate::default_ruleset().unwrap();
    for bad in [
        "Strive",
        "Strive — This spell costs {R} more to cast for each creature beyond the first.\nAny number of target creatures can't block this turn.",
        "Strive — This spell costs {R} more to cast for each target beyond the second.\nAny number of target creatures can't block this turn.",
        "Strive — This spell costs {R} more to cast for each target beyond the first.\nDraw a card.",
    ] {
        assert!(
            crate::compile_json_line(&source(bad), &ruleset).is_err(),
            "{bad}"
        );
    }
    let compiled = crate::compile_json_line(
        &source("Any number of target creatures can't block this turn."),
        &ruleset,
    )
    .unwrap();
    assert!(
        compiled.abilities[0]
            .spec
            .target_count_cost_increase
            .is_none()
    );
}
