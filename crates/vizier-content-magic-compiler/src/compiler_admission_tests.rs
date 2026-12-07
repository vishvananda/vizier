#[test]
fn trailing_unknown_clause_fails_the_whole_card() {
    let ruleset = default_ruleset().expect("ruleset");
    let mut card = serde_json::json!({
        "oracle_id": "00000000-0000-0000-0000-000000000004",
        "name": "Any Bolt",
        "layout": "normal",
        "type_line": "Instant",
        "oracle_text": "Any Bolt deals 3 damage to any target.",
    });
    crate::compile_oracle_fixture(&card.to_string(), &ruleset).expect("complete damage clause");
    card["oracle_text"] = "Any Bolt deals 3 damage to any target. Then set the sky on fire.".into();
    let coverage = crate::compile_oracle_fixture(&card.to_string(), &ruleset)
        .expect_err("unknown trailing syntax");
    assert_eq!(coverage.status, CoverageStatus::Unsupported);
    assert_eq!(
        coverage.diagnostics[0].reason,
        UnsupportedReason::UnsupportedSyntax
    );
}

#[test]
fn malformed_reminders_and_unknown_fields_fail_admission() {
    let ruleset = default_ruleset().expect("ruleset");
    let oracle_text = "Any Bolt deals 3 damage to any target. (règle";
    let unmatched = serde_json::json!({
        "oracle_id": "00000000-0000-0000-0000-000000000006",
        "name": "Any Bolt",
        "layout": "normal",
        "type_line": "Instant",
        "oracle_text": oracle_text,
    });
    let coverage = crate::compile_oracle_fixture(&unmatched.to_string(), &ruleset)
        .expect_err("unmatched reminder");
    let diagnostic = &coverage.diagnostics[0];
    assert_eq!(diagnostic.reason, UnsupportedReason::UnsupportedSyntax);
    assert_eq!(diagnostic.face, Some(0));
    assert_eq!(
        diagnostic.source_start..diagnostic.source_end,
        0..oracle_text.len()
    );

    let unknown_top = r#"{"oracle_id":"00000000-0000-0000-0000-000000000007","name":"Any Bear","layout":"normal","type_line":"Creature — Bear","power":"2","toughness":"2","future_rule":true}"#;
    let coverage =
        crate::compile_oracle_fixture(unknown_top, &ruleset).expect_err("unknown top field");
    assert!(coverage.diagnostics[0].detail.contains("future_rule"));

    let unknown_face = r#"{"oracle_id":"00000000-0000-0000-0000-000000000008","name":"Any Bear","layout":"normal","card_faces":[{"name":"Any Bear","type_line":"Creature — Bear","power":"2","toughness":"2","future_rule":true}]}"#;
    let coverage =
        crate::compile_oracle_fixture(unknown_face, &ruleset).expect_err("unknown face field");
    assert!(
        coverage.diagnostics[0]
            .detail
            .contains("card_faces[0].future_rule")
    );
}

#[test]
fn pinned_vertical_slice_imports_through_the_production_path() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled: Vec<_> = VERTICAL_SLICE
        .lines()
        .map(|line| crate::compile_oracle_fixture(line, &ruleset).expect("vertical-slice card"))
        .collect();
    assert_eq!(compiled.len(), 11);
    assert!(
        compiled
            .iter()
            .all(|card| card.coverage.status != CoverageStatus::Verified)
    );
    assert_eq!(
        compiled
            .iter()
            .map(|card| card.card.oracle_id.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        compiled.len()
    );
}
